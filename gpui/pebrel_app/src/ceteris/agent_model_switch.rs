//! Switching the model or effort of a running Claude Code or Codex tab by
//! relaunching the agent in the same tab (`model-effort`, ADR-038), ported
//! from Electron `M:agent-model-switch.ts`.
//!
//! Sequence: clear any draft (Ctrl-K and Ctrl-U, one key per write), type
//! `/exit`, press Enter only when the input line reads exactly `/exit`, wait
//! for the shell prompt (OSC 133), read the id the agent printed on exit,
//! then type the agent command with resume and model flags. The caller's veil
//! stays until the relaunched agent shows its input box on a quiet screen.
//!
//! Why not the agents' own `/model`: Claude Code saves that pick as the
//! user's global default, so one tab's choice would leak into every new
//! session. Never type `/model`.
//!
//! The sequence is generic over [`SwitchPane`] so tests drive it with a fake
//! and a fake clock; the GPUI driver is `terminal/view/ceteris_model.rs`.
//! Do not touch PTYs, files or GPUI from here.

use std::future::Future;

use super::agent_model::{
    INPUT_LINE_ROWS, ModelAgent, agent_input_after, exit_resume_id, input_line_reads,
    relaunch_args, shell_command_line,
};

/// How long the agent gets to exit after `/exit`.
pub(crate) const EXIT_TIMEOUT_MS: u64 = 20_000;
/// Text first, Enter after this delay, so the agent does not take the burst as a paste.
pub(crate) const SUBMIT_DELAY_MS: u64 = 150;
/// After the prompt is back, let the shell finish drawing it.
pub(crate) const PROMPT_SETTLE_MS: u64 = 300;
/// Each press reaches one wrapped row in Claude Code; on an empty box both
/// keys do nothing. One key per write: 80 keys in one write reached Claude
/// Code as a paste and cleared nothing (Electron, 2026-11-10).
pub(crate) const CLEAR_PRESSES: usize = 30;
const CLEAR_KEY_GAP_MS: u64 = 12;
/// How long the typed `/exit` gets to show in the input box.
pub(crate) const INPUT_CHECK_MS: u64 = 2_000;
const POLL_MS: u64 = 100;
pub(crate) const READY_TIMEOUT_MS: u64 = 60_000;
pub(crate) const READY_POLL_MS: u64 = 200;
/// Claude Code draws the box early and then fills the resumed conversation above it.
pub(crate) const READY_QUIET_MS: u64 = 600;
/// The box counts after this long even on a screen that keeps changing.
pub(crate) const READY_BUSY_SCREEN_MS: u64 = 3_000;
const EXIT_COMMAND: &str = "/exit";
const PLACEHOLDER_ID: &str = "00000000-0000-0000-0000-000000000000";

/// One terminal pane as the switch sees it.
pub(crate) trait SwitchPane {
    /// Types raw text without Enter. False when the pane is gone.
    fn write(&mut self, text: &str) -> bool;
    /// Presses Enter in the program's keyboard protocol. False when gone.
    fn enter(&mut self) -> bool;
    /// The visible screen as text; `None` when the pane is gone.
    fn screen(&mut self) -> Option<String>;
    /// The shell shows its prompt (no command running).
    fn shell_prompt(&mut self) -> bool;
    /// The agent stopped at a question (approval, trust prompt).
    fn blocked(&mut self) -> bool;
    /// Submits a command line once the shell is ready for it.
    fn run(&mut self, line: &str) -> bool;
    fn sleep(&mut self, ms: u64) -> impl Future<Output = ()>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Plan {
    pub agent: ModelAgent,
    pub model: String,
    pub effort: String,
    /// The pane's conversation id from agent hooks, used when the agent
    /// printed none on exit. Never a guess from the folder.
    pub known_id: Option<String>,
    /// Claude Code `--session-id` for a fresh start when no id is known.
    pub new_id: String,
}

/// Why the wait for the relaunched agent ended (only logged).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ready {
    Ready,
    Blocked,
    Shell,
    Exited,
    Timeout,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Relaunched {
        line: String,
        resumed: bool,
        ready: Ready,
    },
    /// The relaunch line cannot be typed; the agent was not touched.
    CannotRestart(String),
    /// The input box did not read `/exit` after clearing; Enter not pressed.
    InputNotClear,
    /// No shell prompt after `/exit`; nothing typed.
    ExitTimeout,
    /// The pane closed during the switch.
    Exited,
}

/// A random UUID v4 for Claude Code `--session-id`.
///
/// # Errors
/// The OS random source failed.
pub(crate) fn new_session_id() -> Result<String, String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b)
        .map_err(|error| format!("new session id: OS random failed ({error})"))?;
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let hex: String = b.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]))
}

