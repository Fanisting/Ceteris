//! Data bundle: move a setup to another PC (Electron `src/main/data-bundle.ts`).
//!
//! A bundle is a folder: `manifest.json` (`ceteris-export` v1), `ceteris.json`
//! (a settings archive without secrets), `tabs.json` (the open tabs), and
//! optionally `agents/<claude|codex>/...` with Claude Code and Codex chats.
//! Only the allowlisted chat entries are copied, never credentials
//! (`.credentials.json`, `auth.json`). Import only adds or updates files,
//! never deletes, and the Codex sqlite index is copied only when absent.
//!
//! The agent folders are passed in by the caller (they follow
//! `CLAUDE_CONFIG_DIR` and `CODEX_HOME`); this module never guesses a home.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub(crate) const FORMAT: &str = "ceteris-export";
const MANIFEST: &str = "manifest.json";
const ARCHIVE: &str = "ceteris.json";
const TABS: &str = "tabs.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Agent {
    Claude,
    Codex,
}

impl Agent {
    pub(crate) const ALL: [Self; 2] = [Self::Claude, Self::Codex];

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }

    /// Chat history entries under the agent's config folder; nothing else is
    /// ever copied.
    fn entries(self) -> &'static [&'static str] {
        match self {
            Self::Claude => &["projects", "file-history", "history.jsonl"],
            Self::Codex => &[
                "sessions",
                "archived_sessions",
                "session_index.jsonl",
                "history.jsonl",
                "thread_history_1.sqlite",
            ],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CopyStats {
    pub files: u64,
    pub bytes: u64,
    pub failed: u64,
}

/// One open tab, as the Electron bundle stores it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BundleTab {
    pub path_id: String,
    pub template_id: String,
    pub display_name: String,
    pub current_cwd: Option<String>,
    pub agent: Option<String>,
}

#[derive(Debug)]
pub(crate) enum BundleError {
    NotBundle(PathBuf),
    Format(String),
    Io(io::Error),
}

impl fmt::Display for BundleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotBundle(dir) => write!(
                f,
                "import data bundle: {} has no manifest.json, so it is not a Ceteris export or \
                 the export did not finish. Pick the folder Export data bundle created.",
                dir.display()
            ),
            Self::Format(found) => write!(
                f,
                "import data bundle: unsupported export {found}; only ceteris-export v1 is \
                 known. Update this build."
            ),
            Self::Io(error) => write!(f, "import data bundle: {error}"),
        }
    }
}

impl std::error::Error for BundleError {}

impl From<io::Error> for BundleError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Files and bytes an agent's chats would add to a bundle.
pub(crate) fn measure(agent: Agent, root: &Path) -> CopyStats {
    let mut stats = CopyStats::default();
    for entry in agent.entries() {
        walk(&root.join(entry), &mut |_, size| {
            stats.files += 1;
            stats.bytes += size;
        });
    }
    stats
}

/// Write a bundle into `dir` (created if missing).
///
/// # Errors
/// When the manifest, archive or tab list cannot be written. Agent files that
/// fail to copy are counted in `CopyStats::failed` instead.
pub(crate) fn write(
    dir: &Path,
    archive: &Value,
    tabs: &[BundleTab],
    agents: &[(Agent, PathBuf)],
    home: &str,
    hostname: &str,
    now_ms: u64,
) -> io::Result<Value> {
    std::fs::create_dir_all(dir)?;
    write_json(&dir.join(ARCHIVE), archive)?;
    write_json(&dir.join(TABS), &serde_json::to_value(tabs).map_err(io::Error::other)?)?;
    let mut stats = serde_json::Map::new();
    for (agent, root) in agents {
        let target = dir.join("agents").join(agent.id());
        let mut agent_stats = CopyStats::default();
        for entry in agent.entries() {
            let source = root.join(entry);
            walk(&source, &mut |file, size| {
                let relative = file.strip_prefix(root).expect("walk stays under root");
                copy_file(file, &target.join(relative), size, &mut agent_stats);
            });
        }
        stats.insert(agent.id().to_owned(), json!(agent_stats));
    }
    let manifest = json!({
        "format": FORMAT,
        "version": 1,
        "createdAt": now_ms,
        "hostname": hostname,
        "home": home,
        "tabs": tabs.len(),
        "agents": stats,
    });
    write_json(&dir.join(MANIFEST), &manifest)?;
    Ok(manifest)
}

/// Read and check `manifest.json`.
///
/// # Errors
/// See [`BundleError`].
pub(crate) fn read_manifest(dir: &Path) -> Result<Value, BundleError> {
    let bytes = match std::fs::read(dir.join(MANIFEST)) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(BundleError::NotBundle(dir.to_owned()));
        },
        Err(error) => return Err(error.into()),
    };
    let manifest: Value = serde_json::from_slice(&bytes)
        .map_err(|error| BundleError::Format(format!("(manifest is not JSON: {error})")))?;
    if manifest["format"] != json!(FORMAT) || manifest["version"] != json!(1) {
        return Err(BundleError::Format(format!(
            "{} v{}",
            manifest["format"], manifest["version"]
        )));
    }
    Ok(manifest)
}

