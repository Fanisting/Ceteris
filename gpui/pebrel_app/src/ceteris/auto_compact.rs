//! Automatic `/compact` (`auto-compact`): when a Claude Code or Codex tab
//! finishes a turn with more context than the user's threshold, Ceteris types
//! `/compact` and presses Enter. Off until the user sets a threshold.
//!
//! When it is sent:
//!
//! ```text
//! turn seen --quiet for SETTLE, no typing for TYPING_QUIET--> due
//! due --fresh reading below the threshold--> handled, wait for the next turn
//! due --fresh reading at or over it--> try to send --sent--> wait for a
//!                                      reading below the threshold
//!                                  --box not empty--> wait for the next turn
//! ```
//!
//! Waiting for a low reading after a send means a failed or cancelled
//! compaction is never repeated in a loop.
//!
//! The box is checked by typing first: an agent's grey hint in an empty box
//! reads like a draft in the screen text. A draft makes the line read
//! `draft/compact`; the eight characters are then taken back.
//!
//! Pure: no GPUI, files or terminal. The driver is
//! `terminal/view/ceteris_auto_compact.rs`.

use std::time::{Duration, Instant};

use super::agent_model::is_input_row;
use super::agent_model_switch::{INPUT_CHECK_MS, SUBMIT_DELAY_MS, SwitchPane};
use crate::ai_agents::AgentStatus;

const COMMAND: &str = "/compact";
const POLL_MS: u64 = 100;
/// Between two tool calls an agent can look done for a moment.
const SETTLE: Duration = Duration::from_secs(3);
/// The user may be writing the next prompt.
const TYPING_QUIET: Duration = Duration::from_secs(10);

#[derive(Debug, Default)]
pub(crate) struct Tracker {
    /// A turn ran in this pane and was not handled yet. A restored tab has
    /// none, so opening Ceteris never compacts old conversations.
    turn: bool,
    quiet_since: Option<Instant>,
    typed_at: Option<Instant>,
    /// `/compact` was sent and no reading below the threshold came since.
    sent: bool,
}

impl Tracker {
    pub(crate) fn observe(&mut self, status: AgentStatus, now: Instant) {
        match status {
            AgentStatus::Working => {
                self.turn = true;
                self.quiet_since = None;
            },
            AgentStatus::Blocked => self.quiet_since = None,
            AgentStatus::Done | AgentStatus::Idle => {
                self.quiet_since.get_or_insert(now);
            },
            // The agent left the pane; the next one is another conversation.
            AgentStatus::Unknown => *self = Self::default(),
        }
    }

    pub(crate) fn typed(&mut self, now: Instant) {
        self.typed_at = Some(now);
    }

    /// Since when the finished turn waits for a decision; `None` while there
    /// is nothing to decide. Only a reading started after this instant counts.
    pub(crate) fn due(&self, now: Instant) -> Option<Instant> {
        let since = self.quiet_since?;
        let settled = now.saturating_duration_since(since) >= SETTLE;
        let typing =
            self.typed_at.is_some_and(|at| now.saturating_duration_since(at) < TYPING_QUIET);
        (self.turn && !self.sent && settled && !typing).then_some(since)
    }

    /// Folds one context reading started at `read_at`. True when `/compact`
    /// should be sent now; the turn then counts as handled.
    pub(crate) fn reading(
        &mut self,
        tokens: u64,
        threshold: u32,
        read_at: Instant,
        now: Instant,
    ) -> bool {
        let over = tokens >= u64::from(threshold);
        if !over {
            self.sent = false;
        }
        if self.due(now).is_none_or(|since| read_at < since) {
            return false;
        }
        self.turn = false;
        over
    }

    pub(crate) fn mark_sent(&mut self) {
        self.sent = true;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Sent,
    /// The box held a draft (now unchanged again) or did not show the command.
    BoxNotEmpty,
    /// The box changed between the check and Enter: the user is typing. The
    /// text stays, since taking characters back could remove the user's.
    Interrupted,
    Exited,
}

/// Input rows that read exactly `/compact`. Claude Code may draw the
/// command's argument hint after it, in angle or square brackets.
fn command_rows(screen: &str) -> usize {
    screen
        .lines()
        .filter(|row| is_input_row(row))
        .filter(|row| {
            let text: String = row.chars().skip(2).collect();
            text.trim_end().strip_prefix(COMMAND).is_some_and(|rest| {
                rest.is_empty()
                    || rest.trim_start().starts_with(['<', '[']) && rest.starts_with(' ')
            })
        })
        .count()
}

/// Types `/compact` and presses Enter only when the input box shows exactly
/// that. An earlier `/compact` in the visible history looks like an input
/// row, so the count must grow.
pub(crate) async fn send(pane: &mut impl SwitchPane) -> Outcome {
    let Some(before) = pane.screen().map(|screen| command_rows(&screen)) else {
        return Outcome::Exited;
    };
    if !pane.write(COMMAND) {
        return Outcome::Exited;
    }
    let mut waited = 0;
    loop {
        let Some(screen) = pane.screen() else { return Outcome::Exited };
        if command_rows(&screen) > before {
            break;
        }
        if waited >= INPUT_CHECK_MS {
            pane.write(&"\x7f".repeat(COMMAND.len()));
            return Outcome::BoxNotEmpty;
        }
        pane.sleep(POLL_MS).await;
        waited += POLL_MS;
    }
    pane.sleep(SUBMIT_DELAY_MS).await;
    match pane.screen() {
        None => Outcome::Exited,
        Some(screen) if command_rows(&screen) <= before => Outcome::Interrupted,
        Some(_) if pane.enter() => Outcome::Sent,
        Some(_) => Outcome::Exited,
    }
}

#[cfg(test)]
#[path = "auto_compact_tests.rs"]
mod tests;
