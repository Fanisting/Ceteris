//! Skills of the selected tab's agent (Ceteris feature `skills-panel`,
//! ADR-053): Claude Code or Codex skills grouped Project (folder up to the
//! git root), Personal, Plugin (enabled Claude plugins) and Built in (Codex).
//!
//! Read only: lists `SKILL.md` headers, never writes. Agent config dirs come
//! from `CLAUDE_CONFIG_DIR` / `CODEX_HOME` so tests and sandbox runs read
//! temp copies. Blocking file I/O; call from a background thread.

use std::collections::HashSet;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use crate::ceteris::agent_model::ModelAgent;

const HEADER_BYTES: u64 = 16 * 1024;
const MAX_DESCRIPTION: usize = 600;
const MAX_SKILLS_PER_DIR: usize = 400;
const MAX_FRONT_MATTER_LINES: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GroupKind {
    Project,
    Personal,
    Plugin,
    System,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Skill {
    pub name: String,
    pub description: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Group {
    pub kind: GroupKind,
    /// Folder path or plugin name.
    pub label: String,
    pub skills: Vec<Skill>,
}

/// Where the agents keep their files.
pub(crate) struct Dirs {
    pub home: PathBuf,
    pub claude: PathBuf,
    pub codex: PathBuf,
}

impl Dirs {
    pub(crate) fn from_env() -> Self {
        let home = home::home_dir().unwrap_or_default();
        let dir = |var: &str, fallback: &str| {
            std::env::var_os(var)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(fallback))
        };
        Self {
            claude: dir("CLAUDE_CONFIG_DIR", ".claude"),
            codex: dir("CODEX_HOME", ".codex"),
            home,
        }
    }
}

/// `name` and `description` from YAML front matter (the subset skill files
/// use: plain, quoted, folded and literal scalars).
pub(crate) fn parse_front_matter(text: &str) -> (Option<String>, Option<String>) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let lines: Vec<&str> = text.lines().collect();
    let key_line = |line: &str| -> Option<(String, String)> {
        let (key, rest) = line.split_once(':')?;
        let mut chars = key.chars();
        let first = chars.next()?;
        ((first.is_ascii_alphabetic() || first == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        .then(|| (key.to_owned(), rest.trim().to_owned()))
    };
    if lines.first().map(|l| l.trim_end()) != Some("---")
        || lines.get(1).and_then(|l| key_line(l)).is_none()
    {
        return (None, None);
    }
    let Some(end) = lines.iter().skip(1).position(|l| matches!(l.trim_end(), "---" | "...")) else {
        return (None, None);
    };
    let end = end + 1;
    if end > MAX_FRONT_MATTER_LINES {
        return (None, None);
    }
    let (mut name, mut description) = (None, None);
    let mut i = 1;
    while i < end {
        let Some((key, first)) = key_line(lines[i]) else {
            i += 1;
            continue;
        };
        i += 1;
        let mut more = Vec::new();
        while i < end && (lines[i].starts_with([' ', '\t']) || lines[i].trim().is_empty()) {
            more.push(lines[i].trim());
            i += 1;
        }
        while more.last() == Some(&"") {
            more.pop();
        }
        let value = scalar(&first, &more);
        match key.as_str() {
            "name" if !value.is_empty() => name = Some(value),
            "description" if !value.is_empty() => description = Some(value),
            _ => {},
        }
    }
    (name, description)
}

fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn scalar(first: &str, more: &[&str]) -> String {
    let block = first.starts_with(['>', '|'])
        && first[1..].trim_start_matches(['-', '+']).bytes().all(|b| b.is_ascii_digit());
    if block {
        return squash(&more.join(" "));
    }
    if let Some(quote) = first.chars().next().filter(|c| *c == '"' || *c == '\'') {
        let mut all = first.to_owned();
        for line in more {
            all.push(' ');
            all.push_str(line);
        }
        let body = &all[1..];
        let body = body.rfind(quote).map_or(body, |end| &body[..end]);
        let body = if quote == '"' {
            body.replace("\\\"", "\"").replace("\\\\", "\\")
        } else {
            body.replace("''", "'")
        };
        return squash(&body);
    }
    let mut all = first.to_owned();
    for line in more {
        all.push(' ');
        all.push_str(line);
    }
    squash(&all)
}

fn skill_from(folder: &str, path: PathBuf, header: &str) -> Skill {
    let (name, description) = parse_front_matter(header);
    let mut description = description.unwrap_or_default();
    if description.chars().count() > MAX_DESCRIPTION {
        description = format!(
            "{}…",
            description.chars().take(MAX_DESCRIPTION - 1).collect::<String>().trim_end()
        );
    }
    Skill { name: name.unwrap_or_else(|| folder.to_owned()), description, path }
}

fn read_skill(folder: &str, path: PathBuf, seen: &mut HashSet<String>) -> Option<Skill> {
    let real = std::fs::canonicalize(&path).ok()?.to_string_lossy().to_lowercase();
    if !seen.insert(real) {
        return None;
    }
    let mut header = Vec::new();
    match std::fs::File::open(&path)
        .and_then(|file| file.take(HEADER_BYTES).read_to_end(&mut header))
    {
        Ok(_) => Some(skill_from(folder, path, &String::from_utf8_lossy(&header))),
        Err(error) => {
            log::debug!("agent_skills: {} not readable: {error}", path.display());
            Some(Skill { name: folder.to_owned(), description: String::new(), path })
        },
    }
}

fn skills_in(root: &Path, seen: &mut HashSet<String>) -> Vec<Skill> {
    let own = root.join("SKILL.md");
    if own.is_file() {
        let folder =
            root.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        return read_skill(&folder, own, seen).into_iter().collect();
    }
    let Ok(entries) = std::fs::read_dir(root) else { return Vec::new() };
    let mut names: Vec<String> = entries
        .filter_map(|entry| entry.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort();
    names.truncate(MAX_SKILLS_PER_DIR);
    names
        .iter()
        .filter_map(|name| read_skill(name, root.join(name).join("SKILL.md"), seen))
        .collect()
}

/// `cwd` and its parents up to the git root; only `cwd` when there is no
/// git root below home. Home itself is the personal group, never a project.
fn project_folders(cwd: &Path, home: &Path) -> Vec<PathBuf> {
    let home = home.to_string_lossy().to_lowercase();
    let mut out = Vec::new();
    let mut dir = Some(cwd);
    while let Some(current) = dir {
        if current.to_string_lossy().to_lowercase() == home {
            break;
        }
        out.push(current.to_path_buf());
        if current.join(".git").exists() {
            return out;
        }
        dir = current.parent();
    }
    out.truncate(1);
    out
}

fn read_json(path: &Path) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text)
        .map_err(|error| log::debug!("agent_skills: {} is not JSON: {error}", path.display()))
        .ok()
}

/// Enabled Claude plugins for this folder: `(name, skill roots)`.
fn claude_plugins(claude: &Path, cwd: &Path, folders: &[PathBuf]) -> Vec<(String, Vec<PathBuf>)> {
    let installed = read_json(&claude.join("plugins").join("installed_plugins.json"));
    let plugins = installed.as_ref().and_then(|v| v["plugins"].as_object());
    let mut enabled = serde_json::Map::new();
    let mut files = vec![claude.join("settings.json")];
    for dir in folders.iter().rev() {
        files.push(dir.join(".claude").join("settings.json"));
        files.push(dir.join(".claude").join("settings.local.json"));
    }
    for file in files {
        if let Some(map) = read_json(&file).and_then(|v| v["enabledPlugins"].as_object().cloned()) {
            enabled.extend(map);
        }
    }
    let cwd_lower = cwd.to_string_lossy().to_lowercase();
    let mut out = Vec::new();
    for (key, on) in enabled {
        if on != true {
            continue;
        }
        let Some(entries) = plugins.and_then(|p| p.get(&key)).and_then(|e| e.as_array()) else {
            continue;
        };
        let applies = |entry: &&serde_json::Value| match entry["scope"].as_str() {
            None | Some("user") => true,
            Some(_) => entry["projectPath"]
                .as_str()
                .is_some_and(|project| cwd_lower.starts_with(&project.to_lowercase())),
        };
        let Some(install) = entries.iter().find(applies).and_then(|e| e["installPath"].as_str())
        else {
            continue;
        };
        let install = PathBuf::from(install);
        let mut roots = vec![install.join("skills")];
        let manifest = read_json(&install.join(".claude-plugin").join("plugin.json"));
        let listed: Vec<String> = match manifest.as_ref().map(|m| &m["skills"]) {
            Some(serde_json::Value::String(path)) => vec![path.clone()],
            Some(serde_json::Value::Array(paths)) => {
                paths.iter().filter_map(|p| p.as_str().map(str::to_owned)).collect()
            },
            _ => Vec::new(),
        };
        for path in listed {
            // A manifest may only point inside its own plugin folder.
            if Path::new(&path).components().any(|c| matches!(c, std::path::Component::ParentDir))
                || Path::new(&path).is_absolute()
            {
                continue;
            }
            let root = install.join(path);
            if !roots.contains(&root) {
                roots.push(root);
            }
        }
        let name = manifest
            .as_ref()
            .and_then(|m| m["name"].as_str().map(str::to_owned))
            .unwrap_or_else(|| key.split('@').next().unwrap_or(&key).to_owned());
        out.push((name, roots));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The skill groups of `agent` for a tab in `cwd`. Empty groups are left out.
pub(crate) fn list(agent: ModelAgent, cwd: &Path, dirs: &Dirs) -> Vec<Group> {
    let mut seen = HashSet::new();
    let folders = project_folders(cwd, &dirs.home);
    let mut groups = Vec::new();
    let mut push =
        |kind: GroupKind, label: String, roots: &[PathBuf], seen: &mut HashSet<String>| {
            let mut skills: Vec<Skill> =
                roots.iter().flat_map(|root| skills_in(root, seen)).collect();
            if skills.is_empty() {
                return;
            }
            skills.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            groups.push(Group { kind, label, skills });
        };
    let label = |path: &Path| path.display().to_string();
    match agent {
        ModelAgent::Claude => {
            for dir in &folders {
                push(
                    GroupKind::Project,
                    label(dir),
                    &[dir.join(".claude").join("skills")],
                    &mut seen,
                );
            }
            let personal = dirs.claude.join("skills");
            push(GroupKind::Personal, label(&personal), std::slice::from_ref(&personal), &mut seen);
            for (name, roots) in claude_plugins(&dirs.claude, cwd, &folders) {
                push(GroupKind::Plugin, name, &roots, &mut seen);
            }
        },
        ModelAgent::Codex => {
            for dir in &folders {
                let roots = [dir.join(".agents").join("skills"), dir.join(".codex").join("skills")];
                push(GroupKind::Project, label(dir), &roots, &mut seen);
            }
            let codex = dirs.codex.join("skills");
            let roots = [codex.clone(), dirs.home.join(".agents").join("skills")];
            push(GroupKind::Personal, label(&codex), &roots, &mut seen);
            let system = codex.join(".system");
            push(GroupKind::System, label(&system), std::slice::from_ref(&system), &mut seen);
        },
    }
    groups
}

#[cfg(test)]
#[path = "agent_skills_tests.rs"]
mod tests;
