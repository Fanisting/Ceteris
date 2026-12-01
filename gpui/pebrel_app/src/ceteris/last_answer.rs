//! Show last answer (ADR-064, Electron `M:last-answer.ts`): reads the newest
//! answer of a Claude Code or Codex conversation from the agent's own
//! transcript and turns it into the Markdown page that opens beside the tab.
//!
//! Key design:
//! - The transcript, not the screen: the screen has lost the Markdown
//!   (tables drawn with box characters, formulas as Unicode), the transcript
//!   keeps what the model wrote.
//! - Only the end of the file is read. The read starts with the last
//!   [`TAIL_START_BYTES`] and grows four times per step (up to
//!   [`TAIL_MAX_BYTES`]) until the window holds the start of the answer's
//!   turn. The first line of a window that does not start at byte 0 is cut,
//!   so it is dropped; a last line still being written is not JSON yet and is
//!   skipped the same way.
//! - Both formats become one event list (prompt, text, tool) and one rule
//!   picks the answer: the newest turn with any text; within it the text
//!   after the last tool call, or, while the agent still works, its newest
//!   text before a tool call. A turn with no text yet (a prompt just sent)
//!   gives the turn before it, and the page says so.
//! - Claude Code: `type: "user"` lines with typed text start a turn (tool
//!   results, `isMeta`, compact summaries, `<command-name>` echoes and
//!   interrupt notes do not); `type: "assistant"` lines carry `text` and
//!   `tool_use` blocks. Sidechain and `<synthetic>` lines are skipped.
//! - Codex: `task_started`, `user_message` or an `item_completed`
//!   UserMessage starts a turn (several in a row count once).
//!   `response_item` assistant messages carry `output_text`; a
//!   `final_answer` phase wins over commentary. The same text also arrives as
//!   event copies (agent_message, AgentMessage, task_complete); those count
//!   only in a turn without response_item text, so nothing shows twice.
//! - The page text is capped at [`ANSWER_MAX_BYTES`]; an unclosed code fence
//!   at the cut is closed so the rest of the page does not turn into code.
//!
//! Read only: never write under the agents' folders. The page goes to a temp
//! folder ([`write_page`]). File lookup lives in `last_answer_lookup.rs`, the
//! UI in `gpui_shell/terminal/view/ceteris_answer.rs`.

use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::agent_model::ModelAgent;
use crate::i18n::{Message, UiLanguage};

/// Page text cap, in UTF-8 bytes.
pub(crate) const ANSWER_MAX_BYTES: usize = 128 * 1024;
/// First tail window.
pub(crate) const TAIL_START_BYTES: u64 = 512 * 1024;
/// Largest tail window; past this the answer is taken from what was read.
pub(crate) const TAIL_MAX_BYTES: u64 = 64 * 1024 * 1024;
/// The file name the viewer shows in its pill.
pub(crate) const PAGE_FILE_NAME: &str = "last-answer.md";

/// One step of a conversation, in file order.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Event {
    Prompt,
    Tool,
    Text(TextEvent),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TextEvent {
    pub text: String,
    /// Unix ms, when the line says.
    pub at: Option<i64>,
    /// Codex phase `final_answer`.
    pub final_answer: bool,
    /// A Codex event copy of a message; used only when a turn has no item text.
    pub copy: bool,
}

impl TextEvent {
    fn new(text: &str, at: Option<i64>) -> Self {
        Self { text: text.to_owned(), at, final_answer: false, copy: false }
    }
}

/// The answer picked from a conversation.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LastAnswer {
    /// The answer's text blocks joined with blank lines; not capped.
    pub text: String,
    /// Unix ms of the newest piece, when the file says.
    pub at: Option<i64>,
    /// The newest turn has no text yet; this answers the prompt before it.
    pub earlier_turn: bool,
    /// The newest turn ended in a tool call: the agent still works and this
    /// is its newest text so far.
    pub in_progress: bool,
    /// The answer's turn starts inside the read window.
    pub complete: bool,
}

