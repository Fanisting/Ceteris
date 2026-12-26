//! Per folder model and effort for new Claude Code and Codex tabs
//! (`model-effort`, `folder-agent-defaults-row`, ADR-038).
//!
//! A folder pick only changes the flags new tabs of that folder start with
//! (`--model/--effort`, `-m` and `-c model_reasoning_effort=`); the agents'
//! own settings are never touched. Picking the agent's own value again (or
//! clearing both) removes the entry, so the folder follows the agent again.
//!
//! The store is `ceteris_folder_models.json` in the data folder, written
//! atomically. Electron kept the same entries in `settings.agents
//! .folderDefaults[]` with `pathId` for the folder and agent ids
//! `claude-code` / `codex`; an importer maps those to [`FolderModel`].
//!
//! Do not put UI here; the folder row lives in `gpui_shell/ceteris/model_effort.rs`.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::agent_model::{ModelAgent, is_safe_value, launch_args};
use super::agent_model_options::ModelEffort;

pub(crate) const STORE_FILE: &str = "ceteris_folder_models.json";
const STORE_VERSION: u32 = 1;
/// Same cap as Electron's sanitizer: one bad hand edit cannot grow without end.
const MAX_ENTRIES: usize = 500;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct FolderModel {
    pub folder: String,
    /// `claude-code` or `codex`, as in Electron's settings.
    pub agent: String,
    pub model: String,
    pub effort: String,
}

#[derive(Serialize, Deserialize)]
struct Store {
    version: u32,
    items: Vec<FolderModel>,
}

pub(crate) fn agent_id(agent: ModelAgent) -> &'static str {
    match agent {
        ModelAgent::Claude => "claude-code",
        ModelAgent::Codex => "codex",
    }
}

pub(crate) fn store_path() -> PathBuf {
    crate::platform::dirs::data_dir().join(STORE_FILE)
}

/// Folder keys compare without case and trailing separators (Windows paths).
fn same_folder(a: &str, b: &str) -> bool {
    let trim = |s: &str| s.trim_end_matches(['\\', '/']).replace('/', "\\").to_lowercase();
    trim(a) == trim(b)
}

/// Reads the saved entries; a missing file means none.
///
/// # Errors
/// The file exists but cannot be read or parsed, or has another version.
/// Nothing is overwritten then, so a hand edited file is never lost.
pub(crate) fn load_from(path: &Path) -> io::Result<Vec<FolderModel>> {
    let data = match std::fs::read(path) {
        Ok(data) => data,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let store: Store = serde_json::from_slice(&data).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "{} is not a folder model list ({error}); fix or delete the file",
                path.display()
            ),
        )
    })?;
    if store.version != STORE_VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "{} has version {}, this build reads {STORE_VERSION}; update Ceteris",
                path.display(),
                store.version
            ),
        ));
    }
    Ok(store.items)
}

/// The folder's pick for `agent`; empty values follow the agent.
pub(crate) fn pick_for(items: &[FolderModel], folder: &str, agent: ModelAgent) -> ModelEffort {
    items
        .iter()
        .find(|item| item.agent == agent_id(agent) && same_folder(&item.folder, folder))
        .map(|item| ModelEffort { model: item.model.clone(), effort: item.effort.clone() })
        .unwrap_or_default()
}

/// Saves the folder's pick for `agent` and returns the new list. Empty
/// model and effort remove the entry.
///
/// # Errors
/// A value is not plain (letters, digits, `. _ - [ ]`), the list is full,
/// or the file cannot be read or written.
pub(crate) fn set_in(
    path: &Path,
    folder: &str,
    agent: ModelAgent,
    pick: &ModelEffort,
) -> io::Result<Vec<FolderModel>> {
    for value in [&pick.model, &pick.effort] {
        if !value.is_empty() && !is_safe_value(value) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("folder model: {value:?} is not a plain model or effort name"),
            ));
        }
    }
    let mut items = load_from(path)?;
    items.retain(|item| !(item.agent == agent_id(agent) && same_folder(&item.folder, folder)));
    if !pick.model.is_empty() || !pick.effort.is_empty() {
        if items.len() >= MAX_ENTRIES {
            return Err(io::Error::other(format!(
                "folder model: {} already holds {MAX_ENTRIES} entries; remove some by picking \
                 the agent's own values",
                path.display()
            )));
        }
        items.push(FolderModel {
            folder: folder.to_owned(),
            agent: agent_id(agent).to_owned(),
            model: pick.model.clone(),
            effort: pick.effort.clone(),
        });
    }
    let bytes = serde_json::to_vec_pretty(&Store { version: STORE_VERSION, items: items.clone() })
        .map_err(io::Error::other)?;
    crate::atomic_file::write(path, &bytes)?;
    Ok(items)
}

/// The shell line that starts a new agent tab, with the folder's flags
/// added. Only a bare start (`claude` or `codex`, nothing else) gets flags:
/// resumes and custom command lines are left as they are.
pub(crate) fn launch_line(line: &str, items: &[FolderModel], folder: &str) -> Option<String> {
    let agent = ModelAgent::parse(line.trim())?;
    let pick = pick_for(items, folder, agent);
    let args = launch_args(agent, &pick.model, &pick.effort);
    (!args.is_empty()).then(|| format!("{} {}", agent.command(), args.join(" ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("ceteris-folder-models-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(STORE_FILE)
    }

    #[test]
    fn set_replaces_and_empty_pick_removes() {
        let path = temp_store("set");
        assert!(load_from(&path).unwrap().is_empty());
        let opus = ModelEffort { model: "opus".into(), effort: "high".into() };
        set_in(&path, "C:\\work\\a", ModelAgent::Claude, &opus).unwrap();
        set_in(
            &path,
            "C:\\work\\a",
            ModelAgent::Codex,
            &ModelEffort { model: "gpt-x".into(), effort: String::new() },
        )
        .unwrap();
        let items = load_from(&path).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(pick_for(&items, "c:/work/A/", ModelAgent::Claude), opus);
        let items =
            set_in(&path, "C:\\WORK\\a", ModelAgent::Claude, &ModelEffort::default()).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(pick_for(&items, "C:\\work\\a", ModelAgent::Claude), ModelEffort::default());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn unsafe_values_and_bad_files_fail() {
        let path = temp_store("bad");
        let bad = ModelEffort { model: "opus; rm".into(), effort: String::new() };
        assert!(set_in(&path, "C:\\a", ModelAgent::Claude, &bad).is_err());
        std::fs::write(&path, "{").unwrap();
        assert!(load_from(&path).is_err());
        let good = ModelEffort { model: "opus".into(), effort: String::new() };
        assert!(set_in(&path, "C:\\a", ModelAgent::Claude, &good).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{", "a bad file is never overwritten");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn launch_line_adds_flags_to_bare_starts_only() {
        let items = vec![FolderModel {
            folder: "C:\\a".into(),
            agent: "codex".into(),
            model: "gpt-x".into(),
            effort: "low".into(),
        }];
        assert_eq!(
            launch_line("codex", &items, "C:\\a").as_deref(),
            Some("codex -m gpt-x -c model_reasoning_effort=low")
        );
        assert_eq!(launch_line("codex resume 1234", &items, "C:\\a"), None);
        assert_eq!(launch_line("claude", &items, "C:\\a"), None);
        assert_eq!(launch_line("codex", &items, "C:\\b"), None);
    }
}
