//! Preset prompts (Ceteris ADR-060): prompts the user saves once and types into an agent tab
//! with one click from the prompts card. This module holds the list rules and the store
//! file; the `add_prompt` agent tool (`runtime_api/tab_control.rs`) and the prompts card
//! both go through it.
//!
//! Key design (ported from the Electron build's `src/shared/preset-prompts.ts`):
//! - Adding dedupes on the normalized text: an agent asked twice to "save this prompt" must
//!   not leave two copies, and the reply says it was already there.
//! - A prompt without a name gets one from the first words of its text.
//! - An agent can only add. Editing, reordering and deleting stay in the card, so an agent
//!   can never remove what the user saved.
//! - The store is `prompts.json` in the data folder, written atomically. A missing file
//!   means a new install and starts from the four samples; a deleted sample never returns
//!   because the saved list then exists.
//!
//! Do not type into terminals here and do not read settings; this is data only.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub(crate) const STORE_FILE: &str = "prompts.json";
const STORE_VERSION: u32 = 1;
pub(crate) const MAX_PROMPTS: usize = 100;
pub(crate) const NAME_MAX: usize = 60;
pub(crate) const TEXT_MAX: usize = 8000;
const DERIVED_NAME_MAX: usize = 32;

/// Serializes read-modify-write of the store within the process.
static STORE_LOCK: Mutex<()> = Mutex::new(());
static NEXT_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PresetPrompt {
    pub id: String,
    pub name: String,
    pub text: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct Store {
    version: u32,
    items: Vec<PresetPrompt>,
}

/// The outcome of [`add`]: the prompt as saved, whether it is new, and the list length.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Added {
    pub added: bool,
    pub prompt: PresetPrompt,
    pub count: usize,
}

fn sample(id: &str, name: &str, text: &str) -> PresetPrompt {
    PresetPrompt { id: id.into(), name: name.into(), text: text.into() }
}

/// What a fresh install shows, so the card is not empty and shows how prompts look.
pub(crate) fn default_prompts() -> Vec<PresetPrompt> {
    vec![
        sample(
            "sample-review",
            "Review changes",
            "Review the uncommitted changes for bugs and risky edits. List the problems by severity and do not change any file yet.",
        ),
        sample(
            "sample-explain",
            "Explain",
            "Explain what this code does in plain words. Keep it short.",
        ),
        sample(
            "sample-tests",
            "Write tests",
            "Write tests for the change you just made, run them, and fix any failure.",
        ),
        sample(
            "sample-commit",
            "Commit",
            "Run the checks, then commit the changes with a clear message.",
        ),
    ]
}

/// Line breaks as plain `\n`, outer blank space dropped.
pub(crate) fn normalize_text(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n").trim().to_owned()
}

/// One line, outer space dropped, inner runs of space made single.
pub(crate) fn normalize_name(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A name for a prompt given only its text: the first words of its first non-empty line.
pub(crate) fn derive_name(text: &str) -> String {
    let normalized = normalize_text(text);
    let line =
        normalize_name(normalized.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or(""));
    if line.chars().count() <= DERIVED_NAME_MAX {
        return line;
    }
    let cut: String = line.chars().take(DERIVED_NAME_MAX).collect();
    // Cut at a word end when one is near; CJK text has no spaces, so cut there as is.
    let space = cut.rfind(' ').filter(|at| cut[..*at].chars().count() >= DERIVED_NAME_MAX / 2);
    let kept = space.map_or(cut.as_str(), |at| &cut[..at]);
    format!("{}…", kept.trim_end())
}

fn forbidden_in_text(c: char) -> bool {
    c.is_control() && !matches!(c, '\t' | '\n' | '\r')
}

/// Why a normalized name and text cannot be saved, or `None` when they can.
pub(crate) fn problem(name: &str, text: &str) -> Option<String> {
    let length = text.chars().count();
    if text.is_empty() {
        return Some("The prompt text is empty.".into());
    }
    if length > TEXT_MAX {
        return Some(format!("The prompt text has {length} characters; the limit is {TEXT_MAX}."));
    }
    if text.chars().any(forbidden_in_text) {
        return Some("The prompt text holds control characters such as ESC.".into());
    }
    let name_length = name.chars().count();
    if name_length > NAME_MAX {
        return Some(format!("The name has {name_length} characters; the limit is {NAME_MAX}."));
    }
    if name.chars().any(char::is_control) {
        return Some("The name holds control characters.".into());
    }
    None
}

fn new_id() -> String {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    let mixed = nanos
        ^ u64::from(std::process::id()).rotate_left(32)
        ^ NEXT_ID.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    format!("p-{mixed:016x}")
}

/// Adds a prompt at the end of `list`, or finds the same text already saved.
///
/// # Errors
/// The reason the text or name cannot be saved, or that the list is full.
pub(crate) fn add_to(
    list: &mut Vec<PresetPrompt>,
    text: &str,
    name: Option<&str>,
    id: String,
) -> Result<Added, String> {
    let text = normalize_text(text);
    let name = match name.map(normalize_name).filter(|name| !name.is_empty()) {
        Some(name) => name,
        None => derive_name(&text),
    };
    if let Some(reason) = problem(&name, &text) {
        return Err(reason);
    }
    if let Some(same) = list.iter().find(|prompt| prompt.text == text) {
        return Ok(Added { added: false, prompt: same.clone(), count: list.len() });
    }
    if list.len() >= MAX_PROMPTS {
        return Err(format!(
            "The list already holds {MAX_PROMPTS} prompts. Delete one in the prompts card first."
        ));
    }
    let prompt = PresetPrompt { id, name, text };
    list.push(prompt.clone());
    Ok(Added { added: true, prompt, count: list.len() })
}

pub(crate) fn store_path() -> PathBuf {
    crate::platform::dirs::data_dir().join(STORE_FILE)
}

/// Reads the saved list; a missing file is a new install and gives the samples.
///
/// # Errors
/// The file exists but cannot be read or parsed, or has another version. Nothing is
/// overwritten then, so a hand-edited file is never lost to an agent's add.
pub(crate) fn load_from(path: &Path) -> io::Result<Vec<PresetPrompt>> {
    let data = match std::fs::read(path) {
        Ok(data) => data,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(default_prompts()),
        Err(error) => return Err(error),
    };
    let store: Store = serde_json::from_slice(&data).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} is not a prompts list ({error}); fix or delete the file", path.display()),
        )
    })?;
    if store.version != STORE_VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "{} has version {}, this build reads version {STORE_VERSION}; update Ceteris",
                path.display(),
                store.version
            ),
        ));
    }
    Ok(store.items)
}