fn time_of(entry: &Value) -> Option<i64> {
    let stamp = entry.get("timestamp")?.as_str()?;
    chrono::DateTime::parse_from_rfc3339(stamp).ok().map(|time| time.timestamp_millis())
}

fn non_blank(text: &str) -> bool {
    !text.trim().is_empty()
}

/// A prompt the user typed: not a tool result, a command echo, a note or an
/// interrupt.
fn is_typed_prompt(content: &Value) -> bool {
    let typed = |text: &str| {
        non_blank(text) && !text.starts_with('<') && !text.starts_with("[Request interrupted")
    };
    if let Some(text) = content.as_str() {
        return typed(text);
    }
    let Some(parts) = content.as_array() else { return false };
    let mut found = false;
    for part in parts {
        match part.get("type").and_then(Value::as_str) {
            Some("tool_result") => return false,
            Some("text") => found |= part.get("text").and_then(Value::as_str).is_some_and(typed),
            Some("image") => found = true,
            _ => {},
        }
    }
    found
}

/// Claude Code transcript lines to events.
pub(crate) fn claude_events(entries: &[Value]) -> Vec<Event> {
    let mut out = Vec::new();
    for entry in entries {
        if entry.get("isSidechain").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let Some(message) = entry.get("message").filter(|message| message.is_object()) else {
            continue;
        };
        let flag = |key: &str| entry.get(key).and_then(Value::as_bool) == Some(true);
        match entry.get("type").and_then(Value::as_str) {
            Some("user") => {
                if !flag("isMeta")
                    && !flag("isCompactSummary")
                    && message.get("content").is_some_and(is_typed_prompt)
                {
                    out.push(Event::Prompt);
                }
            },
            Some("assistant")
                if message.get("model").and_then(Value::as_str) != Some("<synthetic>") =>
            {
                let at = time_of(entry);
                match message.get("content") {
                    Some(Value::String(text)) if non_blank(text) => {
                        out.push(Event::Text(TextEvent::new(text, at)));
                    },
                    Some(Value::Array(parts)) => {
                        for part in parts {
                            match part.get("type").and_then(Value::as_str) {
                                Some("text") => {
                                    if let Some(text) = part
                                        .get("text")
                                        .and_then(Value::as_str)
                                        .filter(|t| non_blank(t))
                                    {
                                        out.push(Event::Text(TextEvent::new(text, at)));
                                    }
                                },
                                Some("tool_use" | "server_tool_use") => out.push(Event::Tool),
                                _ => {},
                            }
                        }
                    },
                    _ => {},
                }
            },
            _ => {},
        }
    }
    out
}

/// Text of Codex content parts (`output_text`, or plain text in AgentMessage items).
fn codex_text(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter(|part| {
                matches!(
                    part.get("type").and_then(Value::as_str),
                    None | Some("output_text" | "Text")
                )
            })
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect(),
        _ => String::new(),
    }
}

fn copy_event(text: &str, at: Option<i64>, final_answer: bool) -> Event {
    Event::Text(TextEvent { text: text.to_owned(), at, final_answer, copy: true })
}

