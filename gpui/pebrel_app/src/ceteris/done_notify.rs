//! Done notifications (ADR-048): a system notification when a belled agent
//! tab finishes a turn while the user is elsewhere.
//!
//! Rules, from Electron `done-notifier.ts`:
//! - two switches, both needed: the master setting (on by default) and the
//!   tab's bell (off by default);
//! - a finished turn is the phase going Working to Done, and it must stay Done
//!   for [`DONE_SETTLE`]: between two tool calls an agent can look done;
//! - an answer needs a question: the turn counts when a prompt was submitted
//!   (a hook or a runtime submission says so), otherwise it must have run at
//!   least [`MIN_BLIND_TURN`], so a starting or restored agent stays quiet;
//! - nothing while the window that holds the tab is in front: its done dot
//!   shows there.
//!
//! Pure: the view feeds phases and instants, the workspace delivers.

use std::time::{Duration, Instant};

use super::agent_phase::AgentPhase;

/// How long a tab must stay done before the notification shows.
pub(crate) const DONE_SETTLE: Duration = Duration::from_millis(1500);
/// A turn without a known prompt shorter than this is not notified.
pub(crate) const MIN_BLIND_TURN: Duration = Duration::from_secs(5);

/// One finished turn waiting to be announced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FinishedTurn {
    pub done_at: Instant,
    pub turn: Duration,
}

/// Per pane record of the current turn and a finish waiting to settle.
#[derive(Debug, Clone, Default)]
pub(crate) struct DoneWatch {
    /// The tab's bell: notify this tab's finishes.
    pub bell: bool,
    working_since: Option<Instant>,
    prompted: bool,
    pending: Option<FinishedTurn>,
}

impl DoneWatch {
    /// Folds the current phase. `prompted` is true when the lifecycle knows a
    /// prompt started this turn (hook or runtime submission).
    pub(crate) fn observe(&mut self, phase: Option<AgentPhase>, prompted: bool, now: Instant) {
        match phase {
            Some(AgentPhase::Working) => {
                self.working_since.get_or_insert(now);
                self.prompted |= prompted;
                self.pending = None;
            },
            Some(AgentPhase::Blocked) => self.pending = None,
            Some(AgentPhase::Done) => {
                if let Some(since) = self.working_since.take() {
                    let turn = now.saturating_duration_since(since);
                    if std::mem::take(&mut self.prompted) || turn >= MIN_BLIND_TURN {
                        self.pending = Some(FinishedTurn { done_at: now, turn });
                    }
                }
            },
            None => *self = Self { bell: self.bell, ..Self::default() },
        }
    }

    /// Takes the finish once it settled. The caller then applies the bell,
    /// the master switch and the window check.
    pub(crate) fn take_settled(&mut self, now: Instant) -> Option<FinishedTurn> {
        let turn = self.pending?;
        (now.saturating_duration_since(turn.done_at) >= DONE_SETTLE).then(|| {
            self.pending = None;
            turn
        })
    }
}

/// Whether a settled finish becomes a system notification.
pub(crate) fn should_notify(master: bool, bell: bool, window_in_front: bool) -> bool {
    master && bell && !window_in_front
}

/// Turns notified today on this machine, for the sticker voice. Resets at
/// local midnight; not saved across restarts.
#[derive(Debug, Default)]
pub(crate) struct StickerCount {
    day: Option<chrono::NaiveDate>,
    count: u32,
}

impl StickerCount {
    pub(crate) const fn new() -> Self {
        Self { day: None, count: 0 }
    }

    pub(crate) fn next(&mut self, today: chrono::NaiveDate) -> u32 {
        if self.day != Some(today) {
            self.day = Some(today);
            self.count = 0;
        }
        self.count += 1;
        self.count
    }
}

/// Adds the user's name at the end of the first sentence (ADR-052):
/// "Claude Code finished in docs" becomes "Claude Code finished in docs, Ana".
/// An empty or unusable name leaves the text unchanged.
pub(crate) fn with_user_name(text: &str, name: &str, chinese: bool) -> String {
    let Some(name) = pebrel_settings::ceteris::profile::clean_user_name(name) else {
        return text.to_owned();
    };
    let (body, end) = match text.char_indices().last() {
        Some((at, last @ ('.' | '。' | '!' | '！'))) => (&text[..at], Some(last)),
        _ => (text, None),
    };
    let comma = if chinese { "，" } else { ", " };
    format!("{body}{comma}{name}{}", end.map(String::from).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    #[test]
    fn a_prompted_turn_notifies_after_it_stays_done() {
        let start = Instant::now();
        let mut watch = DoneWatch { bell: true, ..Default::default() };
        watch.observe(Some(AgentPhase::Working), true, start);
        watch.observe(Some(AgentPhase::Done), false, at(start, 800));
        assert_eq!(watch.take_settled(at(start, 2000)), None, "not settled yet");
        let turn = watch.take_settled(at(start, 2300)).expect("settled");
        assert_eq!(turn.turn, Duration::from_millis(800));
        assert_eq!(watch.take_settled(at(start, 4000)), None, "announced once");
    }

    #[test]
    fn looking_done_between_tool_calls_is_not_a_finish() {
        let start = Instant::now();
        let mut watch = DoneWatch::default();
        watch.observe(Some(AgentPhase::Working), true, start);
        watch.observe(Some(AgentPhase::Done), false, at(start, 100));
        watch.observe(Some(AgentPhase::Working), false, at(start, 900));
        assert_eq!(watch.take_settled(at(start, 5000)), None);
    }

    #[test]
    fn a_short_turn_without_a_prompt_stays_quiet_but_a_long_one_counts() {
        let start = Instant::now();
        let mut watch = DoneWatch::default();
        watch.observe(Some(AgentPhase::Working), false, start);
        watch.observe(Some(AgentPhase::Done), false, at(start, 2000));
        assert_eq!(watch.take_settled(at(start, 9000)), None, "a starting agent's welcome");
        watch.observe(Some(AgentPhase::Working), false, at(start, 10_000));
        watch.observe(Some(AgentPhase::Done), false, at(start, 16_000));
        assert!(watch.take_settled(at(start, 18_000)).is_some());
    }

    #[test]
    fn leaving_the_agent_forgets_the_turn_but_keeps_the_bell() {
        let start = Instant::now();
        let mut watch = DoneWatch { bell: true, ..Default::default() };
        watch.observe(Some(AgentPhase::Working), true, start);
        watch.observe(None, false, at(start, 10));
        watch.observe(Some(AgentPhase::Done), false, at(start, 20));
        assert_eq!(watch.take_settled(at(start, 5000)), None);
        assert!(watch.bell);
    }

    #[test]
    fn both_switches_and_a_background_window_are_needed() {
        assert!(should_notify(true, true, false));
        assert!(!should_notify(false, true, false));
        assert!(!should_notify(true, false, false));
        assert!(!should_notify(true, true, true));
    }

    #[test]
    fn stickers_count_per_day() {
        let mut count = StickerCount::default();
        let day = chrono::NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
        assert_eq!((count.next(day), count.next(day)), (1, 2));
        assert_eq!(count.next(day.succ_opt().unwrap()), 1);
    }

    #[test]
    fn user_name_goes_before_the_final_mark() {
        assert_eq!(
            with_user_name("Claude Code finished in docs", "Ana", false),
            "Claude Code finished in docs, Ana"
        );
        assert_eq!(with_user_name("Done!", "Ana", false), "Done, Ana!");
        assert_eq!(with_user_name("完成了。", "小明", true), "完成了，小明。");
        assert_eq!(with_user_name("Done", "  ", false), "Done");
    }
}
