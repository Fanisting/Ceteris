//! Next prompt suggestions (Ceteris feature `next-prompt`, ADR-025): pure rules
//! for guessing the next message a user sends to Claude Code or Codex from the
//! end of the terminal screen.
//!
//! Ceteris delivers the guess as a chip over the terminal; a click types it
//! without Enter. Pebrel's native composer adapters (`crate::prompt_suggestions`)
//! are a different delivery of the same idea and stay off unless the user turns
//! on `ceteris_next_prompt_native`.
//!
//! Provider, model and key come from Pebrel's provider store and the
//! `prompt_suggestions_*` settings, so there is one place to configure them.
//!
//! Do not put GPUI, network or file access here; see `client.rs`, `usage.rs`
//! and `frequent.rs`.

pub(crate) mod client;
pub(crate) mod frequent;
pub(crate) mod recommended;
pub(crate) mod usage;

use std::sync::LazyLock;

use regex::Regex;

/// Only the end of the screen matters, and input size is the running cost.
pub(crate) const MAX_SCREEN_CHARS: usize = 4_000;
/// Rows of the terminal tail read when an agent finishes.
pub(crate) const SCREEN_LINES: usize = 60;
const MAX_SUGGESTION_CHARS: usize = 160;

pub(crate) const SYSTEM: &str = "You predict the next message a developer will send to their \
AI coding agent. You are given the end of the terminal screen. Reply with only that message: \
one short direct instruction of at most 15 words, in the language the developer writes in. No \
quotes, no explanation. If no next step is clear, reply NONE.";

/// A message the developer has sent to Claude Code or Codex several times.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FrequentPrompt {
    pub text: String,
    pub count: usize,
}

/// The agents a suggestion is made for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SuggestAgent {
    Claude,
    Codex,
}

impl SuggestAgent {
    /// Maps the pane's running program (hook source or screen identity).
    pub(crate) fn from_program(program: &str) -> Option<Self> {
        match program {
            "claude" | "claude-code" => Some(Self::Claude),
            "codex" => Some(Self::Codex),
            _ => None,
        }
    }
}

/// Which agent is on screen when the program is unknown. Sessions are often
/// plain shells where the user typed `claude`, so the screen is read too.
/// Codex first: its screen also says "? for shortcuts".
pub(crate) fn detect_agent(program: Option<&str>, screen: &str) -> Option<SuggestAgent> {
    if let Some(agent) = program.and_then(SuggestAgent::from_program) {
        return Some(agent);
    }
    static CODEX: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)Ask Codex|app=codex|ctrl\s*\+\s*t\s+transcript|context left|OpenAI Codex")
            .expect("codex screen pattern compiles")
    });
    static CLAUDE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\? for shortcuts|shift\+tab to cycle")
            .expect("claude screen pattern compiles")
    });
    if CODEX.is_match(screen) {
        return Some(SuggestAgent::Codex);
    }
    CLAUDE.is_match(screen).then_some(SuggestAgent::Claude)
}

/// The system message, with the developer's habits added when there are any.
pub(crate) fn system_prompt(frequent: &[FrequentPrompt]) -> String {
    if frequent.is_empty() {
        return SYSTEM.to_owned();
    }
    let lines: Vec<String> =
        frequent.iter().map(|f| format!("- {} ({} times)", f.text, f.count)).collect();
    format!(
        "{SYSTEM}\n\nThis developer often sends these exact messages:\n{}\nWhen one of them fits \
         what the screen shows, reply with it word for word.",
        lines.join("\n")
    )
}

/// The last [`MAX_SCREEN_CHARS`] characters of the screen.
pub(crate) fn screen_tail(screen: &str) -> &str {
    let count = screen.chars().count();
    if count <= MAX_SCREEN_CHARS {
        return screen;
    }
    let skip = count - MAX_SCREEN_CHARS;
    let start = screen.char_indices().nth(skip).map_or(screen.len(), |(index, _)| index);
    &screen[start..]
}

/// Turns a model reply into text fit to type, or `None` when there is
/// nothing to offer. Only the first line counts; prompt marks and quotes go.
pub(crate) fn clean_suggestion(reply: &str) -> Option<String> {
    let first = reply.trim().lines().next().unwrap_or("");
    let text = first
        .trim_start_matches(['>', '›', '❯', ' ', '\t'])
        .trim_start_matches(['"', '\'', '“', '‘', '`'])
        .trim_end_matches(['"', '\'', '”', '’', '`'])
        .trim();
    let none = text.trim_end_matches('.').eq_ignore_ascii_case("none");
    if text.is_empty()
        || none
        || text.chars().count() > MAX_SUGGESTION_CHARS
        || text.chars().any(char::is_control)
    {
        return None;
    }
    Some(text.to_owned())
}

/// Focus reports (`ESC [ I`, `ESC [ O`) are not typing. Claude Code turns on
/// focus reporting, so pressing the chip can send `ESC [ O`; treating that as
/// typing would hide the chip between mouse down and click.
pub(crate) fn is_focus_report(bytes: &[u8]) -> bool {
    !bytes.is_empty()
        && bytes.len() % 3 == 0
        && bytes.chunks(3).all(|chunk| chunk == b"\x1b[I" || chunk == b"\x1b[O")
}

/// Asks the configured provider for a guess for `screen`. Blocking; run on a
/// background thread. Records the call's cost; a failure to record is logged,
/// not returned, since the guess itself succeeded.
///
/// # Errors
/// Predictions are not configured or the provider call failed; see
/// [`client::configured_provider`] and [`client::complete`].
pub(crate) fn suggest(screen: &str) -> Result<Option<String>, String> {
    let provider = client::configured_provider()?;
    let habits = frequent::read(&frequent::history_files());
    let system = system_prompt(&habits);
    let reply = client::complete(
        &provider,
        &client::Ask {
            system: &system,
            user: screen_tail(screen),
            max_tokens: 60,
            temperature: 0.3,
            timeout: std::time::Duration::from_secs(8),
        },
    )?;
    if let Err(error) = usage::record(&usage::store_path(), reply.usage.as_ref(), &reply.model) {
        log::warn!("next_prompt: {error}");
    }
    Ok(clean_suggestion(&reply.text))
}

#[cfg(test)]
#[path = "next_prompt/tests.rs"]
mod tests;
