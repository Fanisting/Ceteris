//! Rules of the Ceteris file viewer that do not need a window: which files it
//! shows and how, the list of files opened beside one terminal pane (the
//! header pills), where the viewer sits, and when a changed file is reloaded.
//!
//! Ported from the Electron build (`src/shared/file-tree.ts`,
//! `src/shared/code-files.ts`, `src/renderer/pdf-view-store.ts`,
//! `src/renderer/components/FilePills.tsx`; ADR-016, ADR-017, ADR-059).
//! The GPUI view is `gpui_shell/ceteris/viewer.rs`.
//!
//! Do not read files or touch GPUI here; this module only decides.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// How the viewer shows a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    /// PDF. Shown by the PDF view slot (see `gpui_shell/ceteris/viewer.rs`).
    Pdf,
    Image,
    /// Markdown: opens rendered, edits on request.
    Markdown,
    /// Text, code and data files: opens in the light editor.
    Text,
}

impl FileKind {
    /// Stable lower case name used in logs and in the Runtime API.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Image => "image",
            Self::Markdown => "markdown",
            Self::Text => "text",
        }
    }
}

/// A command line linter the viewer runs after a save (ADR-040).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Linter {
    Ruff,
    Lintr,
    Sqlfluff,
}

/// How a text, code or data file is edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CodeFileInfo {
    /// Highlighter language id of the component library, `"text"` for none.
    pub language: &'static str,
    pub linter: Option<Linter>,
    /// Prose wraps at the pane edge; code and tables scroll sideways.
    pub wrap: bool,
}

const fn code(language: &'static str) -> CodeFileInfo {
    CodeFileInfo { language, linter: None, wrap: false }
}

const fn linted(language: &'static str, linter: Linter) -> CodeFileInfo {
    CodeFileInfo { language, linter: Some(linter), wrap: false }
}

const PROSE: CodeFileInfo = CodeFileInfo { language: "text", linter: None, wrap: true };

/// The Electron table of editable text types (`CODE_FILES`), keyed by lower
/// case extension. R, SAS and MATLAB use the grammars in
/// `gpui_shell/ceteris/grammars.rs`; Stata gets `ceteris::stata_highlight`;
/// Julia, Fortran and GAMS open as plain text (no grammar approved).
fn code_file(extension: &str) -> Option<CodeFileInfo> {
    Some(match extension {
        "txt" | "md" | "markdown" | "log" => PROSE,
        "tex" | "bib" | "typ" => CodeFileInfo { language: "text", linter: None, wrap: true },
        "rmd" | "qmd" => CodeFileInfo { language: "text", linter: Some(Linter::Lintr), wrap: true },
        "json" | "jsonl" | "ndjson" => code("json"),
        "py" | "pyi" => linted("python", Linter::Ruff),
        "r" => linted("r", Linter::Lintr),
        "sql" | "hive" => linted("sql", Linter::Sqlfluff),
        "sas" => code("sas"),
        "m" | "mod" => code("matlab"),
        // Stata is coloured by ceteris::stata_highlight on top of plain text.
        "jl" | "do" | "ado" | "gms" | "f" | "f90" => code("text"),
        "cpp" | "cc" | "cxx" | "hpp" | "hh" => code("cpp"),
        "c" | "h" => code("c"),
        "js" | "mjs" | "cjs" | "jsx" => code("javascript"),
        "ts" | "mts" | "cts" => code("typescript"),
        "tsx" => code("tsx"),
        "html" | "htm" | "vue" | "svelte" => code("html"),
        "xml" => code("xml"),
        "css" | "less" => code("css"),
        "scss" => code("scss"),
        "java" => code("java"),
        "cs" => code("csharp"),
        "kt" | "kts" => code("kotlin"),
        "scala" | "dart" | "pl" | "pm" => code("text"),
        "go" => code("go"),
        "rs" => code("rust"),
        "swift" => code("swift"),
        "rb" => code("ruby"),
        "lua" => code("lua"),
        "php" => code("php"),
        "yaml" | "yml" => code("yaml"),
        "toml" => code("toml"),
        "ini" | "cfg" | "conf" => code("ini"),
        "sh" | "bash" | "zsh" => code("bash"),
        "ps1" | "psm1" | "psd1" => code("powershell"),
        "bat" | "cmd" => code("text"),
        "csv" | "tsv" => code("text"),
        _ => return None,
    })
}

