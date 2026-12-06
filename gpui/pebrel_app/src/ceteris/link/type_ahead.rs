//! Type ahead on remote agent tabs (ADR-047), ported from the Electron
//! `type-ahead.ts` rule for rule.
//!
//! Over Ceteris Link every key goes to the host and back before it shows, and
//! a busy agent redraws slowly, so typing a prompt stalls. Here the prompt
//! stays on this machine while the user types and goes to the host in one
//! message on Enter.
//!
//! - [`TypeAhead`] only decides: it returns what to write; the view draws the
//!   held text and sends the writes.
//! - Plain text, Backspace, Ctrl+U, Ctrl+W and Ctrl+C edit the held text;
//!   Shift+Enter or Ctrl+J (`\n`) add a line; Enter submits: the text, then
//!   Enter after [`SUBMIT_DELAY_MS`], because Claude Code reads text and Enter
//!   in one chunk as a paste.
//! - Only while the agent waits at its own input box ([`agent_prompt_ready`]).
//!   An approval or choice prompt gets its keys at once; held text waits.
//! - `/`, `!`, `#` at the start of the input and `@` anywhere open the agent's
//!   menus, so the rest of that message goes key by key ("live") until Enter
//!   or Ctrl+C. Arrows, Tab and other control keys first flush the held text,
//!   then pass. Esc passes and keeps the text; a second Esc clears it.
//! - Terminal replies and mouse reports always pass untouched.
//! - A paste of more than [`LONG_PASTE_LINES`] lines goes at once, after the
//!   held text (2026-11-22, option D).
//! - `name:` commands expand inside the held text.
//!
//! Do not decide here whether a pane is remote, and do not wrap text in
//! bracketed paste markers; the view knows the terminal's modes.

use pebrel_settings::ceteris::name_commands::NameCommand;

/// Pause between the text and the Enter that sends it.
pub(crate) const SUBMIT_DELAY_MS: u64 = 150;
/// More lines than this make a paste go out at once.
pub(crate) const LONG_PASTE_LINES: usize = 3;

const PASTE_START: &str = "\x1b[200~";
const PASTE_END: &str = "\x1b[201~";
/// Rows `claude_input_box` walks above and below the cursor.
const MAX_INPUT_ROWS: usize = 60;

/// What the view writes to the pane, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Write {
    /// Raw key bytes.
    Key(String),
    /// Text to type into the agent's input (a paste if it has lines).
    Text(String),
    /// Text to type, then Enter after a pause.
    Submit(String),
}

#[derive(Debug, Default)]
pub(crate) struct TypeAhead {
    buffered: String,
    /// The rest of this message goes key by key.
    live: bool,
    /// Something of this message already reached the agent.
    started: bool,
    /// The previous key was Esc.
    after_esc: bool,
}

fn key(data: &str) -> Write {
    Write::Key(data.to_owned())
}

fn is_mouse_report(data: &str) -> bool {
    let Some(body) = data.strip_prefix("\x1b[") else { return false };
    if let Some(sgr) = body.strip_prefix('<') {
        let Some(core) = sgr.strip_suffix(['M', 'm']) else { return false };
        let parts: Vec<&str> = core.split(';').collect();
        return parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    }
    body.starts_with('M') && body.chars().count() == 4
}

fn is_edit_key(data: &str) -> bool {
    matches!(data, "\x7f" | "\x08" | "\x03" | "\x15" | "\x17" | "\n")
}

fn has_control(data: &str) -> bool {
    data.chars().any(|c| (c as u32) < 0x20 || c == '\x7f')
}

impl TypeAhead {
    /// Starts from held text saved before a reconnect.
    pub(crate) fn with_text(text: String) -> Self {
        Self { buffered: text, ..Self::default() }
    }

    /// Text typed but not sent.
    pub(crate) fn text(&self) -> &str {
        &self.buffered
    }

    /// True while keys go straight through.
    pub(crate) fn is_live(&self) -> bool {
        self.live
    }

