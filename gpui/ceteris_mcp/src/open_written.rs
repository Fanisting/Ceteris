//! `ceteris-mcp hook open-written`: the PostToolUse hook that shows the file Claude Code
//! just wrote, or the PDF one of its commands just built, beside the tab (ADR-058).
//!
//! - Write, Edit and MultiEdit name the file in `tool_input.file_path`: that file is shown.
//! - A Bash command names no output file Claude Code can see, so PDFs are found by rule:
//!   only a command that runs a document builder (latexmk, pdflatex, typst, pandoc, quarto,
//!   ...) counts. The candidates are the .pdf files it names, the PDF next to each source it
//!   names (paper.tex -> paper.pdf, also in -outdir / --output-directory), or, when it names
//!   none (a bare `latexmk`), every PDF in the tab's folder. The newest one changed in the
//!   last [`BUILD_WINDOW`] opens, so a failed build shows the previous PDF.
//! - Agent bookkeeping is never shown: files under the agent config folders and the temp
//!   folder, and anything inside a .git or .omc folder.
//!
//! This is a port of the Electron plugin's `hooks/open-written.mjs`, including its
//! command patterns, which are matched by hand here to keep the binary free of a regex
//! dependency.
//!
//! Do not print anything: hook output can reach Claude's context. Do not open more than one
//! file per tool call.

use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::Value;

/// The Bash tool's longest timeout: a build that started inside it finished inside it.
pub const BUILD_WINDOW: Duration = Duration::from_secs(10 * 60);

const BUILDERS: [&str; 11] = [
    "latexmk",
    "pdflatex",
    "xelatex",
    "lualatex",
    "tectonic",
    "typst",
    "pandoc",
    "quarto",
    "marp",
    "weasyprint",
    "wkhtmltopdf",
];
const R_BUILDERS: [&str; 2] = ["rmarkdown::render", "bookdown::render_book"];
/// Extensions a path token may end with, in the order the Electron pattern tries them.
const TOKEN_EXTENSIONS: [&str; 8] = ["pdf", "tex", "typ", "md", "markdown", "qmd", "rmd", "html"];
const SOURCE_EXTENSIONS: [&str; 7] = ["tex", "typ", "md", "markdown", "qmd", "rmd", "html"];
const OUT_DIR_FLAGS: [&str; 4] = ["outdir", "output-directory", "output-dir", "aux-directory"];

/// File system reads the PDF search needs; a fake in tests.
pub trait Files {
    /// Modification time of a regular file, `None` for anything else.
    fn mtime(&self, path: &Path) -> Option<SystemTime>;
    /// Names in a folder, empty when it cannot be read.
    fn list(&self, dir: &Path) -> Vec<String>;
}

pub struct RealFiles;

impl Files for RealFiles {
    fn mtime(&self, path: &Path) -> Option<SystemTime> {
        let meta = std::fs::metadata(path).ok()?;
        if meta.is_file() { meta.modified().ok() } else { None }
    }

