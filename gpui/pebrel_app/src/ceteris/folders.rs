//! The Ceteris folder list (bookmarks): the one top level grouping of tabs in
//! the sidebar. Port of the Electron `src/main/path-manager.ts` (ADR-015).
//!
//! Key design:
//! - The file is `bookmarks.json` in the data dir, byte compatible with the
//!   Electron build (`{version: 1, paths: [...], tagColors}`), so a data
//!   bundle from the Electron app imports as is. Fields this build does not
//!   use yet (`sshProfileId`) are kept and written back unchanged.
//! - A folder's identity is its path id: the normalized local path, or
//!   `ssh:<profile>:<remote path>` for remote folders. Tabs refer to folders
//!   by path id, never by the bookmark's random `id`.
//! - Any folder where a tab opens joins the list ([`Folders::ensure`]); the
//!   list never removes a folder on its own, not even an unreachable one.
//! - Writes go through a temp file and an atomic replace; the previous file is
//!   kept as `bookmarks.json.bak` and loaded when the main file is unreadable.
//!   A main file that cannot be parsed is copied aside before anything
//!   overwrites it, so a future format or a hand edit is never lost.
//!
//! Do not put GPUI types here; the UI wrapper is
//! `gpui_shell/ceteris/folder_store.rs`. Do not track which tab is in which
//! folder here; that is `tab_folders.rs`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::folder_tags::{self, TagColors};

pub(crate) const FILE_NAME: &str = "bookmarks.json";
pub(crate) const MAX_DISPLAY_NAME_CHARS: usize = 100;

/// A folder's identity: normalized local path or `ssh:<profile>:<path>`.
pub(crate) type FolderId = String;

/// One folder of the list, as stored in `bookmarks.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Bookmark {
    pub id: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_profile_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_template_id: Option<String>,
    pub added_at: u64,
}

impl Bookmark {
    pub(crate) fn is_remote(&self) -> bool {
        self.kind.as_deref() == Some("ssh")
    }

    /// The path id tabs use to refer to this folder.
    pub(crate) fn folder_id(&self) -> FolderId {
        match (&self.kind.as_deref(), &self.ssh_profile_id) {
            (Some("ssh"), Some(profile)) => ssh_folder_id(profile, &self.path),
            _ => normalize_local(&self.path).unwrap_or_else(|_| self.path.clone()),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BookmarksFile {
    version: u32,
    paths: Vec<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tag_colors: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FolderError {
    AlreadyInList(FolderId),
    NotInList(FolderId),
    InvalidName(String),
    InvalidOrder(String),
    InvalidPath(String),
}

impl std::fmt::Display for FolderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadyInList(id) => write!(f, "folder {id} is already in the list"),
            Self::NotInList(id) => write!(
                f,
                "folder {id} is not in the list; it may have been removed in another window, \
                 refresh the sidebar and try again"
            ),
            Self::InvalidName(why) | Self::InvalidOrder(why) | Self::InvalidPath(why) => {
                f.write_str(why)
            },
        }
    }
}

/// Where the list came from at load, for the startup log and a toast.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LoadSource {
    Main,
    Backup {
        main_error: String,
    },
    Empty,
    /// Neither file could be read; the unreadable main file was copied aside.
    Reset {
        error: String,
        kept_as: Option<PathBuf>,
    },
}

/// Normalizes a local folder path. On Windows as the Electron `normalizePath`
/// does: absolute, upper case drive letter, backslashes, no trailing separator
/// except at a drive root. Elsewhere: absolute, no trailing slash except at `/`.
///
/// # Errors
/// When the path is empty or cannot be made absolute.
pub(crate) fn normalize_local(input: &str) -> Result<FolderId, FolderError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(FolderError::InvalidPath("folder path is empty".into()));
    }
    let absolute = std::path::absolute(trimmed).map_err(|error| {
        FolderError::InvalidPath(format!(
            "cannot resolve folder path {trimmed:?}: {error}; pick the folder again"
        ))
    })?;
    // A folder id is also the path its tabs open in, so it keeps the system's own
    // separator: `\Users\me` is not a folder on a Mac.
    if std::path::MAIN_SEPARATOR == '/' {
        return Ok(trim_posix(&absolute.to_string_lossy()));
    }
    // Windows paths, as in the Electron bookmarks.json written on Windows.
    let mut text = absolute.to_string_lossy().replace('/', "\\");
    if let Some(stripped) = text.strip_prefix(r"\\?\")
        && !stripped.starts_with("UNC\\")
    {
        text = stripped.to_owned();
    }
    let bytes = text.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_lowercase() {
        text = format!("{}{}", (bytes[0] as char).to_ascii_uppercase(), &text[1..]);
    }
    while text.ends_with('\\') && !is_root(&text) {
        text.pop();
    }
    Ok(text)
}