fn extension(path: &Path) -> Option<String> {
    path.extension().and_then(|extension| extension.to_str()).map(str::to_ascii_lowercase)
}

/// How the viewer shows `path`, or `None` when it cannot (the file tree then
/// only selects the file).
pub fn file_kind(path: &Path) -> Option<FileKind> {
    let extension = extension(path)?;
    Some(match extension.as_str() {
        "pdf" => FileKind::Pdf,
        "md" | "markdown" => FileKind::Markdown,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" => FileKind::Image,
        other => {
            code_file(other)?;
            FileKind::Text
        },
    })
}

/// Editing rules of a text, code or data file, `None` for other files.
pub fn code_file_info(path: &Path) -> Option<CodeFileInfo> {
    code_file(&extension(path)?)
}

/// Text files above this size open as read only pages (`large-text-files`).
pub const LARGE_TEXT_BYTES: u64 = 2 * 1024 * 1024;

/// At most this many files are listed beside one pane; the oldest that is not
/// shown drops off first.
pub const MAX_LISTED_FILES: usize = 20;

/// Files opened beside one terminal pane, in the order they were opened, and
/// the one on screen. Never empty: a viewer without files is closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileList {
    files: Vec<PathBuf>,
    shown: usize,
}

/// What removing a file from the list left behind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Removal {
    /// The last file went: close the viewer.
    Empty,
    /// The shown file went; its neighbour at this index is shown now.
    ShowNeighbour(usize),
    /// Another file went; the shown one stays.
    Kept,
    /// The path was not listed.
    NotListed,
}

impl FileList {
    /// A list whose first file is shown. `None` for no files.
    pub fn new(paths: impl IntoIterator<Item = PathBuf>) -> Option<Self> {
        let mut paths = paths.into_iter();
        let first = paths.next()?;
        let mut list = Self { files: vec![first], shown: 0 };
        list.add_hidden(paths);
        Some(list)
    }

    pub fn files(&self) -> &[PathBuf] {
        &self.files
    }

    pub fn shown_index(&self) -> usize {
        self.shown
    }

    pub fn shown(&self) -> &Path {
        &self.files[self.shown]
    }

    /// Show `paths[0]` and list the rest after the files already listed. A
    /// path already listed keeps its place. Returns whether the shown file
    /// changed.
    pub fn open(&mut self, paths: impl IntoIterator<Item = PathBuf>) -> bool {
        let mut paths = paths.into_iter();
        let Some(first) = paths.next() else { return false };
        let before = self.shown().to_path_buf();
        let at = self.insert(first);
        self.shown = at;
        self.add_hidden(paths);
        self.trim();
        before != self.shown()
    }

    /// Show the listed file at `index`. Returns whether it changed.
    pub fn select(&mut self, index: usize) -> bool {
        if index >= self.files.len() || index == self.shown {
            return false;
        }
        self.shown = index;
        true
    }

    /// Take `path` off the list. Removing the shown file shows the file that
    /// now sits at its index, or the one before it at the end of the list.
    pub fn remove(&mut self, path: &Path) -> Removal {
        let Some(index) = self.files.iter().position(|listed| listed == path) else {
            return Removal::NotListed;
        };
        if self.files.len() == 1 {
            return Removal::Empty;
        }
        self.files.remove(index);
        if index == self.shown {
            self.shown = index.min(self.files.len() - 1);
            Removal::ShowNeighbour(self.shown)
        } else {
            if index < self.shown {
                self.shown -= 1;
            }
            Removal::Kept
        }
    }

    /// Follow a rename made in the file tree.
    pub fn rename(&mut self, from: &Path, to: &Path) {
        for path in &mut self.files {
            if path == from {
                *path = to.to_path_buf();
            } else if let Ok(rest) = path.strip_prefix(from) {
                *path = to.join(rest);
            }
        }
    }

    fn insert(&mut self, path: PathBuf) -> usize {
        if let Some(at) = self.files.iter().position(|listed| *listed == path) {
            return at;
        }
        self.files.push(path);
        self.files.len() - 1
    }

    fn add_hidden(&mut self, paths: impl Iterator<Item = PathBuf>) {
        for path in paths {
            self.insert(path);
        }
        self.trim();
    }