    fn list(&self, dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// Folders whose files are agent bookkeeping, never shown.
pub struct Excluded {
    pub roots: Vec<PathBuf>,
}

impl Excluded {
    /// `~/.claude`, `~/.codex`, the agents' config folders when moved by env, and temp.
    pub fn from_process_env() -> Self {
        let mut roots = Vec::new();
        if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            let home = PathBuf::from(home);
            roots.push(home.join(".claude"));
            roots.push(home.join(".codex"));
        }
        for name in ["CLAUDE_CONFIG_DIR", "CODEX_HOME"] {
            if let Some(dir) = std::env::var_os(name).filter(|dir| !dir.is_empty()) {
                roots.push(PathBuf::from(dir));
            }
        }
        roots.push(std::env::temp_dir());
        Self { roots }
    }
}

/// Lexically resolves `path` against `base` (Node's `path.resolve`): absolute paths win,
/// `.` and `..` are folded.
pub fn resolve(base: &Path, path: &Path) -> PathBuf {
    let joined = base.join(path);
    let mut out = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::CurDir => {},
            Component::ParentDir => {
                // Never pop past the root or drive prefix.
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                }
            },
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn normal(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

/// Whether a path is agent bookkeeping that should never pop up beside the tab.
pub fn is_agent_bookkeeping(path: &Path, excluded: &Excluded) -> bool {
    let p = normal(path);
    let under = |root: &Path| {
        let r = normal(root);
        let r = r.trim_end_matches('/');
        p == r || p.starts_with(&format!("{r}/"))
    };
    if excluded.roots.iter().any(|root| under(root)) {
        return true;
    }
    p.contains("/.git/") || p.contains("/.omc/")
}

const fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The command runs a document builder. Matches a builder name (optionally `.exe`) as a
/// whole word bounded by start/end, space or shell punctuation, or an R render call.
pub fn runs_builder(command: &str) -> bool {
    let lower = command.to_ascii_lowercase();
    if R_BUILDERS.iter().any(|call| lower.contains(call)) {
        return true;
    }
    let before_ok = |prefix: &str| {
        prefix.chars().next_back().is_none_or(|c| c.is_whitespace() || ";&|(\"'`".contains(c))
    };
    let after_ok = |rest: &str| {
        let rest = rest.strip_prefix(".exe").unwrap_or(rest);
        rest.chars().next().is_none_or(|c| c.is_whitespace() || ";&|)\"'`".contains(c))
    };
    BUILDERS.iter().any(|name| {
        lower
            .match_indices(name)
            .any(|(at, _)| before_ok(&lower[..at]) && after_ok(&lower[at + name.len()..]))
    })
}

const fn is_token_delimiter(c: char) -> bool {
    c.is_whitespace()
        || matches!(c, '\'' | '"' | '`' | '=' | '(' | ')' | ',' | ';' | '|' | '&' | '<' | '>')
}

/// Ends of `run` (byte offsets) where a path token with a known extension can stop: the
/// text before ends in `.<ext>` with at least one char before the dot, and the next char
/// is not a word char or a dot.
fn token_end(run: &str, start: usize) -> Option<usize> {
    let lower = run.to_ascii_lowercase();
    let mut best = None;
    for (dot, _) in lower.match_indices('.') {
        if dot <= start {
            continue;
        }
        for ext in TOKEN_EXTENSIONS {
            let end = dot + 1 + ext.len();
            if lower.get(dot + 1..end).is_some_and(|got| got == ext)
                && lower[end..].chars().next().is_none_or(|c| !is_word(c) && c != '.')
            {
                best = best.max(Some(end));
                break;
            }
        }
    }
    best
}

/// The path-like words of a command that end in a document or PDF extension.
pub fn path_tokens(command: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    for run in command.split(is_token_delimiter).filter(|run| !run.is_empty()) {
        let mut start = 0;
        while let Some(end) = token_end(run, start) {
            tokens.push(run[start..end].to_owned());
            start = end;
        }
    }
    tokens
}

/// A shell word that may be quoted: `"a b"`, `'a b'`, or up to the next stop char.
fn shell_word(text: &str, stop: impl Fn(char) -> bool) -> Option<(&str, &str)> {
    for quote in ['"', '\''] {
        if let Some(rest) = text.strip_prefix(quote) {
            let close = rest.find(quote)?;
            if close == 0 {
                return None;
            }
            return Some((&rest[..close], &rest[close + 1..]));
        }
    }
    let end = text.find(stop).unwrap_or(text.len());
    (end > 0).then(|| (&text[..end], &text[end..]))
}

/// The folder of a leading `cd <dir> &&` or `cd <dir>;`, the way agents build in a subfolder.
pub fn leading_cd(command: &str) -> Option<&str> {
    let rest = command.trim_start().strip_prefix("cd")?;
    let trimmed = rest.trim_start();
    if trimmed.len() == rest.len() {
        return None;
    }
    let (dir, after) = shell_word(trimmed, |c| c.is_whitespace() || c == ';' || c == '&')?;
    let after = after.trim_start();
    (after.starts_with("&&") || after.starts_with(';')).then_some(dir)
}

/// Values of `-outdir` / `--output-directory` style flags, in order.
pub fn out_dirs(command: &str) -> Vec<&str> {
    let mut dirs = Vec::new();
    let lower = command.to_ascii_lowercase();
    let mut at = 0;
    while at < command.len() {
        let Some(found) = lower[at..].find('-').map(|offset| at + offset) else { break };
        at = found + 1;
        if !command[..found].chars().next_back().is_none_or(char::is_whitespace) {
            continue;
        }
        let dashes = if lower[found..].starts_with("--") { 2 } else { 1 };
        let name_at = found + dashes;
        let Some(flag) = OUT_DIR_FLAGS.iter().find(|flag| lower[name_at..].starts_with(**flag))
        else {
            continue;
        };
        let after_flag = &command[name_at + flag.len()..];
        let value = after_flag.trim_start_matches(|c: char| c == '=' || c.is_whitespace());
        if value.len() == after_flag.len() {
            continue;
        }
        if let Some((dir, _)) = shell_word(value, char::is_whitespace) {
            dirs.push(dir);
            at = command.len() - value.len() + dir.len();
        }
    }
    dirs
}

fn extension_of(path: &Path) -> String {
    path.extension().map(|ext| ext.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// The PDF a build command made, or `None`. Pure apart from `files`.
pub fn built_pdf(command: &str, cwd: &Path, now: SystemTime, files: &dyn Files) -> Option<PathBuf> {
    if !runs_builder(command) {
        return None;
    }
    let base =
        leading_cd(command).map_or_else(|| cwd.to_path_buf(), |dir| resolve(cwd, Path::new(dir)));
    let at = |raw: &str| resolve(&base, Path::new(raw));
    let outs: Vec<PathBuf> = out_dirs(command).into_iter().map(at).collect();
    let mut candidates: Vec<PathBuf> = Vec::new();
    let add = |candidates: &mut Vec<PathBuf>, path: PathBuf| {
        if !candidates.contains(&path) {
            candidates.push(path);
        }
    };
    for raw in path_tokens(command) {
        let token = at(raw.strip_prefix("./").unwrap_or(&raw));
        let ext = extension_of(&token);
        if ext == "pdf" {
            add(&mut candidates, token);
        } else if SOURCE_EXTENSIONS.contains(&ext.as_str()) {
            let pdf = format!("{}.pdf", token.file_stem().unwrap_or_default().to_string_lossy());
            add(&mut candidates, token.parent().unwrap_or(Path::new("")).join(&pdf));
            for dir in &outs {
                add(&mut candidates, dir.join(&pdf));
            }
        }
    }
    if candidates.is_empty() {
        for dir in std::iter::once(base.clone()).chain(outs.iter().cloned()) {
            for name in files.list(&dir) {
                if name.to_lowercase().ends_with(".pdf") {
                    add(&mut candidates, dir.join(name));
                }
            }
        }
    }
    let mut best = None;
    let mut best_time = now.checked_sub(BUILD_WINDOW).unwrap_or(SystemTime::UNIX_EPOCH);
    for path in candidates {
        if let Some(time) = files.mtime(&path)
            && time >= best_time
        {
            best_time = time;
            best = Some(path);
        }
    }
    best
}

/// The file to show for one PostToolUse event, or `None`.
pub fn file_to_open(
    input: &Value,
    process_cwd: &Path,
    now: SystemTime,
    files: &dyn Files,
    excluded: &Excluded,
) -> Option<PathBuf> {
    let tool = input.get("tool_name").and_then(Value::as_str)?;
    let args = input.get("tool_input").cloned().unwrap_or(Value::Null);
    let cwd = input
        .get("cwd")
        .and_then(Value::as_str)
        .filter(|cwd| !cwd.is_empty())
        .map_or_else(|| process_cwd.to_path_buf(), PathBuf::from);
    let path = match tool {
        "Write" | "Edit" | "MultiEdit" => args
            .get("file_path")
            .and_then(Value::as_str)
            .filter(|path| !path.is_empty())
            .map(|path| resolve(&cwd, Path::new(path)))?,
        "Bash" => built_pdf(args.get("command").and_then(Value::as_str)?, &cwd, now, files)?,
        _ => return None,
    };
    (!is_agent_bookkeeping(&path, excluded)).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct FakeFiles {
        times: HashMap<PathBuf, SystemTime>,
        dirs: HashMap<PathBuf, Vec<String>>,
    }

    impl Files for FakeFiles {
        fn mtime(&self, path: &Path) -> Option<SystemTime> {
            self.times.get(path).copied()
        }
        fn list(&self, dir: &Path) -> Vec<String> {
            self.dirs.get(dir).cloned().unwrap_or_default()
        }
    }

    fn now() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000)
    }

    fn ago(secs: u64) -> SystemTime {
        now() - Duration::from_secs(secs)
    }

    fn root() -> PathBuf {
        if cfg!(windows) { PathBuf::from(r"C:\work\paper") } else { PathBuf::from("/work/paper") }
    }

    fn files(entries: &[(&str, u64)]) -> FakeFiles {
        let mut times = HashMap::new();
        let mut dirs: HashMap<PathBuf, Vec<String>> = HashMap::new();
        for (rel, age) in entries {
            let path = resolve(&root(), Path::new(rel));
            dirs.entry(path.parent().unwrap().to_path_buf())
                .or_default()
                .push(path.file_name().unwrap().to_string_lossy().into_owned());
            times.insert(path, ago(*age));
        }
        FakeFiles { times, dirs }
    }

    fn none() -> Excluded {
        Excluded { roots: vec![] }
    }

    #[test]
    fn builder_detection_needs_a_whole_command_word() {
        assert!(runs_builder("latexmk -pdf main.tex"));
        assert!(runs_builder("cd paper && LATEXMK.exe main.tex"));
        assert!(runs_builder("Rscript -e \"rmarkdown::render('a.Rmd')\""));
        assert!(runs_builder("(typst compile a.typ)"));
        assert!(!runs_builder("cat mylatexmkrc"));
        assert!(!runs_builder("echo pandocs"));
    }

    #[test]
    fn path_tokens_follow_the_electron_pattern() {
        assert_eq!(path_tokens("latexmk -pdf ./main.tex"), vec!["./main.tex"]);
        assert_eq!(path_tokens("pandoc a.md -o out/a.pdf"), vec!["a.md", "out/a.pdf"]);
        assert_eq!(path_tokens("x a.tex.bak b.TEX"), vec!["b.TEX"]);
        assert_eq!(path_tokens("p --output=report.pdf"), vec!["report.pdf"]);
        assert_eq!(path_tokens("q a.markdown,b.rmd"), vec!["a.markdown", "b.rmd"]);
    }

    #[test]
    fn leading_cd_and_out_dirs_are_read() {
        assert_eq!(leading_cd("cd paper && latexmk"), Some("paper"));
        assert_eq!(leading_cd("  cd \"my paper\"; latexmk"), Some("my paper"));
        assert_eq!(leading_cd("cd paper"), None);
        assert_eq!(leading_cd("cdx paper && a"), None);
        assert_eq!(out_dirs("latexmk -outdir=build main.tex"), vec!["build"]);
        assert_eq!(
            out_dirs("x --output-directory 'out dir' -aux-directory=aux"),
            vec!["out dir", "aux"]
        );
        assert!(out_dirs("x a-outdir=build").is_empty());
    }

    #[test]
    fn named_source_maps_to_the_fresh_pdf_beside_it_or_in_outdir() {
        let fs = files(&[("main.pdf", 5), ("build/main.pdf", 2)]);
        let got = built_pdf("latexmk -outdir=build main.tex", &root(), now(), &fs);
        assert_eq!(got, Some(resolve(&root(), Path::new("build/main.pdf"))));
    }

    #[test]
    fn bare_build_picks_the_newest_pdf_in_the_folder_within_the_window() {
        let fs = files(&[("old.pdf", 3600), ("new.pdf", 30), ("notes.txt", 1)]);
        assert_eq!(
            built_pdf("latexmk", &root(), now(), &fs),
            Some(resolve(&root(), Path::new("new.pdf")))
        );
        let stale = files(&[("old.pdf", 3600)]);
        assert_eq!(built_pdf("latexmk", &root(), now(), &stale), None);
    }

    #[test]
    fn leading_cd_moves_the_base_folder() {
        let fs = files(&[("sub/a.pdf", 1)]);
        assert_eq!(
            built_pdf("cd sub && typst compile a.typ", &root(), now(), &fs),
            Some(resolve(&root(), Path::new("sub/a.pdf")))
        );
    }

    #[test]
    fn write_tools_open_their_file_and_bookkeeping_is_skipped() {
        let fs = files(&[]);
        let input = serde_json::json!({
            "tool_name": "Write",
            "tool_input": { "file_path": "notes/summary.md" },
            "cwd": root().to_string_lossy(),
        });
        assert_eq!(
            file_to_open(&input, Path::new("."), now(), &fs, &none()),
            Some(resolve(&root(), Path::new("notes/summary.md")))
        );
        let excluded = Excluded { roots: vec![root().join("notes")] };
        assert_eq!(file_to_open(&input, Path::new("."), now(), &fs, &excluded), None);
        let git = serde_json::json!({
            "tool_name": "Edit",
            "tool_input": { "file_path": "repo/.git/COMMIT_EDITMSG" },
            "cwd": root().to_string_lossy(),
        });
        assert_eq!(file_to_open(&git, Path::new("."), now(), &fs, &none()), None);
        let read =
            serde_json::json!({ "tool_name": "Read", "tool_input": { "file_path": "a.md" } });
        assert_eq!(file_to_open(&read, Path::new("."), now(), &fs, &none()), None);
    }

    #[test]
    fn resolve_folds_dots_and_keeps_absolute_paths() {
        assert_eq!(resolve(&root(), Path::new("a/../b/./c.md")), root().join("b").join("c.md"));
        let absolute = if cfg!(windows) { r"D:\x\y.md" } else { "/x/y.md" };
        assert_eq!(resolve(&root(), Path::new(absolute)), PathBuf::from(absolute));
    }
}
