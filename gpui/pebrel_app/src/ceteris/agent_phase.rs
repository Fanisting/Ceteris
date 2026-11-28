//! Ceteris agent phase (ADR-021, ADR-063): the tab-level vocabulary the wave,
//! the done dot, the choice notice and the done notification read.
//!
//! One source of agent state: Pebrel's `ai_hook::lifecycle::AgentActivity`
//! already arbitrates hook > title > screen for every agent it knows. This
//! module does not keep a second phase. It only adds what Ceteris shows and
//! Pebrel does not have:
//! - the projection of `AgentStatus` onto the three Ceteris phases;
//! - the kind of work (generating, tool, waiting) and the pace, read from
//!   Claude Code's spinner line and tool header (screen only, ADR-021);
//! - "done while unseen": the done dot stays until the tab is opened once,
//!   then stays gone until the next turn.
//!
//! Pure: no GPUI, no terminal, no clock. The view feeds screen text and a
//! millisecond timestamp.
//!
//! Do not put hook or screen arbitration here; that is `lifecycle.rs` and its
//! `hook_screen` child module.

use std::sync::LazyLock;

use regex::Regex;

use crate::ai_agents::AgentStatus;

/// What a tab shows about its agent. `None` (no phase) means a plain shell or
/// an agent that has not been identified, which keeps Pebrel's own badges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgentPhase {
    Working,
    Blocked,
    Done,
}

impl AgentPhase {
    /// Idle and Unknown have no phase: an agent that just started and has
    /// not run a turn is not "done".
    pub(crate) fn of(status: AgentStatus) -> Option<Self> {
        match status {
            AgentStatus::Working => Some(Self::Working),
            AgentStatus::Blocked => Some(Self::Blocked),
            AgentStatus::Done => Some(Self::Done),
            AgentStatus::Idle | AgentStatus::Unknown => None,
        }
    }
}

/// The kind of work a working agent shows on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgentWork {
    /// Tokens are flowing.
    Generating,
    /// A tool header with a live timer and its result line are on screen.
    Tool,
    /// The spinner runs but the token counter stands still (hooks, API start).
    Waiting,
}

/// Non-empty rows searched for the spinner and tool header.
const SEARCH_ROWS: usize = 20;
/// Tokens per second that counts as generating rather than waiting.
const GENERATING_MIN_RATE: f64 = 2.0;
/// Tokens per second that reads as full pace.
const FULL_PACE_RATE: f64 = 80.0;

/// Claude Code's spinner line: a star glyph, a verb, an ellipsis
/// ("✻ Cogitating…"). The end-of-turn summary ("✳ Baked for 14m") uses the
/// same glyphs but no ellipsis, so it does not match.
static SPINNER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*[✶✻✽✢✳·*] \S+…").expect("spinner regex compiles"));
/// "↓ 94 tokens", "↓ 1.9k tokens".
static TOKENS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"↓ ([\d.]+)(k?) tokens").expect("token regex compiles"));
/// A running tool's header: text, then a live timer outside parentheses
/// ("● Running the ping command · 14s"). A finished tool has no timer.
static TOOL_HEADER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^[^(\n]*\S · (?:\d+h )?(?:\d+m )?\d+s$").expect("tool header regex compiles")
});
/// The result line under a tool header.
static TOOL_BODY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*⎿\s").expect("tool body regex compiles"));

/// The last non-empty rows, so blank padding does not push markers out.
fn screen_tail(screen: &str, rows: usize) -> String {
    let lines: Vec<&str> = screen.lines().filter(|row| !row.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(rows)..].join("\n")
}

/// What the screen of a working agent shows, before the token rate is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WorkSignals {
    pub tool: bool,
    pub spinner: bool,
    pub tokens: Option<u64>,
}

pub(crate) fn read_work_signals(screen: &str) -> WorkSignals {
    let tail = screen_tail(screen, SEARCH_ROWS);
    let tokens = TOKENS.captures(&tail).and_then(|captures| {
        let value: f64 = captures[1].parse().ok()?;
        let scaled = if captures[2].is_empty() { value } else { value * 1000.0 };
        scaled.is_finite().then(|| scaled.round() as u64)
    });
    WorkSignals {
        tool: TOOL_HEADER.is_match(&tail) && TOOL_BODY.is_match(&tail),
        spinner: SPINNER.is_match(&tail),
        tokens,
    }
}