/// Codex rollout lines to events.
pub(crate) fn codex_events(entries: &[Value]) -> Vec<Event> {
    let mut out = Vec::new();
    for entry in entries {
        let Some(payload) = entry.get("payload").filter(|payload| payload.is_object()) else {
            continue;
        };
        let at = time_of(entry);
        let kind = payload.get("type").and_then(Value::as_str).unwrap_or_default();
        match entry.get("type").and_then(Value::as_str) {
            Some("event_msg") => match kind {
                "task_started" | "user_message" => out.push(Event::Prompt),
                "item_completed" => {
                    let item = payload.get("item");
                    match item.and_then(|item| item.get("type")).and_then(Value::as_str) {
                        Some("UserMessage") => out.push(Event::Prompt),
                        Some("AgentMessage") => {
                            let item = item.expect("matched an item type");
                            let text = codex_text(item.get("content"));
                            if non_blank(&text) {
                                let final_answer = item.get("phase").and_then(Value::as_str)
                                    == Some("final_answer");
                                out.push(copy_event(&text, at, final_answer));
                            }
                        },
                        _ => {},
                    }
                },
                "agent_message" => {
                    if let Some(text) =
                        payload.get("message").and_then(Value::as_str).filter(|t| non_blank(t))
                    {
                        out.push(copy_event(text, at, false));
                    }
                },
                "task_complete" => {
                    if let Some(text) = payload
                        .get("last_agent_message")
                        .and_then(Value::as_str)
                        .filter(|t| non_blank(t))
                    {
                        out.push(copy_event(text, at, true));
                    }
                },
                _ => {},
            },
            Some("response_item") => {
                if kind == "message"
                    && payload.get("role").and_then(Value::as_str) == Some("assistant")
                {
                    let text = codex_text(payload.get("content"));
                    if non_blank(&text) {
                        out.push(Event::Text(TextEvent {
                            text,
                            at,
                            final_answer: payload.get("phase").and_then(Value::as_str)
                                == Some("final_answer"),
                            copy: false,
                        }));
                    }
                } else if kind.ends_with("_call") || kind.ends_with("_call_output") {
                    out.push(Event::Tool);
                }
            },
            _ => {},
        }
    }
    out
}

struct Turn {
    /// Started by a prompt seen in the window (false only for the leading partial turn).
    opened: bool,
    steps: Vec<Event>,
}

/// The answer of one turn: its texts and whether the turn ends in a tool
/// call; `None` when the turn has no text.
fn answer_of_turn(turn: &Turn) -> Option<(Vec<&TextEvent>, bool)> {
    let has_items = turn.steps.iter().any(|step| matches!(step, Event::Text(text) if !text.copy));
    // Codex copies count only in a turn without item text, so nothing shows twice.
    let steps: Vec<&Event> = turn
        .steps
        .iter()
        .filter(|step| !matches!(step, Event::Text(text) if text.copy && has_items))
        .collect();
    let texts: Vec<&TextEvent> = steps
        .iter()
        .filter_map(|step| if let Event::Text(text) = step { Some(text) } else { None })
        .collect();
    if texts.is_empty() {
        return None;
    }
    let finals: Vec<&TextEvent> = texts.iter().copied().filter(|text| text.final_answer).collect();
    if !finals.is_empty() {
        // The task_complete copy repeats the final answer; keep the first of equal texts.
        let mut unique: Vec<&TextEvent> = Vec::new();
        for text in finals {
            if !unique.iter().any(|seen| seen.text == text.text) {
                unique.push(text);
            }
        }
        return Some((unique, false));
    }
    let mut segments: Vec<Vec<&TextEvent>> = vec![Vec::new()];
    for step in steps {
        match step {
            Event::Text(text) => segments.last_mut().expect("one segment at least").push(text),
            _ => segments.push(Vec::new()),
        }
    }
    let last = segments.pop().expect("one segment at least");
    if !last.is_empty() {
        return Some((last, false));
    }
    let newest = segments.into_iter().rev().find(|segment| !segment.is_empty())?;
    Some((newest, true))
}