fn trim_posix(path: &str) -> FolderId {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() { "/".into() } else { trimmed.to_owned() }
}

/// A drive root such as `C:\`, which keeps its separator.
fn is_root(path: &str) -> bool {
    let b = path.as_bytes();
    b.len() == 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\'
}

fn encode_component(text: &str) -> String {
    // encodeURIComponent: keep A-Z a-z 0-9 - _ . ! ~ * ' ( ), escape the rest.
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn normalize_remote(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return "~".into();
    }
    let mut text = trimmed.replace('\\', "/");
    while text.len() > 1 && text.ends_with('/') {
        text.pop();
    }
    text
}

pub(crate) fn ssh_folder_id(profile: &str, path: &str) -> FolderId {
    format!("ssh:{}:{}", encode_component(profile), encode_component(&normalize_remote(path)))
}

/// The id for a folder given by the user (a picked or dropped local path).
///
/// # Errors
/// See [`normalize_local`].
pub(crate) fn local_folder_id(path: &Path) -> Result<FolderId, FolderError> {
    normalize_local(&path.to_string_lossy())
}

/// The folder list with its tag colours.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Folders {
    bookmarks: Vec<Bookmark>,
    tag_colors: TagColors,
}

impl Folders {
    pub(crate) fn bookmarks(&self) -> &[Bookmark] {
        &self.bookmarks
    }

    pub(crate) fn tag_colors(&self) -> &TagColors {
        &self.tag_colors
    }

    pub(crate) fn get(&self, id: &str) -> Option<&Bookmark> {
        self.bookmarks.iter().find(|b| b.folder_id() == id)
    }

    fn get_mut(&mut self, id: &str) -> Result<&mut Bookmark, FolderError> {
        self.bookmarks
            .iter_mut()
            .find(|b| b.folder_id() == id)
            .ok_or_else(|| FolderError::NotInList(id.to_owned()))
    }

    /// Adds a local folder at the end of the list.
    ///
    /// # Errors
    /// [`FolderError::AlreadyInList`] when the folder is there already, or an
    /// invalid path.
    pub(crate) fn add_local(&mut self, path: &Path, now_ms: u64) -> Result<FolderId, FolderError> {
        let id = local_folder_id(path)?;
        if self.get(&id).is_some() {
            return Err(FolderError::AlreadyInList(id));
        }
        self.bookmarks.push(Bookmark {
            id: new_uuid(),
            path: id.clone(),
            kind: Some("local".into()),
            ssh_profile_id: None,
            tags: Vec::new(),
            display_name: None,
            default_template_id: None,
            added_at: now_ms,
        });
        Ok(id)
    }