    fn trim(&mut self) {
        while self.files.len() > MAX_LISTED_FILES {
            let oldest = usize::from(self.shown == 0);
            self.files.remove(oldest);
            if oldest < self.shown {
                self.shown -= 1;
            }
        }
    }
}

/// Where the viewer sits relative to its terminal (Electron `MainPane`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// One terminal on screen: the file takes the left half (or the share
    /// the user dragged), the terminal stays on the right.
    Half,
    /// Split panes: the file covers its own pane until closed.
    Card,
    /// No terminal to sit beside: the file fills the content area.
    Full,
}

pub fn placement(terminal_panes_on_screen: usize) -> Placement {
    match terminal_panes_on_screen {
        0 => Placement::Full,
        1 => Placement::Half,
        _ => Placement::Card,
    }
}

/// The file's share of the width beside a terminal before anyone drags.
pub const HALF: f32 = 0.5;

/// Least width the file and the terminal each keep in a drag.
pub const MIN_SIDE: f32 = 200.0;

/// The file's share when the line is dragged to `x` in an area `width` wide.
/// An area too narrow for two times [`MIN_SIDE`] stays at even halves.
pub fn file_share(x: f32, width: f32) -> f32 {
    if width <= MIN_SIDE * 2.0 {
        return HALF;
    }
    x.clamp(MIN_SIDE, width - MIN_SIDE) / width
}

/// Which pills fit the header. The shown file always has a pill; the others
/// join from the left while they fit next to it and the "+N" pill. Returns
/// the indexes drawn and the indexes folded into "+N", both in list order.
pub fn split_pills(
    widths: &[f32],
    shown: usize,
    gap: f32,
    more_width: f32,
    budget: f32,
) -> (Vec<usize>, Vec<usize>) {
    let all: f32 = widths.iter().map(|width| width + gap).sum::<f32>() - gap;
    if all <= budget {
        return ((0..widths.len()).collect(), Vec::new());
    }
    let shown = shown.min(widths.len().saturating_sub(1));
    let mut used = widths.get(shown).copied().unwrap_or(0.0) + gap + more_width;
    let mut visible = Vec::new();
    let mut hidden = Vec::new();
    for (index, width) in widths.iter().enumerate() {
        if index == shown {
            visible.push(index);
        } else if used + width + gap <= budget {
            used += width + gap;
            visible.push(index);
        } else {
            hidden.push(index);
        }
    }
    (visible, hidden)
}

/// Size and modification time of a file, as compared by the live refresh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStamp {
    pub len: u64,
    pub modified: Option<SystemTime>,
}

impl FileStamp {
    pub fn of(metadata: &std::fs::Metadata) -> Self {
        Self { len: metadata.len(), modified: metadata.modified().ok() }
    }
}

/// Live refresh of a shown file (Electron `watchPdf`). A file is reloaded only
/// after two polls in a row agree on a stamp that differs from the one read,
/// so a LaTeX run that is still writing is not shown half done.
#[derive(Clone, Debug, Default)]
pub struct RefreshWatch {
    baseline: Option<FileStamp>,
    pending: Option<FileStamp>,
}

impl RefreshWatch {
    /// Remember what the shown content was read from.
    pub fn loaded(&mut self, stamp: Option<FileStamp>) {
        self.baseline = stamp;
        self.pending = None;
    }

    /// Whether `stamp` differs from what the shown content was read from: the
    /// file changed on disk (used while the user has unsaved edits).
    pub fn changed_since_load(&self, stamp: Option<FileStamp>) -> bool {
        stamp.is_some() && stamp != self.baseline
    }

    /// Feed one poll. Returns true when the file should be reloaded now; the
    /// caller then calls [`Self::loaded`] with the stamp it read.
    pub fn poll(&mut self, stamp: Option<FileStamp>) -> bool {
        let Some(stamp) = stamp else {
            // Gone for now (a build deletes and rewrites it): wait.
            self.pending = None;
            return false;
        };
        if self.baseline == Some(stamp) {
            self.pending = None;
            return false;
        }
        if self.pending == Some(stamp) {
            self.pending = None;
            self.baseline = Some(stamp);
            return true;
        }
        self.pending = Some(stamp);
        false
    }
}

#[cfg(test)]
#[path = "file_viewer_tests.rs"]
mod tests;
