//! Finds the transcript of an agent tab for "Show last answer" (ADR-064,
//! Electron `M:last-answer-lookup.ts`): by the tab's conversation id when
//! Ceteris knows it, otherwise the newest transcript of the tab's folder.
//!
//! Key design:
//! - With an id (the session id the agent's hooks gave the pane), only that
//!   file counts. When it does not exist yet the agent has written nothing,
//!   and the answer is "no transcript", never another tab's file.
//! - Claude Code by id: `<claude>/projects/<slug of cwd>/<id>.jsonl` for the
//!   tab's folders, then any project folder (the user may have changed
//!   folder before starting claude). Codex by id:
//!   `<codex>/sessions/YYYY/MM/DD/rollout-*-<id>.jsonl`, newest days first.
//! - Without an id: the newest file of the folder. The hit says
//!   [`How::Folder`] so the page can warn that it is a guess.
//!
//! Read only: never create, move or delete under the agents' folders. WSL
//! tabs are not looked up here (their files live in the distro); the Stop
//! hook answer still covers them.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::agent_model::ModelAgent;
use super::agent_skills::Dirs;

/// Codex day folders searched by id (about a year) and by folder (a week of use).
const CODEX_ID_DAY_DIRS: usize = 400;
const CODEX_FOLDER_DAY_DIRS: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum How {
    /// The tab's own conversation id.
    Id,
    /// The newest conversation of the tab's folder: may belong to another tab.
    Folder,
}

/// Claude Code's project folder name: every character that is not an ASCII
/// letter or digit becomes `-`.
pub(crate) fn claude_slug(cwd: &Path) -> String {
    cwd.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

/// Entries of `dir`; an unreadable or missing folder is empty (nothing written yet).
fn list(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries.filter_map(|entry| entry.ok().map(|entry| entry.path())).collect()
}

fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok().filter(std::fs::Metadata::is_file)?.modified().ok()
}

fn newest(found: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    found
        .into_iter()
        .filter_map(|file| modified(&file).map(|time| (time, file)))
        .max_by_key(|(time, _)| *time)
        .map(|(_, file)| file)
}

fn claude_by_id(dirs: &Dirs, cwds: &[PathBuf], id: &str) -> Option<PathBuf> {
    let projects = dirs.claude.join("projects");
    let file_name = format!("{id}.jsonl");
    let slugs: Vec<String> = cwds.iter().map(|cwd| claude_slug(cwd)).collect();
    let own = slugs.iter().map(|slug| projects.join(slug).join(&file_name));
    let others = list(&projects)
        .into_iter()
        .filter(|dir| !slugs.contains(&name_of(dir)))
        .map(|dir| dir.join(&file_name));
    own.chain(others).find(|file| file.is_file())
}

fn claude_by_folder(dirs: &Dirs, cwds: &[PathBuf]) -> Option<PathBuf> {
    newest(cwds.iter().flat_map(|cwd| {
        list(&dirs.claude.join("projects").join(claude_slug(cwd)))
            .into_iter()
            .filter(|file| name_of(file).ends_with(".jsonl"))
    }))
}

/// Codex day folders, newest first, at most `limit`.
fn codex_days(dirs: &Dirs, limit: usize) -> Vec<PathBuf> {
    let numbered = |dir: &Path| -> Vec<PathBuf> {
        let mut entries: Vec<PathBuf> = list(dir)
            .into_iter()
            .filter(|entry| {
                let name = name_of(entry);
                !name.is_empty() && name.chars().all(|c| c.is_ascii_digit())
            })
            .collect();
        entries.sort();
        entries.reverse();
        entries
    };
    numbered(&dirs.codex.join("sessions"))
        .into_iter()
        .flat_map(|year| numbered(&year))
        .flat_map(|month| numbered(&month))
        .take(limit)
        .collect()
}

fn is_rollout(file: &Path) -> bool {
    let name = name_of(file);
    name.starts_with("rollout-") && name.ends_with(".jsonl")
}

fn codex_by_id(dirs: &Dirs, id: &str) -> Option<PathBuf> {
    let suffix = format!("-{}.jsonl", id.to_ascii_lowercase());
    codex_days(dirs, CODEX_ID_DAY_DIRS).into_iter().find_map(|day| {
        list(&day)
            .into_iter()
            .find(|file| is_rollout(file) && name_of(file).to_ascii_lowercase().ends_with(&suffix))
    })
}

/// The `cwd` of a rollout's first line (`session_meta`), if it has one.
fn codex_cwd(file: &Path) -> Option<PathBuf> {
    use std::io::BufRead as _;
    let mut line = String::new();
    std::io::BufReader::new(std::fs::File::open(file).ok()?).read_line(&mut line).ok()?;
    let entry: serde_json::Value = serde_json::from_str(&line).ok()?;
    entry.get("payload")?.get("cwd")?.as_str().map(PathBuf::from)
}

fn same_directory(a: &Path, b: &Path) -> bool {
    let clean = |path: &Path| {
        path.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
    };
    clean(a) == clean(b)
}

fn codex_by_folder(dirs: &Dirs, cwds: &[PathBuf]) -> Option<PathBuf> {
    newest(codex_days(dirs, CODEX_FOLDER_DAY_DIRS).into_iter().flat_map(|day| {
        list(&day).into_iter().filter(|file| {
            is_rollout(file)
                && codex_cwd(file).is_some_and(|cwd| cwds.iter().any(|c| same_directory(c, &cwd)))
        })
    }))
}

/// The transcript of an agent tab, or `None` when there is none to read yet.
/// `cwds` are the folders the agent may have started in, most likely first;
/// `id` is the pane's conversation id when known. Blocking.
pub(crate) fn find(
    agent: ModelAgent,
    dirs: &Dirs,
    cwds: &[PathBuf],
    id: Option<&str>,
) -> Option<(PathBuf, How)> {
    match (agent, id) {
        (ModelAgent::Claude, Some(id)) => claude_by_id(dirs, cwds, id).map(|f| (f, How::Id)),
        (ModelAgent::Codex, Some(id)) => codex_by_id(dirs, id).map(|f| (f, How::Id)),
        (ModelAgent::Claude, None) => claude_by_folder(dirs, cwds).map(|f| (f, How::Folder)),
        (ModelAgent::Codex, None) => codex_by_folder(dirs, cwds).map(|f| (f, How::Folder)),
    }
}
