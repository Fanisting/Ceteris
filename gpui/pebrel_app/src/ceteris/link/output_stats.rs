//! How much terminal output each remote pane received in the last five
//! minutes, for the "busiest tabs" table of the connection test (ADR-055).
//!
//! Kept by the client per connection; the reader thread notes every output
//! message and every fresh screen it had to take instead of a resume. Only
//! times, sizes and whether a chunk cleared the screen are kept, never bytes.
//!
//! - A burst is output whose chunks arrive less than 250 ms apart. A full
//!   redraw after a resize leaves the host as one write but may arrive split.
//! - A chunk that contains `ESC [ 2 J` counts as a full redraw.
//! - Records older than five minutes are dropped on every note, and each pane
//!   keeps at most [`MAX_CHUNKS`], so memory has a bound.
//!
//! Time is passed in by the caller so the rules test without a clock.

use std::collections::{HashMap, VecDeque};

pub(crate) const WINDOW_MS: u64 = 5 * 60_000;
pub(crate) const BURST_GAP_MS: u64 = 250;
const MAX_CHUNKS: usize = 20_000;
const CLEAR_SCREEN: &[u8] = b"\x1b[2J";

/// A burst above this many bytes, or more than [`HEAVY_REDRAWS`] redraws,
/// marks a pane as heavy in the table.
pub(crate) const HEAVY_BURST_BYTES: u64 = 100 * 1024;
pub(crate) const HEAVY_REDRAWS: u64 = 5;

struct Chunk {
    at: u64,
    bytes: u64,
    clears: bool,
}

#[derive(Default)]
struct PaneRecord {
    chunks: VecDeque<Chunk>,
    replays: VecDeque<u64>,
}

impl PaneRecord {
    fn prune(&mut self, now: u64) {
        let cutoff = now.saturating_sub(WINDOW_MS);
        while self.chunks.front().is_some_and(|chunk| chunk.at < cutoff) {
            self.chunks.pop_front();
        }
        while self.replays.front().is_some_and(|at| *at < cutoff) {
            self.replays.pop_front();
        }
    }
}

/// One pane's traffic in the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PaneTraffic {
    pub pane: u64,
    pub bytes: u64,
    pub largest_burst: u64,
    pub redraws: u64,
    /// Fresh screens sent because the host ring no longer held the gap.
    pub replays: u64,
}

impl PaneTraffic {
    pub(crate) fn heavy(&self) -> bool {
        self.largest_burst > HEAVY_BURST_BYTES || self.redraws > HEAVY_REDRAWS
    }
}

#[derive(Default)]
pub(crate) struct OutputStats {
    panes: HashMap<u64, PaneRecord>,
}

impl OutputStats {
    pub(crate) fn note_output(&mut self, pane: u64, bytes: &[u8], now: u64) {
        let record = self.panes.entry(pane).or_default();
        let clears = bytes.windows(CLEAR_SCREEN.len()).any(|window| window == CLEAR_SCREEN);
        record.chunks.push_back(Chunk { at: now, bytes: bytes.len() as u64, clears });
        if record.chunks.len() > MAX_CHUNKS {
            record.chunks.pop_front();
        }
        record.prune(now);
    }

    pub(crate) fn note_replay(&mut self, pane: u64, now: u64) {
        let record = self.panes.entry(pane).or_default();
        record.replays.push_back(now);
        record.prune(now);
    }

    pub(crate) fn forget(&mut self, pane: u64) {
        self.panes.remove(&pane);
    }

    /// Panes with output or replays in the window, most bytes first.
    pub(crate) fn busiest(&mut self, now: u64, limit: usize) -> Vec<PaneTraffic> {
        let mut out = Vec::new();
        for (pane, record) in &mut self.panes {
            record.prune(now);
            if record.chunks.is_empty() && record.replays.is_empty() {
                continue;
            }
            let (mut bytes, mut redraws, mut largest, mut burst) = (0, 0, 0, 0);
            let mut last: Option<u64> = None;
            for chunk in &record.chunks {
                bytes += chunk.bytes;
                redraws += u64::from(chunk.clears);
                burst = match last {
                    Some(at) if chunk.at - at < BURST_GAP_MS => burst + chunk.bytes,
                    _ => chunk.bytes,
                };
                last = Some(chunk.at);
                largest = largest.max(burst);
            }
            out.push(PaneTraffic {
                pane: *pane,
                bytes,
                largest_burst: largest,
                redraws,
                replays: record.replays.len() as u64,
            });
        }
        out.sort_by(|a, b| b.bytes.cmp(&a.bytes).then(a.pane.cmp(&b.pane)));
        out.truncate(limit);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_chunks_join_one_burst_and_a_gap_starts_another() {
        let mut stats = OutputStats::default();
        stats.note_output(1, &[b'a'; 100], 1_000);
        stats.note_output(1, &[b'a'; 100], 1_100);
        stats.note_output(1, &[b'a'; 50], 1_400);
        let busiest = stats.busiest(2_000, 5);
        assert_eq!(busiest[0].bytes, 250);
        assert_eq!(busiest[0].largest_burst, 200);
    }

    #[test]
    fn clear_screen_counts_as_a_redraw_and_replays_are_counted() {
        let mut stats = OutputStats::default();
        stats.note_output(1, b"\x1b[2J\x1b[H redraw", 0);
        stats.note_output(1, b"plain", 1_000);
        stats.note_replay(1, 1_000);
        let traffic = &stats.busiest(2_000, 5)[0];
        assert_eq!((traffic.redraws, traffic.replays), (1, 1));
    }

    #[test]
    fn records_older_than_five_minutes_drop_out() {
        let mut stats = OutputStats::default();
        stats.note_output(1, b"old", 0);
        stats.note_output(2, b"new!", WINDOW_MS);
        let busiest = stats.busiest(WINDOW_MS + 1, 5);
        assert_eq!(busiest.iter().map(|t| t.pane).collect::<Vec<_>>(), [2]);
    }

    #[test]
    fn the_table_is_sorted_by_bytes_and_cut_to_the_limit() {
        let mut stats = OutputStats::default();
        for pane in 1..=4 {
            stats.note_output(pane, &vec![b'x'; pane as usize * 10], 0);
        }
        let busiest = stats.busiest(1, 2);
        assert_eq!(busiest.iter().map(|t| t.pane).collect::<Vec<_>>(), [4, 3]);
        stats.forget(4);
        assert_eq!(stats.busiest(1, 1)[0].pane, 3);
    }

    #[test]
    fn a_large_burst_or_many_redraws_is_heavy() {
        let base = PaneTraffic { pane: 1, bytes: 0, largest_burst: 0, redraws: 0, replays: 0 };
        assert!(!base.heavy());
        assert!(PaneTraffic { largest_burst: HEAVY_BURST_BYTES + 1, ..base.clone() }.heavy());
        assert!(PaneTraffic { redraws: HEAVY_REDRAWS + 1, ..base }.heavy());
    }
}