/// Picks the last answer from an event list (rule in the file header).
/// `from_start` says the events begin at byte 0, so the first turn is whole
/// even without a prompt.
pub(crate) fn pick(events: &[Event], from_start: bool) -> Option<LastAnswer> {
    let mut turns = vec![Turn { opened: from_start, steps: Vec::new() }];
    for event in events {
        let current = turns.last_mut().expect("one turn at least");
        match event {
            // task_started, user_message and UserMessage of one Codex prompt open one turn.
            Event::Prompt if current.steps.is_empty() && current.opened => {},
            Event::Prompt => turns.push(Turn { opened: true, steps: Vec::new() }),
            other => current.steps.push(other.clone()),
        }
    }
    let newest = turns.len() - 1;
    turns.iter().enumerate().rev().find_map(|(index, turn)| {
        let (texts, ends_in_tool) = answer_of_turn(turn)?;
        Some(LastAnswer {
            text: texts.iter().map(|text| text.text.trim()).collect::<Vec<_>>().join("\n\n"),
            at: texts.iter().filter_map(|text| text.at).max(),
            earlier_turn: index != newest,
            in_progress: index == newest && ends_in_tool,
            complete: turn.opened,
        })
    })
}

/// Parses JSONL text; lines that are not JSON objects (cut by the window
/// start, or still being written) are skipped.
pub(crate) fn parse_lines(text: &str, drop_first: bool) -> Vec<Value> {
    text.split('\n')
        .skip(usize::from(drop_first))
        .filter(|line| non_blank(line))
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(Value::is_object)
        .collect()
}

fn read_tail(file: &Path, bytes: u64, size: u64) -> std::io::Result<String> {
    let start = size.saturating_sub(bytes);
    let mut handle = std::fs::File::open(file)?;
    handle.seek(SeekFrom::Start(start))?;
    let mut buffer = Vec::with_capacity((size - start) as usize);
    handle.take(size - start).read_to_end(&mut buffer)?;
    // A window start inside a character only spoils the first line, which is dropped.
    Ok(String::from_utf8_lossy(&buffer).into_owned())
}

/// The last answer in a transcript, or `None` when it has none yet.
/// Blocking; call from the background executor.
///
/// # Errors
/// The file cannot be read (missing, no permission). The caller tells the
/// user and logs the path.
pub(crate) fn read(file: &Path, agent: ModelAgent) -> std::io::Result<Option<LastAnswer>> {
    read_with(file, agent, TAIL_START_BYTES, TAIL_MAX_BYTES)
}

pub(crate) fn read_with(
    file: &Path,
    agent: ModelAgent,
    start_bytes: u64,
    max_bytes: u64,
) -> std::io::Result<Option<LastAnswer>> {
    let size = std::fs::metadata(file)?.len();
    let mut window = start_bytes;
    loop {
        let from_start = window >= size;
        let text = read_tail(file, window.min(size), size)?;
        let entries = parse_lines(&text, !from_start);
        let events = match agent {
            ModelAgent::Claude => claude_events(&entries),
            ModelAgent::Codex => codex_events(&entries),
        };
        let answer = pick(&events, from_start);
        if answer.as_ref().is_some_and(|answer| answer.complete)
            || from_start
            || window >= max_bytes
        {
            return Ok(answer);
        }
        window = (window * 4).min(max_bytes);
    }
}

/// Cuts `text` to at most `max_bytes` UTF-8 bytes on a character boundary;
/// closes a code fence the cut left open. Returns the text and whether it
/// was cut.
pub(crate) fn cap_text(text: &str, max_bytes: usize) -> (String, bool) {
    if text.len() <= max_bytes {
        return (text.to_owned(), false);
    }
    let mut end = max_bytes;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut cut = text[..end].to_owned();
    let fences = cut.lines().filter(|line| line.trim_start().starts_with("```")).count();
    if fences % 2 == 1 {
        cut.push_str("\n```");
    }
    (cut, true)
}

/// Where the page's text came from, shown in its header.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PageSource {
    /// The transcript file; `by_folder` when the tab had no conversation id
    /// and the newest file of its folder was taken.
    Transcript { file: PathBuf, by_folder: bool },
    /// The final answer the agent reported in its Stop hook.
    StopHook,
}

fn local_time(ms: i64) -> String {
    use chrono::TimeZone as _;
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map_or_else(String::new, |time| time.format("%Y-%m-%d %H:%M").to_string())
}

