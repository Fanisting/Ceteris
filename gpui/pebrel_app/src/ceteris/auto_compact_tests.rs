use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use super::*;

const LIMIT: u32 = 200_000;

fn at(start: Instant, seconds: u64) -> Instant {
    start + Duration::from_secs(seconds)
}

/// A tracker whose turn ended at `start`.
fn finished(start: Instant) -> Tracker {
    let mut tracker = Tracker::default();
    tracker.observe(AgentStatus::Working, start);
    tracker.observe(AgentStatus::Done, start);
    tracker
}

#[test]
fn a_finished_turn_over_the_threshold_is_compacted_once() {
    let start = Instant::now();
    let mut tracker = finished(start);
    assert!(!tracker.reading(300_000, LIMIT, at(start, 1), at(start, 1)), "not settled");
    assert!(tracker.reading(200_000, LIMIT, at(start, 4), at(start, 4)), "at the threshold");
    tracker.mark_sent();
    // The compaction failed: the context stays high and nothing is repeated.
    tracker.observe(AgentStatus::Working, at(start, 5));
    tracker.observe(AgentStatus::Done, at(start, 6));
    assert!(!tracker.reading(300_000, LIMIT, at(start, 20), at(start, 20)));
    // It worked later: a low reading arms the next one.
    assert!(!tracker.reading(20_000, LIMIT, at(start, 30), at(start, 30)));
    tracker.observe(AgentStatus::Working, at(start, 40));
    tracker.observe(AgentStatus::Done, at(start, 50));
    assert!(tracker.reading(250_000, LIMIT, at(start, 60), at(start, 60)));
}

#[test]
fn a_reading_from_before_the_finish_does_not_decide() {
    let start = Instant::now();
    let mut tracker = Tracker::default();
    tracker.observe(AgentStatus::Working, start);
    tracker.observe(AgentStatus::Done, at(start, 10));
    assert!(!tracker.reading(300_000, LIMIT, at(start, 9), at(start, 14)));
    assert!(tracker.reading(300_000, LIMIT, at(start, 14), at(start, 14)));
}

#[test]
fn restored_blocked_and_working_tabs_are_left_alone() {
    let start = Instant::now();
    let mut restored = Tracker::default();
    restored.observe(AgentStatus::Idle, start);
    assert!(!restored.reading(900_000, LIMIT, at(start, 60), at(start, 60)));
    for status in [AgentStatus::Blocked, AgentStatus::Working, AgentStatus::Unknown] {
        let mut tracker = finished(start);
        tracker.observe(status, at(start, 5));
        assert!(!tracker.reading(900_000, LIMIT, at(start, 60), at(start, 60)), "{status:?}");
    }
}

#[test]
fn typing_postpones_the_decision() {
    let start = Instant::now();
    let mut tracker = finished(start);
    tracker.typed(at(start, 5));
    assert!(!tracker.reading(300_000, LIMIT, at(start, 8), at(start, 8)));
    assert!(tracker.reading(300_000, LIMIT, at(start, 16), at(start, 16)));
}

#[test]
fn a_tried_turn_waits_for_the_next_one() {
    let start = Instant::now();
    let mut tracker = finished(start);
    assert!(tracker.reading(300_000, LIMIT, at(start, 4), at(start, 4)));
    assert!(!tracker.reading(300_000, LIMIT, at(start, 20), at(start, 20)), "draft in the box");
    tracker.observe(AgentStatus::Working, at(start, 30));
    tracker.observe(AgentStatus::Done, at(start, 31));
    assert!(tracker.reading(300_000, LIMIT, at(start, 40), at(start, 40)));
}

fn run_now<F: Future>(future: F) -> F::Output {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(out) => out,
        Poll::Pending => panic!("the fake pane never waits"),
    }
}

/// An agent with `history` above a box holding `draft`.
#[derive(Default)]
struct Fake {
    history: &'static str,
    draft: String,
    /// Drawn after the box text, like Claude Code's argument hint.
    hint: &'static str,
    /// Typed by the user during the submit delay.
    late: &'static str,
    entered: bool,
}

impl SwitchPane for Fake {
    fn write(&mut self, text: &str) -> bool {
        for c in text.chars() {
            if c == '\x7f' {
                self.draft.pop();
            } else {
                self.draft.push(c);
            }
        }
        true
    }

    fn enter(&mut self) -> bool {
        self.entered = true;
        true
    }

    fn screen(&mut self) -> Option<String> {
        Some(format!("{}\n────\n❯\u{a0}{}{}\n────\n", self.history, self.draft, self.hint))
    }

    fn shell_prompt(&mut self) -> bool {
        false
    }

    fn blocked(&mut self) -> bool {
        false
    }

    fn run(&mut self, _: &str) -> bool {
        unreachable!("compact never runs a shell line")
    }

    fn sleep(&mut self, ms: u64) -> impl Future<Output = ()> {
        if ms == SUBMIT_DELAY_MS {
            self.draft.push_str(self.late);
        }
        std::future::ready(())
    }
}

#[test]
fn an_empty_box_gets_the_command_and_enter() {
    for hint in ["", " <optional custom summarization instructions>"] {
        let mut pane = Fake { history: "❯ /compact", hint, ..Fake::default() };
        assert_eq!(run_now(send(&mut pane)), Outcome::Sent, "{hint:?}");
        assert!(pane.entered);
    }
}

#[test]
fn a_draft_is_kept_and_never_sent() {
    let mut pane =
        Fake { history: "❯ /compact", draft: "fix the test".into(), ..Fake::default() };
    assert_eq!(run_now(send(&mut pane)), Outcome::BoxNotEmpty);
    assert_eq!((pane.draft.as_str(), pane.entered), ("fix the test", false));
}

#[test]
fn typing_during_the_check_stops_the_send() {
    let mut pane = Fake { late: "and", ..Fake::default() };
    assert_eq!(run_now(send(&mut pane)), Outcome::Interrupted);
    assert!(!pane.entered);
}
