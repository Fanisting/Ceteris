//! Frequent prompts (Ceteris feature `frequent-prompts`): messages the user
//! sent to Claude Code or Codex three or more times, read from the agents'
//! own history files and offered to the next prompt model as examples.
//!
//! History locations follow the agents' own overrides (`CLAUDE_CONFIG_DIR`,
//! `CODEX_HOME`), so sandbox runs and tests read temp copies. Only the tail of
//! each file is read, and the result is cached by file size and mtime.
//!
//! Do not write to these files; they belong to the agents.

use std::collections::HashMap;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

use regex::Regex;

use super::FrequentPrompt;

/// Sent with every guess, so a few lines are worth their tokens and many are not.
pub(crate) const LIMIT: usize = 10;
/// Below this a message is a one off, not a habit.
const MIN_COUNT: usize = 3;
/// Longer messages are task descriptions that will not repeat word for word.
const MAX_CHARS: usize = 100;
const TAIL_BYTES: u64 = 256 * 1024;

/// `~/.claude/history.jsonl` and `~/.codex/history.jsonl`, honouring the
/// agents' config dir overrides.
pub(crate) fn history_files() -> Vec<PathBuf> {
    let home = home::home_dir().unwrap_or_default();
    let dir = |var: &str, fallback: &str| {
        std::env::var_os(var)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(fallback))
    };
    vec![
        dir("CLAUDE_CONFIG_DIR", ".claude").join("history.jsonl"),
        dir("CODEX_HOME", ".codex").join("history.jsonl"),
    ]
}

/// The message in one history line: Claude Code writes `{"display": ...}`,
/// Codex writes `{"text": ...}`. The first line of a tail read is usually cut
/// in half, so a parse failure is expected and yields `None`.
pub(crate) fn prompt_from_history_line(line: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    let text = value.get("display").or_else(|| value.get("text"))?;
    text.as_str().map(str::to_owned)
}

/// Commands that leave, switch or configure the session: frequent, but never
/// the next message after the agent stops.
fn is_session_command(text: &str) -> bool {
    static SESSION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)^/(exit|quit|resume|model|login|logout|config|status|help|theme|settings)\b",
        )
        .expect("session command pattern compiles")
    });
    SESSION.is_match(text)
}

/// The messages a developer repeats, most frequent first, ties broken by the
/// most recent use. Case and spacing are ignored when counting; the most
/// recent spelling is kept.
///
/// `prompts` is oldest first, as the history files store them.
pub(crate) fn top_frequent_prompts(prompts: &[String], limit: usize) -> Vec<FrequentPrompt> {
    struct Seen {
        text: String,
        count: usize,
        last: usize,
    }
    let mut seen: HashMap<String, Seen> = HashMap::new();
    for (index, raw) in prompts.iter().enumerate() {
        let trimmed = raw.trim();
        let lower = trimmed.to_lowercase();
        if trimmed.is_empty()
            || trimmed.contains('\n')
            || lower.contains("[pasted text")
            || lower.contains("[image #")
        {
            continue;
        }
        let text = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.chars().count() > MAX_CHARS || is_session_command(&text) {
            continue;
        }
        let entry = seen.entry(text.to_lowercase()).or_insert(Seen {
            text: String::new(),
            count: 0,
            last: 0,
        });
        entry.text = text;
        entry.count += 1;
        entry.last = index;
    }
    let mut ranked: Vec<Seen> = seen.into_values().filter(|e| e.count >= MIN_COUNT).collect();
    ranked.sort_by(|a, b| b.count.cmp(&a.count).then(b.last.cmp(&a.last)));
    ranked
        .into_iter()
        .take(limit)
        .map(|e| FrequentPrompt { text: e.text, count: e.count })
        .collect()
}

fn read_tail(path: &Path, size: u64) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let length = size.min(TAIL_BYTES);
    file.seek(SeekFrom::Start(size - length))?;
    let mut buffer = Vec::with_capacity(length as usize);
    file.take(length).read_to_end(&mut buffer)?;
    Ok(String::from_utf8_lossy(&buffer).into_owned())
}

type Signature = Vec<Option<(u64, SystemTime)>>;

/// Reads the history tails of `files` and returns the habits. Unreadable
/// files are logged and skipped: a guess goes on without them.
pub(crate) fn read(files: &[PathBuf]) -> Vec<FrequentPrompt> {
    static CACHE: LazyLock<Mutex<Option<(Vec<PathBuf>, Signature, Vec<FrequentPrompt>)>>> =
        LazyLock::new(|| Mutex::new(None));
    let signature: Signature = files
        .iter()
        .map(|file| {
            let meta = std::fs::metadata(file).ok().filter(std::fs::Metadata::is_file)?;
            Some((meta.len(), meta.modified().ok()?))
        })
        .collect();
    let mut cache = CACHE.lock().unwrap_or_else(|error| error.into_inner());
    if let Some((cached_files, cached_signature, prompts)) = cache.as_ref()
        && cached_files == files
        && *cached_signature == signature
    {
        return prompts.clone();
    }
    let mut prompts = Vec::new();
    for (file, stat) in files.iter().zip(&signature) {
        let Some((size, _)) = stat else { continue };
        match read_tail(file, *size) {
            Ok(text) => prompts.extend(text.lines().filter_map(prompt_from_history_line)),
            Err(error) => log::warn!(
                "next_prompt: cannot read history {}: {error}; guesses go on without it",
                file.display()
            ),
        }
    }
    let top = top_frequent_prompts(&prompts, LIMIT);
    log::debug!("next_prompt: {} habits from {} messages", top.len(), prompts.len());
    *cache = Some((files.to_vec(), signature, top.clone()));
    top
}