    /// Feeds one chunk the terminal would send. Returns the writes to send
    /// now; empty when the key only edited the held text.
    pub(crate) fn feed(&mut self, data: &str, names: &[NameCommand]) -> Vec<Write> {
        if crate::ceteris::name_commands::is_terminal_reply(data) || is_mouse_report(data) {
            return vec![key(data)];
        }
        let after_esc = self.after_esc;
        self.after_esc = data == "\x1b";

        if self.live {
            if data == "\r" || data == "\x03" {
                self.new_message();
            }
            return vec![key(data)];
        }
        if data == "\r" {
            if self.buffered.is_empty() {
                self.new_message();
                return vec![key(data)];
            }
            let text = std::mem::take(&mut self.buffered);
            self.new_message();
            return vec![Write::Submit(text)];
        }
        if self.buffered.is_empty() && is_edit_key(data) {
            if data == "\x03" {
                self.new_message();
            }
            return vec![key(data)];
        }
        match data {
            "\x7f" | "\x08" => {
                self.buffered.pop();
                return Vec::new();
            },
            "\x03" => {
                self.buffered.clear();
                return Vec::new();
            },
            "\x15" => {
                let keep = self.buffered.rfind('\n').map_or(0, |i| i + 1);
                self.buffered.truncate(keep);
                return Vec::new();
            },
            "\x17" => {
                let trimmed = self.buffered.trim_end_matches(|c: char| c.is_whitespace() && c != '\n').len();
                self.buffered.truncate(trimmed);
                let word = self.buffered.trim_end_matches(|c: char| !c.is_whitespace()).len();
                self.buffered.truncate(word);
                return Vec::new();
            },
            "\n" => {
                self.buffered.push('\n');
                return Vec::new();
            },
            "\x1b" => {
                if after_esc {
                    self.buffered.clear();
                    self.after_esc = false;
                    return Vec::new();
                }
                return vec![key(data)];
            },
            _ => {},
        }
        if let Some(inner) = data.strip_prefix(PASTE_START).and_then(|d| d.strip_suffix(PASTE_END)) {
            self.buffered.push_str(&inner.replace("\r\n", "\n").replace('\r', "\n"));
            return Vec::new();
        }
        if has_control(data) {
            let mut out = self.flush();
            out.push(key(data));
            return out;
        }
        if self.buffered.is_empty() && !self.started && data.starts_with(['/', '!', '#']) {
            self.live = true;
            return vec![key(data)];
        }
        if let Some(at) = data.find('@') {
            self.buffered.push_str(&data[..at]);
            let mut out = self.flush();
            self.live = true;
            out.push(key(&data[at..]));
            return out;
        }
        if (data == ":" || data == "：")
            && let Some(expanded) = self.expand_name(names)
        {
            return expanded;
        }
        self.buffered.push_str(data);
        Vec::new()
    }

    /// Adds pasted or dropped text. False when the message is live; the caller
    /// then sends the text as usual.
    pub(crate) fn insert(&mut self, text: &str) -> bool {
        if self.live {
            return false;
        }
        self.buffered.push_str(&text.replace("\r\n", "\n").replace('\r', "\n"));
        true
    }

    /// Puts back text whose send failed, ahead of anything typed since.
    pub(crate) fn restore(&mut self, text: &str) {
        self.buffered.insert_str(0, text);
        self.new_message();
    }

    /// Before a long paste that goes at once: the held text to type first.
    pub(crate) fn before_immediate_paste(&mut self) -> Vec<Write> {
        let out = self.flush();
        self.started = true;
        self.after_esc = false;
        out
    }

