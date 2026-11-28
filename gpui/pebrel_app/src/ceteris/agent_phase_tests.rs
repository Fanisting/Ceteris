//! Fixtures recorded from Claude Code on 2026-11-08 (Electron `agent-phase.test.ts`).

use super::*;

const FOOTER: &str = "────────────────────────────────────────\n❯\n────────────────────────────────────────\n  ⏵⏵ auto mode on (shift+tab to cycle)";

fn thinking() -> String {
    format!("✻ Cogitating… (5s · ↓ 24 tokens)\n{FOOTER}")
}

fn tool() -> String {
    format!(
        "● Running the ping command for about 11 seconds · 14s\n  ⎿  $ ping -n 12 127.0.0.1\n✶ Cogitating… (19s · ↓ 94 tokens)\n{FOOTER}"
    )
}

fn tool_done() -> String {
    format!(
        "  Ran 1 shell command\n● The ping finished: 12 packets sent, 12 received, 0% loss.\n  Green tea comes from the leaves of Camellia sinensis.\n✻ Cogitating… (45s · ↓ 1.9k tokens · thought for 6s)\n{FOOTER}"
    )
}

#[test]
fn reads_spinner_tool_and_token_signals() {
    assert_eq!(
        read_work_signals(&thinking()),
        WorkSignals { tool: false, spinner: true, tokens: Some(24) }
    );
    assert_eq!(
        read_work_signals(&tool()),
        WorkSignals { tool: true, spinner: true, tokens: Some(94) }
    );
    // A finished tool keeps its result line but loses the live timer.
    assert_eq!(
        read_work_signals(&tool_done()),
        WorkSignals { tool: false, spinner: true, tokens: Some(1900) }
    );
}

#[test]
fn end_of_turn_summary_is_not_a_spinner() {
    let screen = format!("✳ Baked for 14m 41s\n{FOOTER}");
    assert!(!read_work_signals(&screen).spinner);
}

#[test]
fn classifies_work_from_the_token_rate() {
    let spin = WorkSignals { tool: false, spinner: true, tokens: Some(0) };
    let at = |rate| Some(TokenRate { tokens: 0, at_ms: 0, rate });
    let cases = [
        (WorkSignals { tool: true, ..spin }, at(50.0), (Some(AgentWork::Tool), None)),
        (spin, None, (Some(AgentWork::Waiting), None)),
        (spin, at(1.0), (Some(AgentWork::Waiting), None)),
        (spin, at(10.0), (Some(AgentWork::Generating), Some(0.25))),
        (spin, at(50.0), (Some(AgentWork::Generating), Some(0.75))),
        (spin, at(500.0), (Some(AgentWork::Generating), Some(1.0))),
        // Codex shows no spinner: no work kind, so the plain wave.
        (WorkSignals { tool: false, spinner: false, tokens: None }, None, (None, None)),
    ];
    for (signals, rate, want) in cases {
        assert_eq!(classify_work(signals, rate), want, "{signals:?} {rate:?}");
    }
}

#[test]
fn smooths_the_rate_and_restarts_on_a_new_turn() {
    let a = update_token_rate(None, Some(100), 0).unwrap();
    let b = update_token_rate(Some(a), Some(200), 1000).unwrap();
    assert!((b.rate - 40.0).abs() < 1e-9);
    assert_eq!(
        update_token_rate(Some(b), Some(5), 2000),
        Some(TokenRate { tokens: 5, at_ms: 2000, rate: 0.0 })
    );
    assert_eq!(update_token_rate(Some(b), None, 2000), None);
    // A read at the same instant keeps the previous rate instead of dividing by zero.
    assert_eq!(update_token_rate(Some(b), Some(300), 1000), Some(b));
}

#[test]
fn phase_projects_pebrel_status() {
    assert_eq!(AgentPhase::of(AgentStatus::Working), Some(AgentPhase::Working));
    assert_eq!(AgentPhase::of(AgentStatus::Blocked), Some(AgentPhase::Blocked));
    assert_eq!(AgentPhase::of(AgentStatus::Done), Some(AgentPhase::Done));
    assert_eq!(AgentPhase::of(AgentStatus::Idle), None);
    assert_eq!(AgentPhase::of(AgentStatus::Unknown), None);
}

#[test]
fn tracker_reads_work_only_while_working_and_clears_it_after() {
    let mut tracker = PhaseTracker::default();
    assert!(tracker.observe(AgentStatus::Working, Some(&tool()), 0));
    assert_eq!(tracker.work(), Some(AgentWork::Tool));
    assert!(tracker.observe(AgentStatus::Done, Some(&tool()), 1000));
    assert_eq!((tracker.work(), tracker.pace()), (None, None));
    assert!(!tracker.observe(AgentStatus::Done, None, 2000), "nothing changed");
}

#[test]
fn done_dot_is_unseen_until_viewed_and_returns_next_turn() {
    let mut tracker = PhaseTracker::default();
    tracker.observe(AgentStatus::Working, None, 0);
    assert!(!tracker.mark_seen(), "only a finish can be seen");
    tracker.observe(AgentStatus::Done, None, 1);
    assert!(tracker.unseen_done());
    assert!(tracker.mark_seen());
    assert!(!tracker.mark_seen(), "seeing twice changes nothing");
    assert!(!tracker.unseen_done() && tracker.done_seen());
    tracker.observe(AgentStatus::Working, None, 2);
    tracker.observe(AgentStatus::Done, None, 3);
    assert!(tracker.unseen_done(), "a new turn's finish is unseen again");
}

#[test]
fn blocked_between_turns_does_not_forget_a_seen_finish() {
    let mut tracker = PhaseTracker::default();
    tracker.observe(AgentStatus::Done, None, 0);
    tracker.mark_seen();
    tracker.observe(AgentStatus::Blocked, None, 1);
    tracker.observe(AgentStatus::Done, None, 2);
    assert!(tracker.done_seen());
}