/// Adds a prompt to the store file at `path` and saves it when it changed.
///
/// # Errors
/// `Err(reason)` for a prompt the list refuses, or a store that cannot be read or written.
pub(crate) fn add_in(path: &Path, text: &str, name: Option<&str>) -> Result<Added, String> {
    let _guard = STORE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut items = load_from(path).map_err(|error| format!("Cannot read the prompts: {error}"))?;
    let added = add_to(&mut items, text, name, new_id())?;
    if added.added {
        let store = Store { version: STORE_VERSION, items };
        let bytes = serde_json::to_vec_pretty(&store).expect("prompt list serializes");
        crate::atomic_file::write(path, &bytes).map_err(|error| {
            format!("Cannot save the prompts to {} ({error}); check the disk", path.display())
        })?;
        log::info!("preset prompt added id={} count={}", added.prompt.id, added.count);
    }
    Ok(added)
}

/// Removes the prompt `id` from the store at `path` (the card's delete).
/// Returns whether it was there. Saving the list, even when it becomes
/// empty, keeps deleted samples from coming back.
///
/// # Errors
/// The store cannot be read or written; the message names the file.
pub(crate) fn remove_in(path: &Path, id: &str) -> Result<bool, String> {
    let _guard = STORE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut items = load_from(path).map_err(|error| format!("Cannot read the prompts: {error}"))?;
    let before = items.len();
    items.retain(|item| item.id != id);
    if items.len() == before {
        return Ok(false);
    }
    let store = Store { version: STORE_VERSION, items };
    let bytes = serde_json::to_vec_pretty(&store).expect("prompt list serializes");
    crate::atomic_file::write(path, &bytes).map_err(|error| {
        format!("Cannot save the prompts to {} ({error}); check the disk", path.display())
    })?;
    log::info!("preset prompt removed id={id}");
    Ok(true)
}

fn save(path: &Path, items: Vec<PresetPrompt>) -> Result<(), String> {
    let store = Store { version: STORE_VERSION, items };
    let bytes = serde_json::to_vec_pretty(&store).expect("prompt list serializes");
    crate::atomic_file::write(path, &bytes).map_err(|error| {
        format!("Cannot save the prompts to {} ({error}); check the disk", path.display())
    })
}

/// Replaces the name and text of prompt `id` (the card's pencil). An empty
/// name is derived from the text again.
///
/// # Errors
/// The prompt is gone, the new text or name is refused, or the store cannot
/// be read or written.
pub(crate) fn update_in(
    path: &Path,
    id: &str,
    name: &str,
    text: &str,
) -> Result<PresetPrompt, String> {
    let _guard = STORE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut items = load_from(path).map_err(|error| format!("Cannot read the prompts: {error}"))?;
    let text = normalize_text(text);
    let name = Some(normalize_name(name))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| derive_name(&text));
    if let Some(reason) = problem(&name, &text) {
        return Err(reason);
    }
    if items.iter().any(|item| item.id != id && item.text == text) {
        return Err("Another saved prompt already has this text.".into());
    }
    let item = items
        .iter_mut()
        .find(|item| item.id == id)
        .ok_or_else(|| "This prompt was deleted meanwhile; add it again.".to_owned())?;
    item.name = name;
    item.text = text;
    let updated = item.clone();
    save(path, items)?;
    log::info!("preset prompt updated id={id}");
    Ok(updated)
}