    /// Makes sure the folder of a newly opened tab is in the list (ADR-015:
    /// any folder where a tab opens stays). Returns whether it was added.
    ///
    /// # Errors
    /// An invalid path.
    pub(crate) fn ensure_local(&mut self, path: &Path, now_ms: u64) -> Result<bool, FolderError> {
        match self.add_local(path, now_ms) {
            Ok(_) => Ok(true),
            Err(FolderError::AlreadyInList(_)) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Adds a folder on an SSH server (`profile` is the profile id) at the
    /// end of the list, or finds it there. Returns its id and whether it was
    /// added.
    ///
    /// # Errors
    /// An empty profile id.
    pub(crate) fn ensure_remote(
        &mut self,
        profile: &str,
        path: &str,
        now_ms: u64,
    ) -> Result<(FolderId, bool), FolderError> {
        if profile.trim().is_empty() {
            return Err(FolderError::InvalidPath(format!(
                "remote folder {path:?} has no SSH server; pick the server again"
            )));
        }
        let id = ssh_folder_id(profile, path);
        if self.get(&id).is_some() {
            return Ok((id, false));
        }
        self.bookmarks.push(Bookmark {
            id: new_uuid(),
            path: normalize_remote(path),
            kind: Some("ssh".into()),
            ssh_profile_id: Some(profile.to_owned()),
            tags: Vec::new(),
            display_name: None,
            default_template_id: None,
            added_at: now_ms,
        });
        Ok((id, true))
    }

    /// Removes a folder from the list. The folder on disk is untouched.
    ///
    /// # Errors
    /// [`FolderError::NotInList`].
    pub(crate) fn remove(&mut self, id: &str) -> Result<(), FolderError> {
        let before = self.bookmarks.len();
        self.bookmarks.retain(|b| b.folder_id() != id);
        if self.bookmarks.len() == before {
            return Err(FolderError::NotInList(id.to_owned()));
        }
        Ok(())
    }

    /// Sets the shown name; an empty name goes back to the folder's own name.
    ///
    /// # Errors
    /// [`FolderError::NotInList`] or a name over 100 characters.
    pub(crate) fn rename(&mut self, id: &str, name: &str) -> Result<(), FolderError> {
        let name = name.trim();
        if name.chars().count() > MAX_DISPLAY_NAME_CHARS {
            return Err(FolderError::InvalidName(format!(
                "folder name is {} characters; the limit is {MAX_DISPLAY_NAME_CHARS}",
                name.chars().count()
            )));
        }
        let bookmark = self.get_mut(id)?;
        bookmark.display_name = (!name.is_empty()).then(|| name.to_owned());
        Ok(())
    }

    /// Moves one folder to `to` (an index in the list after removal), the
    /// operation a drag in the sidebar produces.
    ///
    /// # Errors
    /// [`FolderError::NotInList`].
    pub(crate) fn move_to(&mut self, id: &str, to: usize) -> Result<(), FolderError> {
        let from = self
            .bookmarks
            .iter()
            .position(|b| b.folder_id() == id)
            .ok_or_else(|| FolderError::NotInList(id.to_owned()))?;
        let bookmark = self.bookmarks.remove(from);
        let to = to.min(self.bookmarks.len());
        self.bookmarks.insert(to, bookmark);
        Ok(())
    }

    /// Moves `id` to where `target` is: a folder dragged down lands after
    /// the target, one dragged up lands before it (the drop on a folder row
    /// or a pebble).
    ///
    /// # Errors
    /// [`FolderError::NotInList`] for either folder.
    pub(crate) fn move_onto(&mut self, id: &str, target: &str) -> Result<(), FolderError> {
        let to = self
            .bookmarks
            .iter()
            .position(|b| b.folder_id() == target)
            .ok_or_else(|| FolderError::NotInList(target.to_owned()))?;
        self.move_to(id, to)
    }

    /// Replaces the order with `ids`, which must name every folder once.
    ///
    /// # Errors
    /// [`FolderError::InvalidOrder`] when `ids` is not a permutation.
    pub(crate) fn reorder(&mut self, ids: &[FolderId]) -> Result<(), FolderError> {
        if ids.len() != self.bookmarks.len() {
            return Err(FolderError::InvalidOrder(format!(
                "reorder got {} folders but the list has {}; refresh and drag again",
                ids.len(),
                self.bookmarks.len()
            )));
        }
        let mut by_id: HashMap<FolderId, Bookmark> =
            self.bookmarks.iter().map(|b| (b.folder_id(), b.clone())).collect();
        let mut next = Vec::with_capacity(ids.len());
        for id in ids {
            let bookmark = by_id.remove(id).ok_or_else(|| {
                FolderError::InvalidOrder(format!("reorder names {id} twice or it is not listed"))
            })?;
            next.push(bookmark);
        }
        self.bookmarks = next;
        Ok(())
    }

    /// Replaces a folder's tags; an empty list clears them.
    ///
    /// # Errors
    /// [`FolderError::NotInList`].
    pub(crate) fn set_tags<S: AsRef<str>>(
        &mut self,
        id: &str,
        tags: &[S],
    ) -> Result<(), FolderError> {
        self.get_mut(id)?.tags = folder_tags::normalize_tags(tags);
        Ok(())
    }

    /// Picks a tag's colour from the palette.
    ///
    /// # Errors
    /// [`FolderError::InvalidName`] when the colour id is not in the palette.
    pub(crate) fn set_tag_color(&mut self, tag: &str, color: &str) -> Result<(), FolderError> {
        if !folder_tags::is_tag_color_id(color) {
            return Err(FolderError::InvalidName(format!(
                "tag colour {color:?} is not in the palette"
            )));
        }
        self.tag_colors.insert(tag.to_owned(), color.to_owned());
        Ok(())
    }

    /// Renames a tag on every folder. Naming it after another tag merges the
    /// two, keeping that tag's spelling and colour.
    ///
    /// # Errors
    /// [`FolderError::InvalidName`] when the new name is blank.
    pub(crate) fn rename_tag(&mut self, tag: &str, new_name: &str) -> Result<(), FolderError> {
        let Some(typed) = folder_tags::normalize_tags(&[new_name]).into_iter().next() else {
            return Err(FolderError::InvalidName("tag name cannot be blank".into()));
        };
        let existing = self
            .bookmarks
            .iter()
            .flat_map(|b| b.tags.iter())
            .find(|name| name.as_str() != tag && name.to_lowercase() == typed.to_lowercase())
            .cloned();
        let target = existing.unwrap_or(typed);
        for bookmark in &mut self.bookmarks {
            if bookmark.tags.iter().any(|name| name == tag) {
                let renamed: Vec<String> = bookmark
                    .tags
                    .iter()
                    .map(|name| if name == tag { target.clone() } else { name.clone() })
                    .collect();
                bookmark.tags = folder_tags::normalize_tags(&renamed);
            }
        }
        if let Some(color) = self.tag_colors.remove(tag) {
            self.tag_colors.entry(target).or_insert(color);
        }
        Ok(())
    }

    /// Removes a tag from every folder and forgets its colour.
    pub(crate) fn delete_tag(&mut self, tag: &str) {
        for bookmark in &mut self.bookmarks {
            bookmark.tags.retain(|name| name != tag);
        }
        self.tag_colors.remove(tag);
    }

    /// Sets or clears the template a double click on the folder launches.
    ///
    /// # Errors
    /// [`FolderError::NotInList`].
    pub(crate) fn set_default_template(
        &mut self,
        id: &str,
        template: Option<&str>,
    ) -> Result<(), FolderError> {
        self.get_mut(id)?.default_template_id = template.map(str::to_owned);
        Ok(())
    }

    /// Parses `bookmarks.json` text, dropping entries the Electron loader
    /// drops too (no path, ssh without profile).
    ///
    /// # Errors
    /// Text that is not a v1 bookmarks file.
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let file: BookmarksFile =
            serde_json::from_str(text).map_err(|error| format!("not a bookmarks file: {error}"))?;
        if file.version != 1 {
            return Err(format!(
                "bookmarks file version {} is newer than this build understands (1)",
                file.version
            ));
        }
        let mut bookmarks: Vec<Bookmark> = Vec::new();
        for raw in file.paths {
            let Ok(mut bookmark) = serde_json::from_value::<Bookmark>(raw.clone()) else {
                log::warn!("ceteris folders: dropping unreadable bookmark entry {raw}");
                continue;
            };
            if bookmark.is_remote() && bookmark.ssh_profile_id.is_none() {
                log::warn!(
                    "ceteris folders: dropping ssh folder without profile {}",
                    bookmark.path
                );
                continue;
            }
            bookmark.tags = folder_tags::normalize_tags(&bookmark.tags);
            let id = bookmark.folder_id();
            if bookmarks.iter().any(|b| b.folder_id() == id) {
                continue;
            }
            bookmarks.push(bookmark);
        }
        let tag_colors = file
            .tag_colors
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(tag, color)| {
                color
                    .as_str()
                    .filter(|c| folder_tags::is_tag_color_id(c))
                    .map(|c| (tag, c.to_owned()))
            })
            .collect();
        Ok(Self { bookmarks, tag_colors })
    }