/// A smoothed token rate carried from one screen read to the next.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TokenRate {
    pub tokens: u64,
    pub at_ms: u64,
    /// Tokens per second, smoothed.
    pub rate: f64,
}

/// Folds one token reading into the smoothed rate. `None` tokens end the turn.
pub(crate) fn update_token_rate(
    previous: Option<TokenRate>,
    tokens: Option<u64>,
    at_ms: u64,
) -> Option<TokenRate> {
    let tokens = tokens?;
    let Some(previous) = previous.filter(|previous| tokens >= previous.tokens) else {
        // A smaller count means a new turn started from zero.
        return Some(TokenRate { tokens, at_ms, rate: 0.0 });
    };
    if at_ms <= previous.at_ms {
        return Some(previous);
    }
    let seconds = (at_ms - previous.at_ms) as f64 / 1000.0;
    let instant = (tokens - previous.tokens) as f64 / seconds;
    // Counts above 1000 move in steps of 100 ("1.9k"); smooth hard enough to hide them.
    Some(TokenRate { tokens, at_ms, rate: previous.rate * 0.6 + instant * 0.4 })
}

/// Work kind and pace (0.25 to 1 in quarter steps while generating). `None`
/// work means the screen shows no kind (Codex), so the plain wave is drawn.
/// Quarter steps keep redraw-worthy changes down to a few per turn.
pub(crate) fn classify_work(
    signals: WorkSignals,
    rate: Option<TokenRate>,
) -> (Option<AgentWork>, Option<f32>) {
    if signals.tool {
        return (Some(AgentWork::Tool), None);
    }
    if !signals.spinner {
        return (None, None);
    }
    let rate = rate.map_or(0.0, |rate| rate.rate);
    if rate < GENERATING_MIN_RATE {
        return (Some(AgentWork::Waiting), None);
    }
    let pace = ((rate / FULL_PACE_RATE) * 4.0).ceil() / 4.0;
    (Some(AgentWork::Generating), Some(pace.clamp(0.25, 1.0) as f32))
}

/// Per pane Ceteris view of the agent: work, pace and whether a finish was seen.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PhaseTracker {
    phase: Option<AgentPhase>,
    rate: Option<TokenRate>,
    work: Option<AgentWork>,
    pace: Option<f32>,
    done_seen: bool,
}

impl PhaseTracker {
    pub(crate) fn phase(&self) -> Option<AgentPhase> {
        self.phase
    }
    pub(crate) fn work(&self) -> Option<AgentWork> {
        self.work
    }
    pub(crate) fn pace(&self) -> Option<f32> {
        self.pace
    }

    /// Folds the lifecycle status and, while working, one screen read.
    /// Returns whether anything the tab draws changed.
    pub(crate) fn observe(
        &mut self,
        status: AgentStatus,
        screen: Option<&str>,
        at_ms: u64,
    ) -> bool {
        let before = self.clone();
        let phase = AgentPhase::of(status);
        if phase != self.phase {
            // A new turn makes its finish unseen again.
            if phase == Some(AgentPhase::Working) || phase.is_none() {
                self.done_seen = false;
            }
            self.phase = phase;
        }
        if phase == Some(AgentPhase::Working)
            && let Some(screen) = screen
        {
            let signals = read_work_signals(screen);
            self.rate = update_token_rate(self.rate, signals.tokens, at_ms);
            (self.work, self.pace) = classify_work(signals, self.rate);
        } else if phase != Some(AgentPhase::Working) {
            self.rate = None;
            self.work = None;
            self.pace = None;
        }
        *self != before
    }

    /// The user looked at the tab. Only a finish can be seen; ongoing states
    /// stay on screen whether watched or not.
    pub(crate) fn mark_seen(&mut self) -> bool {
        if self.phase == Some(AgentPhase::Done) && !self.done_seen {
            self.done_seen = true;
            return true;
        }
        false
    }

    /// The done dot shows only for a finish nobody has looked at yet.
    pub(crate) fn unseen_done(&self) -> bool {
        self.phase == Some(AgentPhase::Done) && !self.done_seen
    }

    /// A finish that was seen once no longer counts as an event.
    pub(crate) fn done_seen(&self) -> bool {
        self.phase == Some(AgentPhase::Done) && self.done_seen
    }
}

#[cfg(test)]
#[path = "agent_phase_tests.rs"]
mod tests;