/// Bytes of the bundled settings archive.
pub(crate) fn archive_bytes(dir: &Path) -> io::Result<Vec<u8>> {
    std::fs::read(dir.join(ARCHIVE))
}

/// The bundled tabs with paths moved from the source home to `home`; tabs
/// whose folder does not exist here are counted, not returned.
///
/// # Errors
/// When `tabs.json` cannot be read or parsed.
pub(crate) fn read_tabs(
    dir: &Path,
    source_home: &str,
    home: &str,
) -> Result<(Vec<BundleTab>, usize), BundleError> {
    let tabs: Vec<BundleTab> = serde_json::from_slice(&std::fs::read(dir.join(TABS))?)
        .map_err(|error| BundleError::Format(format!("(tabs.json: {error})")))?;
    let mut kept = Vec::new();
    let mut missing = 0;
    for mut tab in tabs {
        tab.path_id = remap_home_path(&tab.path_id, source_home, home);
        tab.current_cwd = tab.current_cwd.map(|cwd| remap_home_path(&cwd, source_home, home));
        if Path::new(&tab.path_id).is_dir() {
            kept.push(tab);
        } else {
            missing += 1;
        }
    }
    Ok((kept, missing))
}

/// Copy bundled chats of every agent present in the bundle into `roots`.
/// Never deletes; an existing file is replaced only by a newer one, and the
/// Codex sqlite index only lands where none exists.
pub(crate) fn import_agents(
    dir: &Path,
    source_home: &str,
    home: &str,
    roots: &[(Agent, PathBuf)],
) -> Vec<(Agent, CopyStats)> {
    let mut results = Vec::new();
    for (agent, root) in roots {
        let source = dir.join("agents").join(agent.id());
        if !source.is_dir() {
            continue;
        }
        let mut stats = CopyStats::default();
        walk(&source, &mut |file, size| {
            let relative = file.strip_prefix(&source).expect("walk stays under source");
            let mut parts: Vec<String> =
                relative.iter().map(|part| part.to_string_lossy().into_owned()).collect();
            let Some(top) = parts.first().cloned() else { return };
            if !agent.entries().contains(&top.as_str()) {
                return;
            }
            if *agent == Agent::Claude && top == "projects" && parts.len() > 1 {
                parts[1] = remap_claude_project(&parts[1], source_home, home);
            }
            let target = parts.iter().fold(root.clone(), |path, part| path.join(part));
            if let Ok(existing) = std::fs::metadata(&target) {
                if top == "thread_history_1.sqlite" {
                    return;
                }
                let newer = std::fs::metadata(file)
                    .and_then(|incoming| Ok((incoming.modified()?, existing.modified()?)))
                    .is_ok_and(|(incoming, existing)| incoming > existing);
                if !newer {
                    return;
                }
            }
            copy_file(file, &target, size, &mut stats);
        });
        results.push((*agent, stats));
    }
    results
}

/// Claude Code names project folders after the path with every
/// non-alphanumeric character replaced by `-`.
pub(crate) fn encode_claude_project(path: &str) -> String {
    path.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

fn remap_claude_project(name: &str, from_home: &str, to_home: &str) -> String {
    let from = encode_claude_project(from_home);
    let lower = name.to_lowercase();
    let prefix = from.to_lowercase();
    if lower == prefix || lower.starts_with(&format!("{prefix}-")) {
        format!("{}{}", encode_claude_project(to_home), &name[from.len()..])
    } else {
        name.to_owned()
    }
}

fn remap_home_path(path: &str, from_home: &str, to_home: &str) -> String {
    let lower = path.to_lowercase();
    let prefix = from_home.to_lowercase();
    if !prefix.is_empty()
        && (lower == prefix
            || lower.starts_with(&format!("{prefix}\\"))
            || lower.starts_with(&format!("{prefix}/")))
    {
        format!("{to_home}{}", &path[from_home.len()..])
    } else {
        path.to_owned()
    }
}

/// Files under `path`, symlinks skipped (a link could point anywhere).
fn walk(path: &Path, visit: &mut dyn FnMut(&Path, u64)) {
    let Ok(info) = std::fs::symlink_metadata(path) else { return };
    if info.file_type().is_symlink() {
        return;
    }
    if info.is_file() {
        visit(path, info.len());
        return;
    }
    if info.is_dir()
        && let Ok(entries) = std::fs::read_dir(path)
    {
        for entry in entries.flatten() {
            walk(&entry.path(), visit);
        }
    }
}

fn copy_file(from: &Path, to: &Path, size: u64, stats: &mut CopyStats) {
    let copied = to
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::copy(from, to))
        .and_then(|_| {
            let modified = std::fs::metadata(from)?.modified()?;
            std::fs::File::options().write(true).open(to)?.set_modified(modified)
        });
    match copied {
        Ok(()) => {
            stats.files += 1;
            stats.bytes += size;
        },
        Err(error) => {
            log::warn!("data bundle: copying {} failed: {error}", from.display());
            stats.failed += 1;
        },
    }
}

fn write_json(path: &Path, value: &Value) -> io::Result<()> {
    let mut bytes = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
    bytes.push(b'\n');
    crate::atomic_file::write(path, &bytes)
}

#[cfg(test)]
mod tests;