    fn expand_name(&mut self, names: &[NameCommand]) -> Option<Vec<Write>> {
        let line_start = self.buffered.rfind('\n').map_or(0, |i| i + 1);
        let line = &self.buffered[line_start..];
        let word_start = line
            .char_indices()
            .rev()
            .take_while(|(_, c)| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
            .last()
            .map(|(i, _)| i)?;
        let word_start = word_start + line[word_start..].find(|c: char| c.is_ascii_alphanumeric())?;
        let before = line[..word_start].chars().next_back();
        let at_start = !self.started && line_start == 0;
        if !before.map_or(at_start, char::is_whitespace) {
            return None;
        }
        let command = crate::ceteris::name_commands::find(names, &line[word_start..])?.command.clone();
        self.buffered.truncate(line_start + word_start);
        self.buffered.push_str(&command);
        if !self.started && self.buffered == command && command.starts_with(['/', '!', '#']) {
            // A command alone: type it now so the agent's menu opens on it.
            let out = self.flush();
            self.live = true;
            return Some(out);
        }
        Some(Vec::new())
    }

    fn flush(&mut self) -> Vec<Write> {
        if self.buffered.is_empty() {
            return Vec::new();
        }
        self.started = true;
        vec![Write::Text(std::mem::take(&mut self.buffered))]
    }

    fn new_message(&mut self) {
        self.live = false;
        self.started = false;
    }
}

/// Lines of pasted text, not counting trailing empty lines.
pub(crate) fn pasted_line_count(text: &str) -> usize {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<&str> = normalized.split('\n').collect();
    while lines.last() == Some(&"") {
        lines.pop();
    }
    lines.len()
}

pub(crate) fn is_long_paste(text: &str) -> bool {
    pasted_line_count(text) > LONG_PASTE_LINES
}

fn is_continuation(row: Option<&String>) -> bool {
    row.is_some_and(|row| row.is_empty() || row.starts_with("  "))
}

fn is_rule(row: Option<&String>) -> bool {
    let Some(row) = row else { return false };
    let t = row.trim();
    let count = t.chars().count();
    if count < 20 || !t.starts_with('─') || !t.ends_with('─') {
        return false;
    }
    t.chars().filter(|c| *c == '─').count() * 5 >= count * 4
}

/// True when the input row is inside Claude Code's input box: a `❯` row,
/// continuation rows indented two spaces, framed by full width rules.
pub(crate) fn claude_input_box(viewport: &[String], input_row: usize) -> bool {
    let mut top = input_row;
    while top > 0 && input_row - top < MAX_INPUT_ROWS && is_continuation(viewport.get(top)) {
        top -= 1;
    }
    let Some(prompt) = viewport.get(top) else { return false };
    if !(prompt == "❯" || prompt.starts_with("❯ ") || prompt.starts_with("❯\u{a0}")) {
        return false;
    }
    if top == 0 || !is_rule(viewport.get(top - 1)) {
        return false;
    }
    for row in input_row + 1..viewport.len().min(input_row + MAX_INPUT_ROWS + 1) {
        if is_rule(viewport.get(row)) {
            return true;
        }
        if !is_continuation(viewport.get(row)) {
            return false;
        }
    }
    false
}

/// An approval or choice prompt is on screen: keys must reach the agent, so
/// a digit picks an option at once. The quick check sees the pointer on a
/// numbered row; the full reader (`crate::ceteris::choice_prompt`, as
/// Electron asks its blocked detector here) also sees the pointer on an
/// unnumbered row such as "Chat about this" or "Submit", where the quick
/// check misses and the digits were held as prompt text.
fn choice_prompt(viewport: &[String]) -> bool {
    let quick = viewport.iter().any(|row| {
        let t = row.trim_start_matches(|c: char| c == '│' || c.is_whitespace());
        let numbered = |rest: &str| rest.trim_start().chars().next().is_some_and(|c| c.is_ascii_digit()) && rest.contains('.');
        t.strip_prefix('❯').or_else(|| t.strip_prefix('›')).is_some_and(numbered)
            || t.starts_with("Do you want to")
    });
    quick || crate::ceteris::choice_prompt::read_choice_prompt(&viewport.join("
")).is_some()
}

/// True when the agent waits at its own input box, so typed keys are prompt
/// text: its footer is on or below the cursor row, or the cursor sits in
/// Claude Code's input box. In the alternate screen only the box counts.
pub(crate) fn agent_prompt_ready(viewport: &[String], input_row: usize, alternate: bool) -> bool {
    let below = viewport.get(input_row..).map(|rows| rows.join("\n")).unwrap_or_default();
    let footer = !alternate && crate::ceteris::next_prompt::detect_agent(None, &below).is_some();
    if !footer && !claude_input_box(viewport, input_row) {
        return false;
    }
    !choice_prompt(viewport)
}

#[cfg(test)]
#[path = "type_ahead_tests.rs"]
mod tests;