    pub(crate) fn to_json(&self) -> String {
        let file = serde_json::json!({
            "version": 1,
            "paths": self.bookmarks,
            "tagColors": self.tag_colors,
        });
        serde_json::to_string_pretty(&file).expect("bookmarks serialize to JSON")
    }

    /// Loads the list from `dir/bookmarks.json`, falling back to the `.bak`.
    pub(crate) fn load(dir: &Path) -> (Self, LoadSource) {
        let main = dir.join(FILE_NAME);
        let backup = backup_path(&main);
        let main_error = match std::fs::read_to_string(&main) {
            Ok(text) => match Self::parse(&text) {
                Ok(folders) => return (folders, LoadSource::Main),
                Err(error) => error,
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return (Self::default(), LoadSource::Empty);
            },
            Err(error) => format!("cannot read {}: {error}", main.display()),
        };
        if let Ok(text) = std::fs::read_to_string(&backup)
            && let Ok(folders) = Self::parse(&text)
        {
            return (folders, LoadSource::Backup { main_error });
        }
        // Keep the unreadable file: the next save would otherwise replace it.
        let kept = main.with_extension(format!("json.unreadable-{}", now_ms()));
        let kept_as = std::fs::copy(&main, &kept).ok().map(|_| kept);
        (Self::default(), LoadSource::Reset { error: main_error, kept_as })
    }

