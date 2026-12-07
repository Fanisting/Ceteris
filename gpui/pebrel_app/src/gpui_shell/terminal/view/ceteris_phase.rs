//! Ceteris agent phase on a terminal pane (ADR-021, ADR-063).
//!
//! The 1 Hz agent watchdog calls [`TerminalView::refresh_ceteris_phase`] right
//! after Pebrel's own screen refresh. It reads the screen tail only when one
//! of two consumers needs it: the work kind and pace of a working agent (the
//! tab wave), and the two screen corrections of a hook-owned Claude Code turn
//! (`ai_hook/lifecycle/hook_screen.rs`). Idle and done panes cost nothing.
//!
//! The lifecycle stays the single owner of the status; this file only feeds it
//! and projects it into `crate::ceteris::agent_phase::PhaseTracker`.

use gpui::Context;
use pebrel_terminal::grid::Dimensions as _;
use pebrel_terminal::index::{Column, Line, Point};

use crate::ai_agents::{AgentStatus, AgentStatusSource};
use crate::ceteris::agent_phase::{AgentPhase, PhaseTracker};

use super::{TerminalView, TerminalViewEvent};

/// Rows read up to the last non-blank row (see [`content_tail`]). Claude Code
/// leaves blank rows between a tool's output and its spinner; the rules then look at the
/// non-empty rows only.
const SCREEN_ROWS: usize = 40;

impl TerminalView {
    pub(crate) fn ceteris_phase(&self) -> &PhaseTracker {
        &self.ceteris_phase
    }

    /// The user looked at this pane's tab: a finish stops being news.
    pub(crate) fn mark_ceteris_done_seen(&mut self, cx: &mut Context<Self>) {
        if self.ceteris_phase.mark_seen() {
            cx.emit(TerminalViewEvent::TitleChanged);
            cx.notify();
        }
    }

    pub(crate) fn refresh_ceteris_phase(&mut self, cx: &mut Context<Self>) {
        let status =
            if self.exited.is_some() { AgentStatus::Unknown } else { self.agent_activity.status() };
        let hook_screen = self.agent_activity.wants_hook_screen();
        let screen = (status == AgentStatus::Working || hook_screen)
            .then(|| self.screen_tail_text())
            .flatten();
        let mut changed = false;
        if hook_screen && let Some(program) = self.running_program.clone() {
            let detection =
                screen.as_deref().and_then(|screen| crate::ai_agents::detect(&program, screen));
            if self.agent_activity.observe_screen_under_hooks(detection.as_ref()) {
                let next = self.agent_activity.status();
                log::info!(
                    "ceteris phase: pane={} hook status corrected by screen to {next:?} rule={:?}",
                    self.pane_id,
                    self.agent_activity.rule()
                );
                self.confirmation.observe_waiting(next == AgentStatus::Blocked);
                self.sync_program_progress(cx);
                changed = true;
            }
        }
        let status =
            if self.exited.is_some() { AgentStatus::Unknown } else { self.agent_activity.status() };
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as u64);
        let was_blocked = self.ceteris_phase.phase() == Some(AgentPhase::Blocked);
        changed |= self.ceteris_phase.observe(status, screen.as_deref(), now_ms);
        crate::gpui_shell::ceteris::pebble::observe(self.pane_id, self.ceteris_phase.phase(), cx);
        if was_blocked && self.ceteris_phase.phase() != Some(AgentPhase::Blocked) {
            let pane_id = self.pane_id;
            cx.defer(move |cx| {
                crate::gpui_shell::ceteris::choice_notice::dismiss_pane(pane_id, cx)
            });
        }
        // A hook-owned working turn started from a prompt (PromptSubmit). A
        // Process source can also mean the agent was just launched, so it
        // does not count; those turns fall back to the minimum turn length.
        let prompted = self.agent_activity.source() == AgentStatusSource::Hook;
        self.ceteris_done.observe(self.ceteris_phase.phase(), prompted, std::time::Instant::now());
        if changed {
            cx.emit(TerminalViewEvent::TitleChanged);
            cx.notify();
        }
    }

    pub(crate) fn ceteris_bell(&self) -> bool {
        self.ceteris_done.bell
    }

    pub(crate) fn set_ceteris_bell(&mut self, bell: bool, cx: &mut Context<Self>) {
        self.ceteris_done.bell = bell;
        cx.emit(TerminalViewEvent::TitleChanged);
        cx.notify();
    }

    /// A finish that settled since the last call, for the done notification.
    pub(crate) fn take_ceteris_finish(
        &mut self,
    ) -> Option<crate::ceteris::done_notify::FinishedTurn> {
        self.ceteris_done.take_settled(std::time::Instant::now())
    }

    /// The screen tail for the AI voice's answer excerpt.
    pub(crate) fn ceteris_screen_text(&self) -> Option<String> {
        self.screen_tail_text()
    }

    fn screen_tail_text(&self) -> Option<String> {
        let session = self.session.as_ref()?;
        let term = session.term.lock();
        let lines = term.screen_lines();
        if lines == 0 || term.columns() == 0 {
            return None;
        }
        let end = Point::new(Line(lines as i32 - 1), Column(term.columns().saturating_sub(1)));
        Some(content_tail(&term.bounds_to_string(Point::new(Line(0), Column(0)), end), SCREEN_ROWS))
    }
}

/// The last `rows` rows of `screen` that end at its last non-blank row.
///
/// Why not the bottom rows of the pane: a freshly started Claude Code draws
/// its banner and input box at the top of a tall pane and leaves every row
/// below blank. The bottom rows then hold nothing, no rule matches, and the
/// tab stays Working forever (the model buttons refused every pick).
pub(super) fn content_tail(screen: &str, rows: usize) -> String {
    let lines: Vec<&str> = screen.lines().collect();
    let end = lines.iter().rposition(|line| !line.trim().is_empty()).map_or(0, |last| last + 1);
    lines[end.saturating_sub(rows)..end].join("\n")
}

/// Logs which way a pane's screen check went, once per change, so a tab stuck
/// in one agent state shows the reason in the log without a 1 Hz flood.
pub(super) fn trace_screen_path(pane: u64, path: String) {
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local! {
        static LAST: RefCell<HashMap<u64, String>> = RefCell::new(HashMap::new());
    }
    LAST.with(|last| {
        let mut last = last.borrow_mut();
        if last.get(&pane) != Some(&path) {
            log::info!("agent screen path: pane={pane} {path}");
            last.insert(pane, path);
        }
    });
}