fn line_for(plan: &Plan, resume_id: Option<&str>) -> Result<String, String> {
    let args = relaunch_args(plan.agent, &plan.model, &plan.effort, resume_id, &plan.new_id)?;
    shell_command_line(plan.agent.command(), &args)
}

/// Runs the whole switch. Expected failures come back as an [`Outcome`].
pub(crate) async fn relaunch(pane: &mut impl SwitchPane, plan: &Plan) -> Outcome {
    // Check the line can be typed at all before the agent is stopped.
    let known = plan.known_id.as_deref();
    if let Err(error) = line_for(plan, Some(PLACEHOLDER_ID)).and_then(|_| line_for(plan, known)) {
        return Outcome::CannotRestart(error);
    }
    for key in
        std::iter::repeat_n("\x0b", CLEAR_PRESSES).chain(std::iter::repeat_n("\x15", CLEAR_PRESSES))
    {
        if !pane.write(key) {
            return Outcome::Exited;
        }
        pane.sleep(CLEAR_KEY_GAP_MS).await;
    }
    if !pane.write(EXIT_COMMAND) {
        return Outcome::Exited;
    }
    if !wait_for_input(pane).await {
        pane.write(&"\x7f".repeat(EXIT_COMMAND.len()));
        return Outcome::InputNotClear;
    }
    pane.sleep(SUBMIT_DELAY_MS).await;
    if !pane.enter() {
        return Outcome::Exited;
    }
    match wait_for_shell(pane).await {
        Some(true) => {},
        Some(false) => return Outcome::ExitTimeout,
        None => return Outcome::Exited,
    }
    pane.sleep(PROMPT_SETTLE_MS).await;
    let Some(screen) = pane.screen() else { return Outcome::Exited };
    // The printed id is exact, also after /clear or an in-agent /resume.
    let resume_id = exit_resume_id(plan.agent, &screen).or_else(|| plan.known_id.clone());
    let line = match line_for(plan, resume_id.as_deref()) {
        Ok(line) => line,
        Err(error) => return Outcome::CannotRestart(error),
    };
    if !pane.run(&line) {
        return Outcome::Exited;
    }
    let ready = wait_for_agent(pane, &line).await;
    Outcome::Relaunched { line, resumed: resume_id.is_some(), ready }
}

async fn wait_for_input(pane: &mut impl SwitchPane) -> bool {
    let mut waited = 0;
    while waited <= INPUT_CHECK_MS {
        let Some(screen) = pane.screen() else { return false };
        // In a short chat the box follows the text, with blank rows below it.
        let rows: Vec<&str> = screen.trim_end().lines().collect();
        let tail = rows[rows.len().saturating_sub(INPUT_LINE_ROWS)..].join("\n");
        if input_line_reads(&tail, EXIT_COMMAND) {
            return true;
        }
        pane.sleep(POLL_MS).await;
        waited += POLL_MS;
    }
    false
}

/// `Some(true)` once the shell prompt is back, `Some(false)` on timeout,
/// `None` when the pane closed.
async fn wait_for_shell(pane: &mut impl SwitchPane) -> Option<bool> {
    let mut waited = 0;
    while waited <= EXIT_TIMEOUT_MS {
        pane.screen()?;
        if pane.shell_prompt() {
            return Some(true);
        }
        pane.sleep(POLL_MS).await;
        waited += POLL_MS;
    }
    Some(false)
}

/// Waits until the relaunched agent can take input: its box below the typed
/// line on a screen unchanged for [`READY_QUIET_MS`] (or for
/// [`READY_BUSY_SCREEN_MS`] on a changing screen), or a question. The shell
/// prompt coming back after the agent started means it did not start.
pub(crate) async fn wait_for_agent(pane: &mut impl SwitchPane, line: &str) -> Ready {
    let (mut last, mut quiet_for, mut box_for, mut started) = (String::new(), 0, 0, false);
    let mut waited = 0;
    while waited <= READY_TIMEOUT_MS {
        let Some(screen) = pane.screen() else { return Ready::Exited };
        let prompt = pane.shell_prompt();
        if started && prompt {
            return Ready::Shell;
        }
        started |= !prompt;
        if pane.blocked() {
            return Ready::Blocked;
        }
        quiet_for = if screen == last { quiet_for + READY_POLL_MS } else { 0 };
        box_for = if agent_input_after(&screen, line) { box_for + READY_POLL_MS } else { 0 };
        last = screen;
        if box_for > 0 && (quiet_for >= READY_QUIET_MS || box_for >= READY_BUSY_SCREEN_MS) {
            return Ready::Ready;
        }
        pane.sleep(READY_POLL_MS).await;
        waited += READY_POLL_MS;
    }
    Ready::Timeout
}

#[cfg(test)]
#[path = "agent_model_switch_tests.rs"]
mod tests;
