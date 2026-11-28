//! `name:` to command (Ceteris feature `name-commands`, ADR-020): while the
//! user types into a Claude Code or Codex tab, a saved name at the start of a
//! word followed by `:` (or the full width `：`) is replaced by its command.
//! Never presses Enter; other text passes through untouched.
//!
//! [`Tracker`] follows the current input line from the bytes the terminal
//! sends. When the cursor or text moves in a way it cannot follow (arrows,
//! Tab, Ctrl keys) it forgets the line, so a later `:` is left alone.
//!
//! Do not touch terminal state here; the view feeds bytes and writes what
//! [`Tracker::feed`] returns.

use pebrel_settings::ceteris::name_commands::NameCommand;

const DEL: char = '\x7f';
const MAX_LINE: usize = 256;
const PASTE_START: &str = "\x1b[200~";
const PASTE_END: &str = "\x1b[201~";

/// The command for `name`, case-insensitive.
pub(crate) fn find<'a>(commands: &'a [NameCommand], name: &str) -> Option<&'a NameCommand> {
    commands.iter().find(|command| command.name.eq_ignore_ascii_case(name))
}

/// Replies the terminal sends on its own (focus, cursor position, device
/// attributes, OSC/DCS answers, mouse wheel) are not typing.
pub(crate) fn is_terminal_reply(data: &str) -> bool {
    let csi_body = data.strip_prefix("\x1b[");
    data == "\x1b[I"
        || data == "\x1b[O"
        || csi_body.is_some_and(|body| body.starts_with(['?', '>']))
        || csi_body.and_then(|body| body.strip_suffix('R')).is_some_and(|body| {
            body.split_once(';').is_some_and(|(row, col)| {
                !row.is_empty()
                    && !col.is_empty()
                    && row.bytes().chain(col.bytes()).all(|b| b.is_ascii_digit())
            })
        })
        || (data.starts_with("\x1bP") && data.ends_with("\x1b\\") && data.len() > 4)
        || (data.starts_with("\x1b]")
            && data.len() > 3
            && (data.ends_with('\x07') || data.ends_with("\x1b\\")))
        || csi_body.is_some_and(|body| {
            body.starts_with("<6")
                && body.as_bytes().get(2).is_some_and(|b| (b'4'..=b'7').contains(b))
                && (body.ends_with('M') || body.ends_with('m'))
        })
}

/// The name word that ends `line`, when it starts the input or follows
/// whitespace, and its command.
fn trailing_name<'a>(
    line: &str,
    at_start: bool,
    commands: &'a [NameCommand],
) -> Option<(usize, &'a NameCommand)> {
    let word_start = line
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
        .last()
        .map(|(index, _)| index)?;
    // The word must start with a letter or digit; drop leading `_ . -`.
    let word_start = word_start
        + line[word_start..].find(|c: char| c.is_ascii_alphanumeric()).unwrap_or(line.len());
    let word = &line[word_start..];
    if word.is_empty() {
        return None;
    }
    let before = line[..word_start].chars().next_back();
    let boundary = match before {
        None => at_start,
        Some(c) => c.is_whitespace(),
    };
    if !boundary {
        return None;
    }
    find(commands, word).map(|command| (word.chars().count(), command))
}

/// Follows one tab's input line.
#[derive(Debug)]
pub(crate) struct Tracker {
    line: String,
    at_start: bool,
}

impl Default for Tracker {
    fn default() -> Self {
        Self { line: String::new(), at_start: true }
    }
}

impl Tracker {
    /// Feeds one chunk the terminal is about to send and returns what to send
    /// instead (unchanged unless a `name:` was completed).
    pub(crate) fn feed(&mut self, data: &str, commands: &[NameCommand]) -> String {
        if data == ":" || data == "：" {
            if let Some((name_chars, command)) = trailing_name(&self.line, self.at_start, commands)
            {
                let keep = self.line.char_indices().rev().nth(name_chars - 1).map_or(0, |(i, _)| i);
                self.line.truncate(keep);
                self.line.push_str(&command.command);
                self.trim();
                let mut out: String = std::iter::repeat_n(DEL, name_chars).collect();
                out.push_str(&command.command);
                return out;
            }
            self.append(data);
            return data.to_owned();
        }
        if matches!(data, "\r" | "\n" | "\x03" | "\x15") {
            // Enter submits, Ctrl+C and Ctrl+U clear: the next key starts a fresh input.
            self.reset(true);
            return data.to_owned();
        }
        if data == "\x7f" || data == "\x08" {
            self.line.pop();
            return data.to_owned();
        }
        // A lone Esc closes a menu; it moves neither the cursor nor the text.
        if data == "\x1b" || is_terminal_reply(data) {
            return data.to_owned();
        }
        if let Some(text) = data.strip_prefix(PASTE_START).and_then(|d| d.strip_suffix(PASTE_END)) {
            self.append_pasted(text);
            return data.to_owned();
        }
        if data.chars().any(|c| c.is_control()) {
            // Arrows, Home/End, Tab, Alt+key, other Ctrl keys: lost track.
            self.reset(false);
            return data.to_owned();
        }
        self.append(data);
        data.to_owned()
    }

    fn append_pasted(&mut self, text: &str) {
        let mut text = text;
        if let Some(index) = text.rfind(['\r', '\n']) {
            // A pasted line break makes a new line inside the input, not a new input.
            self.reset(false);
            text = &text[index + 1..];
        }
        let clean: String = text.chars().filter(|c| !c.is_control()).collect();
        self.append(&clean);
    }

    fn append(&mut self, text: &str) {
        self.line.push_str(text);
        self.trim();
    }

    fn trim(&mut self) {
        let count = self.line.chars().count();
        if count <= MAX_LINE {
            return;
        }
        let cut = self.line.char_indices().nth(count - MAX_LINE).map_or(0, |(i, _)| i);
        self.line.drain(..cut);
        self.at_start = false;
    }

    fn reset(&mut self, at_start: bool) {
        self.line.clear();
        self.at_start = at_start;
    }
}

#[cfg(test)]
#[path = "name_commands_tests.rs"]
mod tests;
