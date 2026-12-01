//! The title bar pebble (ADR-027): a quiet companion that naps while every
//! agent is idle, opens its eyes while any agent works and smiles for two
//! seconds when one finishes. Mood rules only; the GPUI element lives in
//! `gpui_shell/ceteris/pebble.rs`.
//!
//! Key design:
//! - It watches every pane of every window, not only the window it sits in,
//!   like the Electron build watched all sessions.
//! - "Finished" is a pane going from working to done, compared here from one
//!   report to the next, so the tab you are looking at counts too.
//! - Panes report once a second (the agent watchdog). A pane that stopped
//!   reporting (closed tab) is forgotten after [`STALE_AFTER`], so a tab
//!   closed while working does not keep the eyes open.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::agent_phase::AgentPhase;

/// How long the pebble smiles after a finish.
pub(crate) const SMILE: Duration = Duration::from_millis(2000);
/// A pane silent for this long no longer counts.
pub(crate) const STALE_AFTER: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mood {
    Doze,
    Watch,
    Smile,
}

#[derive(Default)]
pub(crate) struct Pebble {
    panes: HashMap<u64, (Option<AgentPhase>, Instant)>,
    smile_until: Option<Instant>,
}

impl Pebble {
    /// One pane's phase at `now`. Returns whether the mood may have changed.
    pub(crate) fn observe(&mut self, pane: u64, phase: Option<AgentPhase>, now: Instant) -> bool {
        let before = self.mood(now);
        let previous = self.panes.insert(pane, (phase, now)).and_then(|(phase, _)| phase);
        if previous == Some(AgentPhase::Working) && phase == Some(AgentPhase::Done) {
            self.smile_until = Some(now + SMILE);
        }
        self.mood(now) != before
    }

    pub(crate) fn mood(&self, now: Instant) -> Mood {
        if self.smile_until.is_some_and(|until| now < until) {
            return Mood::Smile;
        }
        let working = self.panes.values().any(|&(phase, seen)| {
            phase == Some(AgentPhase::Working) && now.saturating_duration_since(seen) < STALE_AFTER
        });
        if working { Mood::Watch } else { Mood::Doze }
    }

    /// When the smile ends, so the view can redraw then.
    pub(crate) fn smile_until(&self) -> Option<Instant> {
        self.smile_until
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dozes_watches_while_working_and_smiles_two_seconds_after_a_finish() {
        let start = Instant::now();
        let mut pebble = Pebble::default();
        assert_eq!(pebble.mood(start), Mood::Doze);
        assert!(pebble.observe(1, Some(AgentPhase::Working), start));
        assert_eq!(pebble.mood(start), Mood::Watch);
        let done = start + Duration::from_secs(1);
        assert!(pebble.observe(1, Some(AgentPhase::Done), done));
        assert_eq!(pebble.mood(done + Duration::from_millis(1999)), Mood::Smile);
        assert_eq!(pebble.mood(done + SMILE), Mood::Doze);
    }

    #[test]
    fn done_without_working_first_does_not_smile() {
        let now = Instant::now();
        let mut pebble = Pebble::default();
        pebble.observe(1, Some(AgentPhase::Done), now);
        assert_eq!(pebble.mood(now), Mood::Doze);
    }

    #[test]
    fn a_pane_that_stops_reporting_stops_counting_as_working() {
        let now = Instant::now();
        let mut pebble = Pebble::default();
        pebble.observe(7, Some(AgentPhase::Working), now);
        assert_eq!(pebble.mood(now + STALE_AFTER), Mood::Doze);
    }
}