/// Moves prompt `id` to position `to` (clamped), for drag to reorder.
///
/// # Errors
/// The prompt is gone or the store cannot be read or written.
pub(crate) fn move_in(path: &Path, id: &str, to: usize) -> Result<(), String> {
    let _guard = STORE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut items = load_from(path).map_err(|error| format!("Cannot read the prompts: {error}"))?;
    let from = items
        .iter()
        .position(|item| item.id == id)
        .ok_or_else(|| "This prompt was deleted meanwhile.".to_owned())?;
    let item = items.remove(from);
    items.insert(to.min(items.len()), item);
    save(path, items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_and_move_keep_ids_and_refuse_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prompts.json");
        let items = load_from(&path).unwrap();
        let (a, b) = (items[0].id.clone(), items[1].id.clone());
        let updated = update_in(
            &path,
            &a,
            "",
            "  Explain this
slowly ",
        )
        .unwrap();
        assert_eq!(
            (updated.name.as_str(), updated.text.as_str()),
            (
                "Explain this",
                "Explain this
slowly"
            )
        );
        assert!(
            update_in(
                &path,
                &b,
                "x",
                "Explain this
slowly"
            )
            .unwrap_err()
            .contains("already")
        );
        assert!(update_in(&path, "gone", "x", "y").is_err());
        move_in(&path, &a, 99).unwrap();
        let items = load_from(&path).unwrap();
        assert_eq!(items.last().unwrap().id, a);
        assert_eq!(items[0].id, b);
        move_in(&path, &a, 0).unwrap();
        assert_eq!(load_from(&path).unwrap()[0].id, a);
    }

    #[test]
    fn remove_keeps_samples_from_returning() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prompts.json");
        let first = load_from(&path).unwrap()[0].id.clone();
        assert!(remove_in(&path, &first).unwrap());
        assert!(!remove_in(&path, &first).unwrap());
        assert!(load_from(&path).unwrap().iter().all(|p| p.id != first));
    }

    #[test]
    fn add_derives_names_dedupes_and_refuses_bad_input() {
        let mut list = Vec::new();
        let first =
            add_to(&mut list, "  Run the tests\r\nthen commit  ", None, "a".into()).unwrap();
        assert!(first.added);
        assert_eq!(first.prompt.text, "Run the tests\nthen commit");
        assert_eq!(first.prompt.name, "Run the tests");
        let again =
            add_to(&mut list, "Run the tests\nthen commit", Some("Other"), "b".into()).unwrap();
        assert!(!again.added);
        assert_eq!(again.prompt.id, "a");
        assert_eq!(again.count, 1);
        assert!(add_to(&mut list, "  ", None, "c".into()).unwrap_err().contains("empty"));
        assert!(add_to(&mut list, "a\u{1b}[2J", None, "c".into()).unwrap_err().contains("control"));
        assert!(
            add_to(&mut list, "x", Some(&"n".repeat(61)), "c".into()).unwrap_err().contains("60")
        );
    }

    #[test]
    fn derived_names_cut_at_a_word_end_or_mid_cjk() {
        assert_eq!(
            derive_name("Review every changed file for risky edits and report"),
            "Review every changed file for…"
        );
        let cjk = "请检查所有未提交的改动并按严重程度列出问题不要修改任何文件也不要提交代码谢谢";
        let name = derive_name(cjk);
        assert_eq!(name.chars().count(), DERIVED_NAME_MAX + 1);
    }

    #[test]
    fn full_list_refuses_and_store_round_trips_from_samples() {
        let mut list: Vec<PresetPrompt> =
            (0..MAX_PROMPTS).map(|i| sample(&format!("p{i}"), "n", &format!("t{i}"))).collect();
        assert!(add_to(&mut list, "new", None, "x".into()).unwrap_err().contains("100"));

        let dir = std::env::temp_dir().join(format!("ceteris-prompts-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(STORE_FILE);
        let added = add_in(&path, "Summarize the diff", Some("Summary")).unwrap();
        assert!(added.added);
        assert_eq!(added.count, default_prompts().len() + 1);
        let saved = load_from(&path).unwrap();
        assert_eq!(saved.last().unwrap().name, "Summary");
        assert!(!add_in(&path, "Summarize the diff", None).unwrap().added);

        std::fs::write(&path, b"{\"version\":2,\"items\":[]}").unwrap();
        assert!(add_in(&path, "x", None).unwrap_err().contains("version 2"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