/// The Markdown page: a short quoted header with notes, a rule, then the answer.
pub(crate) fn page(
    agent: ModelAgent,
    answer: Option<&LastAnswer>,
    source: &PageSource,
    language: UiLanguage,
) -> String {
    let agent_name = match agent {
        ModelAgent::Claude => "Claude Code",
        ModelAgent::Codex => "Codex",
    };
    let mut title = format!("{agent_name} · {}", language.text(Message::CeterisLastAnswerTitle));
    if let Some(at) = answer.and_then(|answer| answer.at) {
        title.push_str(&format!(" · {}", local_time(at)));
    }
    let mut head = vec![title];
    if matches!(source, PageSource::Transcript { by_folder: true, .. }) {
        head.push(language.text(Message::CeterisLastAnswerByFolder).to_owned());
    }
    if answer.is_some_and(|answer| answer.earlier_turn) {
        head.push(language.text(Message::CeterisLastAnswerEarlierTurn).to_owned());
    }
    if answer.is_some_and(|answer| answer.in_progress) {
        head.push(language.text(Message::CeterisLastAnswerWorking).to_owned());
    }
    let source_text = match source {
        // The file name only: a full path wraps over lines; the log has it in full.
        PageSource::Transcript { file, .. } => format!(
            "`{}`",
            file.file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().replace('`', ""))
        ),
        PageSource::StopHook => language.text(Message::CeterisLastAnswerStopHook).to_owned(),
    };
    head.push(format!("{}: {source_text}", language.text(Message::CeterisLastAnswerSource)));
    let quoted = head.iter().map(|line| format!("> {line}")).collect::<Vec<_>>().join("\n>\n");
    let Some(answer) = answer else {
        return format!("{quoted}\n\n---\n\n{}\n", language.text(Message::CeterisLastAnswerNone));
    };
    let (text, cut) = cap_text(&answer.text, ANSWER_MAX_BYTES);
    let tail = if cut {
        let kib = (ANSWER_MAX_BYTES / 1024).to_string();
        format!(
            "\n\n---\n\n> {}\n",
            language.format(Message::CeterisLastAnswerCut, &[("kib", &kib)])
        )
    } else {
        "\n".to_owned()
    };
    format!("{quoted}\n\n---\n\n{text}{tail}")
}

/// The folder of one pane's page: `<temp>/ceteris-answers/<pid>-<pane>`.
/// The process id keeps two Ceteris channels from sharing a pane's page.
pub(crate) fn page_dir(temp: &Path, pane_id: u64) -> PathBuf {
    temp.join("ceteris-answers").join(format!("{}-{pane_id}", std::process::id()))
}

/// Writes `text` as [`PAGE_FILE_NAME`] in `dir` through a side file and a
/// rename, so the viewer's live refresh never reads half a page. Returns the
/// page path.
///
/// # Errors
/// The temp folder cannot be created or written (full disk, no permission).
pub(crate) fn write_page(dir: &Path, text: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(PAGE_FILE_NAME);
    let side = dir.join(format!("{PAGE_FILE_NAME}.tmp"));
    std::fs::write(&side, text)?;
    std::fs::rename(&side, &path)?;
    Ok(path)
}

/// Removes the page folder of `pane_id`; the viewer calls it when the pane
/// closes. No folder means no page was shown. Other failures are logged with
/// the path, since a leftover page in the temp folder harms nothing.
pub(crate) fn forget(temp: &Path, pane_id: u64) {
    let dir = page_dir(temp, pane_id);
    match std::fs::remove_dir_all(&dir) {
        Ok(()) => log::info!("ceteris last answer: removed {}", dir.display()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {},
        Err(error) => log::warn!(
            "ceteris last answer: could not remove {}: {error}. A file in it may be open; it is left in the temp folder",
            dir.display()
        ),
    }
}

#[cfg(test)]
#[path = "last_answer_tests.rs"]
mod tests;