    /// Writes the list atomically, keeping the previous file as `.bak`.
    ///
    /// # Errors
    /// The I/O error with the file path, so the caller can show it.
    pub(crate) fn save(&self, dir: &Path) -> Result<(), String> {
        let main = dir.join(FILE_NAME);
        if main.exists()
            && let Err(error) = std::fs::copy(&main, backup_path(&main))
        {
            log::warn!("ceteris folders: cannot keep backup of {}: {error}", main.display());
        }
        crate::atomic_file::write(&main, self.to_json().as_bytes()).map_err(|error| {
            format!(
                "cannot save the folder list to {}: {error}; check that the data folder is \
                 writable and the disk is not full",
                main.display()
            )
        })
    }
}

fn backup_path(main: &Path) -> PathBuf {
    main.with_extension("json.bak")
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default()
}

pub(crate) fn new_uuid() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("the OS random source is available");
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
}

/// Short names for folders, with parent folders added until same-named ones
/// differ (`src`, `a/src`, `b/src`). A user given name always wins.
pub(crate) fn display_names(
    entries: &[(FolderId, String, Option<String>)],
) -> HashMap<FolderId, String> {
    let mut result = HashMap::new();
    let mut pending: Vec<(FolderId, Vec<String>, usize)> = Vec::new();
    for (id, path, display_name) in entries {
        match display_name.as_deref().filter(|n| !n.is_empty()) {
            Some(name) => {
                result.insert(id.clone(), name.to_owned());
            },
            None => {
                let segments: Vec<String> =
                    path.split(['/', '\\']).filter(|s| !s.is_empty()).map(str::to_owned).collect();
                pending.push((id.clone(), segments, 1));
            },
        }
    }
    let tail = |segments: &[String], depth: usize| -> String {
        let take = depth.min(segments.len());
        segments[segments.len() - take..].join("/")
    };
    for _ in 0..16 {
        let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
        for (ix, (_, segments, depth)) in pending.iter().enumerate() {
            groups.entry(tail(segments, *depth)).or_default().push(ix);
        }
        let mut next = Vec::new();
        for (name, members) in groups {
            if members.len() == 1 {
                result.insert(pending[members[0]].0.clone(), name);
                continue;
            }
            for ix in members {
                let (id, segments, depth) = &pending[ix];
                if *depth < segments.len() {
                    next.push((id.clone(), segments.clone(), depth + 1));
                } else {
                    result.insert(id.clone(), name.clone());
                }
            }
        }
        if next.is_empty() {
            return result;
        }
        pending = next;
    }
    for (id, segments, depth) in pending {
        result.entry(id).or_insert_with(|| tail(&segments, depth));
    }
    result
}

#[cfg(test)]
#[path = "folders_tests.rs"]
mod tests;
