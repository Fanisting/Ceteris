//! Recent output of one pane, addressed by byte offset (ADR-050).
//!
//! Every byte a pane ever printed has an offset: the first is 0. The ring keeps
//! the last [`RING_BYTES`] of them. A client that dropped and reconnects says
//! how far it got; if that offset is still in the ring, the host replays the
//! rest and the client's terminal continues as if nothing happened. Otherwise
//! the host sends a fresh screen.
//!
//! The same rule carries output flow control: when a client's socket backs up,
//! the host stops writing output for it and later catches up from the ring, or
//! from a screen if the ring moved on (`host.rs`).

use std::collections::VecDeque;

/// About 1 MiB per pane, as in the Electron host.
pub(crate) const RING_BYTES: usize = 1024 * 1024;

#[derive(Debug)]
pub(crate) struct OutputRing {
    bytes: VecDeque<u8>,
    /// Offset of `bytes[0]`.
    start: u64,
    capacity: usize,
}

impl OutputRing {
    pub(crate) fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "an output ring needs room for at least one byte");
        Self { bytes: VecDeque::new(), start: 0, capacity }
    }

    /// Offset one past the newest byte: everything printed so far.
    pub(crate) fn end(&self) -> u64 {
        self.start + self.bytes.len() as u64
    }

    /// Offset of the oldest byte still held.
    pub(crate) fn start(&self) -> u64 {
        self.start
    }

    /// Appends output and returns the new end offset.
    pub(crate) fn push(&mut self, data: &[u8]) -> u64 {
        if data.len() >= self.capacity {
            let dropped = self.bytes.len() + data.len() - self.capacity;
            self.start += dropped as u64;
            self.bytes.clear();
            self.bytes.extend(&data[data.len() - self.capacity..]);
        } else {
            self.bytes.extend(data);
            let over = self.bytes.len().saturating_sub(self.capacity);
            if over > 0 {
                self.bytes.drain(..over);
                self.start += over as u64;
            }
        }
        self.end()
    }

    /// Drops what is held and moves the end to `end`: output that went by
    /// while nothing recorded it. A resume from before `end` then sees a gap.
    pub(crate) fn skip_to(&mut self, end: u64) {
        assert!(end >= self.end(), "an output offset never moves back");
        self.bytes.clear();
        self.start = end;
    }

    /// The bytes after `after`, or `None` when part of them already left the
    /// ring (or `after` lies in the future, which only a confused peer sends).
    pub(crate) fn since(&self, after: u64) -> Option<Vec<u8>> {
        if after < self.start || after > self.end() {
            return None;
        }
        let skip = (after - self.start) as usize;
        Some(self.bytes.iter().skip(skip).copied().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_count_every_byte_ever_pushed() {
        let mut ring = OutputRing::new(8);
        assert_eq!(ring.push(b"abc"), 3);
        assert_eq!(ring.push(b"defgh"), 8);
        assert_eq!(ring.push(b"ij"), 10);
        assert_eq!(ring.start(), 2);
        assert_eq!(ring.since(2).unwrap(), b"cdefghij");
    }

    #[test]
    fn replays_exactly_what_a_client_missed() {
        let mut ring = OutputRing::new(16);
        ring.push(b"hello ");
        let seen = ring.end();
        ring.push(b"world");
        assert_eq!(ring.since(seen).unwrap(), b"world");
        assert_eq!(ring.since(ring.end()).unwrap(), b"");
    }

    #[test]
    fn a_gap_or_a_future_offset_has_no_replay() {
        let mut ring = OutputRing::new(4);
        ring.push(b"abcdef");
        assert_eq!(ring.start(), 2);
        assert!(ring.since(1).is_none());
        assert!(ring.since(7).is_none());
        assert_eq!(ring.since(2).unwrap(), b"cdef");
    }

    #[test]
    fn one_push_larger_than_the_ring_keeps_its_tail() {
        let mut ring = OutputRing::new(4);
        ring.push(b"xy");
        assert_eq!(ring.push(b"0123456789"), 12);
        assert_eq!(ring.start(), 8);
        assert_eq!(ring.since(8).unwrap(), b"6789");
    }

    #[test]
    fn skipped_output_is_a_gap() {
        let mut ring = OutputRing::new(16);
        ring.push(b"abc");
        ring.skip_to(10);
        assert_eq!((ring.start(), ring.end()), (10, 10));
        assert!(ring.since(3).is_none());
        ring.push(b"z");
        assert_eq!(ring.since(10).unwrap(), b"z");
    }

    #[test]
    fn an_empty_ring_starts_at_zero() {
        let ring = OutputRing::new(RING_BYTES);
        assert_eq!((ring.start(), ring.end()), (0, 0));
        assert_eq!(ring.since(0).unwrap(), b"");
    }
}
