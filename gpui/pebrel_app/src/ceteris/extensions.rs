//! The agent extensions Ceteris Next ships, and how they get set up (Ceteris ADR-033,
//! ADR-041): the `ceteris-next-tabs` Claude Code plugin in the bundled marketplace, and
//! the same tools for Codex as an `[mcp_servers.ceteris-next-tabs]` table in its
//! config.toml.
//!
//! Key design:
//! - Three kinds of work hide behind the setup card's ticks. The Codex table is written
//!   here, atomically, keeping the rest of config.toml byte for byte. Everything that
//!   changes Claude Code's own files (adding the marketplace, installing the plugin) is one
//!   PowerShell line typed into a new terminal without Enter, so the user reads it and the
//!   Enter is the consent.
//! - Names differ from the Electron build (`ceteris-tabs@ceteris`,
//!   `[mcp_servers.ceteris-tabs]`), so both builds' extensions live on one machine.
//! - The agents' homes follow `CLAUDE_CONFIG_DIR` and `CODEX_HOME` like the agents do, so
//!   tests and sandboxed runs never touch the real `~/.claude` or `~/.codex`.
//! - Paths are written as TOML literal strings ('...'), the form Codex writes itself, so
//!   backslashes need no escaping; a path holding a quote or line break is refused.
//!
//! Do not run `claude` or any other tool from here, and never press Enter for the user.
//! Do not parse TOML in full: only this server's table headers are recognised.

use std::path::{Path, PathBuf};

/// The plugin's id in Claude Code's registry: `<plugin>@<marketplace>`.
pub(crate) const PLUGIN_ID: &str = "ceteris-next-tabs@ceteris-next";
pub(crate) const MARKETPLACE: &str = "ceteris-next";
/// The Codex MCP server table name; Codex shows tools as `ceteris-next-tabs/<tool>`.
pub(crate) const CODEX_SERVER: &str = "ceteris-next-tabs";
/// Variables Codex must hand the server; it forwards only the names listed here.
pub(crate) const CODEX_FORWARDED_ENV: [&str; 3] =
    ["CETERIS_PANE_ID", "CETERIS_RUNTIME_ENDPOINT", "CETERIS_RUNTIME_PORT_FILE"];
const MCP_NAME: &str = "ceteris-mcp";
const MARKETPLACE_MANIFEST: &str = ".claude-plugin/marketplace.json";

/// One tick of the setup card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SetupItem {
    /// The ceteris-next-tabs plugin for Claude Code (terminal line).
    ClaudeTabs,
    /// The ceteris-next-tabs server for Codex (config.toml, written by Ceteris).
    CodexTabs,
}

pub(crate) const SETUP_ITEMS: [SetupItem; 2] = [SetupItem::ClaudeTabs, SetupItem::CodexTabs];

/// Claude Code's config folder: `CLAUDE_CONFIG_DIR`, else `~/.claude`.
pub(crate) fn claude_home() -> Option<PathBuf> {
    match std::env::var_os("CLAUDE_CONFIG_DIR").filter(|dir| !dir.is_empty()) {
        Some(dir) => Some(PathBuf::from(dir)),
        None => Some(crate::platform::dirs::home_dir()?.join(".claude")),
    }
}

/// Codex's home: `CODEX_HOME`, else `~/.codex`.
pub(crate) fn codex_home() -> Option<PathBuf> {
    match std::env::var_os("CODEX_HOME").filter(|dir| !dir.is_empty()) {
        Some(dir) => Some(PathBuf::from(dir)),
        None => Some(crate::platform::dirs::home_dir()?.join(".codex")),
    }
}

/// Items ticked in advance: those of the agents this machine has run.
pub(crate) fn preselected(claude_home: Option<&Path>, codex_home: Option<&Path>) -> Vec<SetupItem> {
    let mut items = Vec::new();
    if claude_home.is_some_and(Path::is_dir) {
        items.push(SetupItem::ClaudeTabs);
    }
    if codex_home.is_some_and(Path::is_dir) {
        items.push(SetupItem::CodexTabs);
    }
    items
}

/// The bundled marketplace folder: `extensions` next to the executable in an install (in
/// `Contents/Resources` of a Mac app, where codesign wants data files), or the source tree's `gpui/extensions` in a development build run from the cargo target.
///
/// # Errors
/// Neither folder holds the marketplace manifest: the install is incomplete.
pub(crate) fn marketplace_dir() -> Result<PathBuf, String> {
    let exe = std::env::current_exe()
        .map_err(|error| format!("Cannot find the Ceteris executable ({error})"))?;
    let installed = exe.parent().map(installed_extensions);
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("extensions");
    marketplace_dir_from(installed.as_deref(), &source)
}

fn installed_extensions(exe_dir: &Path) -> PathBuf {
    if exe_dir.ends_with("Contents/MacOS") {
        exe_dir.with_file_name("Resources").join("extensions")
    } else {
        exe_dir.join("extensions")
    }
}

fn marketplace_dir_from(installed: Option<&Path>, source: &Path) -> Result<PathBuf, String> {
    for dir in installed.into_iter().chain([source]) {
        if dir.join(MARKETPLACE_MANIFEST).is_file() {
            return Ok(dir.to_path_buf());
        }
    }
    Err(format!(
        "The Claude Code plugin folder is missing: no {MARKETPLACE_MANIFEST} in {} or {}. \
         Reinstall Ceteris.",
        installed.map_or_else(|| "(no install folder)".into(), |dir| dir.display().to_string()),
        source.display()
    ))
}

/// The `ceteris-mcp` program (`.exe` on Windows) next to the running executable.
///
/// # Errors
/// It is not there: the install is incomplete, or a development build did not build the
/// `ceteris_mcp` crate.
pub(crate) fn mcp_exe() -> Result<PathBuf, String> {
    let exe = std::env::current_exe()
        .map_err(|error| format!("Cannot find the Ceteris executable ({error})"))?;
    let path = exe.with_file_name(format!("{MCP_NAME}{}", std::env::consts::EXE_SUFFIX));
    if path.is_file() {
        Ok(path)
    } else {
        Err(format!(
            "{} is missing. Reinstall Ceteris (or, in a development build, run \
             `cargo build -p ceteris_mcp`).",
            path.display()
        ))
    }
}

/// Whether Claude Code's plugin registry text lists the plugin. Version 2 of
/// `plugins/installed_plugins.json` maps each id to a list of installs (one per scope);
/// version 1 mapped it to one object. Anything unreadable counts as not installed.
pub(crate) fn plugin_listed(registry: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(registry) else { return false };
    match value.pointer("/plugins").and_then(|plugins| plugins.get(PLUGIN_ID)) {
        Some(serde_json::Value::Array(installs)) => !installs.is_empty(),
        Some(serde_json::Value::Object(_)) => true,
        _ => false,
    }
}

/// Whether Claude Code at `claude_home` has the plugin installed.
pub(crate) fn plugin_installed(claude_home: &Path) -> bool {
    std::fs::read_to_string(claude_home.join("plugins").join("installed_plugins.json"))
        .is_ok_and(|registry| plugin_listed(&registry))
}

/// A single-quoted string for the shell the line is typed into: PowerShell on Windows, the
/// user's own shell (zsh, bash or fish) elsewhere.
fn shell_quote(text: &str, powershell: bool) -> String {
    format!("'{}'", text.replace('\'', if powershell { "''" } else { r"'\''" }))
}

/// The one line that adds the marketplace and installs the plugin. Typed into a
/// new terminal, never run by Ceteris.
pub(crate) fn claude_install_line(marketplace_dir: &Path) -> String {
    format!(
        "claude plugin marketplace add {}; claude plugin install {PLUGIN_ID}",
        shell_quote(&marketplace_dir.display().to_string(), cfg!(windows))
    )
}

/// The line that brings an installed plugin up to the version this Ceteris ships. Claude
/// Code keeps its own copy, so an app update changes nothing until this runs.
pub(crate) fn claude_update_line() -> String {
    format!("claude plugin marketplace update {MARKETPLACE}; claude plugin update {PLUGIN_ID}")
}

fn toml_literal(value: &str) -> Result<String, String> {
    if value.contains('\'') || value.contains(['\r', '\n']) {
        return Err(format!(
            "Cannot write \"{value}\" into Codex's config.toml: a path with a quote or a line \
             break has no literal TOML form. Move Ceteris to a plain path, or add the entry by \
             hand."
        ));
    }
    Ok(format!("'{value}'"))
}

/// The TOML table for the server, ending with one newline.
///
/// # Errors
/// The executable path cannot be a TOML literal string.
pub(crate) fn codex_block(mcp_exe: &Path) -> Result<String, String> {
    let env = CODEX_FORWARDED_ENV.map(|name| format!("\"{name}\"")).join(", ");
    Ok(format!(
        "[mcp_servers.{CODEX_SERVER}]\ncommand = {}\nargs = []\nenv_vars = [{env}]\n",
        toml_literal(&mcp_exe.display().to_string())?
    ))
}

/// Whether a line is a table header of this server (`[mcp_servers.ceteris-next-tabs]`,
/// `[mcp_servers."ceteris-next-tabs".env]`, ...).
fn is_own_header(line: &str) -> bool {
    let Some(rest) = line.trim_start().strip_prefix('[') else { return false };
    if rest.starts_with('[') {
        return false;
    }
    let Some(end) = rest.find(']') else { return false };
    let name: String = rest[..end].chars().filter(|c| !c.is_whitespace() && *c != '"').collect();
    let own = format!("mcp_servers.{CODEX_SERVER}");
    name == own || name.starts_with(&format!("{own}."))
}

fn is_any_header(line: &str) -> bool {
    line.trim_start().starts_with('[')
}

pub(crate) fn has_codex_block(toml: &str) -> bool {
    toml.lines().any(is_own_header)
}

/// The file with this server's tables replaced by `block` at the end. Lines from one of
/// the server's headers up to the next table header are dropped; everything else stays.
pub(crate) fn upsert_codex_block(toml: &str, block: &str) -> String {
    let mut kept = Vec::new();
    let mut dropping = false;
    for line in toml.lines() {
        if is_own_header(line) {
            dropping = true;
            continue;
        }
        if dropping && is_any_header(line) {
            dropping = false;
        }
        if !dropping {
            kept.push(line);
        }
    }
    let head = kept.join("\n");
    let head = head.trim_end();
    if head.is_empty() { block.to_owned() } else { format!("{head}\n\n{block}") }
}

/// Codex's side, for the settings rows and the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CodexStatus {
    pub config_path: PathBuf,
    /// config.toml has a table for this server.
    pub configured: bool,
    /// The Codex home exists, so Codex has run on this machine.
    pub codex_installed: bool,
}

/// # Errors
/// config.toml exists but cannot be read.
pub(crate) fn codex_status(codex_home: &Path) -> Result<CodexStatus, String> {
    let config_path = codex_home.join("config.toml");
    let configured = match std::fs::read_to_string(&config_path) {
        Ok(toml) => has_codex_block(&toml),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => {
            return Err(format!("Cannot read {} ({error})", config_path.display()));
        },
    };
    Ok(CodexStatus { config_path, configured, codex_installed: codex_home.is_dir() })
}

/// Writes or rewrites the server's table in `<codex_home>/config.toml`, creating the
/// folder and file when Codex has not run yet. Rewritten on every call, because an update
/// of Ceteris can move the executable.
///
/// # Errors
/// The executable path cannot be written as TOML, or the file cannot be read or written.
pub(crate) fn install_codex_block(
    codex_home: &Path,
    mcp_exe: &Path,
) -> Result<CodexStatus, String> {
    let block = codex_block(mcp_exe)?;
    let config_path = codex_home.join("config.toml");
    let current = match std::fs::read_to_string(&config_path) {
        Ok(toml) => toml,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("Cannot read {} ({error})", config_path.display())),
    };
    std::fs::create_dir_all(codex_home)
        .map_err(|error| format!("Cannot create {} ({error})", codex_home.display()))?;
    crate::atomic_file::write(&config_path, upsert_codex_block(&current, &block).as_bytes())
        .map_err(|error| {
            format!("Cannot write {} ({error}); is it open elsewhere?", config_path.display())
        })?;
    log::info!(
        "ceteris extensions: wrote [mcp_servers.{CODEX_SERVER}] to {}",
        config_path.display()
    );
    codex_status(codex_home)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe() -> PathBuf {
        PathBuf::from(r"C:\Program Files\Ceteris\ceteris-mcp.exe")
    }

    #[test]
    fn installed_extensions_sit_in_resources_of_a_mac_app() {
        assert_eq!(
            installed_extensions(Path::new("/Applications/Ceteris Next.app/Contents/MacOS")),
            Path::new("/Applications/Ceteris Next.app/Contents/Resources/extensions")
        );
        assert_eq!(
            installed_extensions(Path::new("/opt/ceteris")),
            Path::new("/opt/ceteris/extensions")
        );
    }

    #[test]
    fn codex_block_lists_the_forwarded_env_and_refuses_quotes() {
        let block = codex_block(&exe()).unwrap();
        assert_eq!(
            block,
            "[mcp_servers.ceteris-next-tabs]\ncommand = 'C:\\Program Files\\Ceteris\\ceteris-mcp.exe'\n\
             args = []\nenv_vars = [\"CETERIS_PANE_ID\", \"CETERIS_RUNTIME_ENDPOINT\", \
             \"CETERIS_RUNTIME_PORT_FILE\"]\n"
        );
        assert!(codex_block(Path::new("C:/it's/ceteris-mcp.exe")).unwrap_err().contains("quote"));
    }

    #[test]
    fn upsert_replaces_only_this_servers_tables_and_keeps_the_electron_one() {
        let toml = "model = \"o3\"\n\n[mcp_servers.ceteris-tabs]\ncommand = 'old'\n\n\
                    [mcp_servers.\"ceteris-next-tabs\"]\ncommand = 'stale'\n\
                    [mcp_servers.ceteris-next-tabs.env]\nX = \"1\"\n\n[profiles.fast]\nmodel = \"x\"\n";
        let block = codex_block(&exe()).unwrap();
        let out = upsert_codex_block(toml, &block);
        assert!(out.contains("[mcp_servers.ceteris-tabs]\ncommand = 'old'"));
        assert!(out.contains("[profiles.fast]\nmodel = \"x\""));
        assert!(!out.contains("stale") && !out.contains("X = \"1\""));
        assert!(out.ends_with(&block));
        assert_eq!(out.matches("[mcp_servers.ceteris-next-tabs]").count(), 1);
        assert_eq!(upsert_codex_block("", &block), block);
        assert!(
            has_codex_block(&out)
                && !has_codex_block(toml.split("[mcp_servers.\"").next().unwrap())
        );
    }

    #[test]
    fn install_writes_into_a_temp_codex_home_and_reports_status() {
        let home = tempfile::tempdir().unwrap();
        let codex = home.path().join("codex");
        assert!(!codex_status(&codex).unwrap().configured);
        let status = install_codex_block(&codex, &exe()).unwrap();
        assert!(status.configured && status.codex_installed);
        std::fs::write(&status.config_path, "approval_policy = \"never\"\n").unwrap();
        install_codex_block(&codex, &exe()).unwrap();
        let written = std::fs::read_to_string(&status.config_path).unwrap();
        assert!(
            written.starts_with("approval_policy = \"never\"\n\n[mcp_servers.ceteris-next-tabs]")
        );
    }

    #[test]
    fn plugin_registry_versions_and_garbage() {
        assert!(plugin_listed(
            r#"{"version":2,"plugins":{"ceteris-next-tabs@ceteris-next":[{"scope":"user"}]}}"#
        ));
        assert!(plugin_listed(
            r#"{"plugins":{"ceteris-next-tabs@ceteris-next":{"version":"0.5.0"}}}"#
        ));
        assert!(!plugin_listed(r#"{"plugins":{"ceteris-tabs@ceteris":[{}]}}"#));
        assert!(!plugin_listed(r#"{"plugins":{"ceteris-next-tabs@ceteris-next":[]}}"#));
        assert!(!plugin_listed("not json"));
    }

    #[test]
    fn quotes_in_a_folder_follow_the_shell() {
        assert_eq!(shell_quote("/Bob's apps", true), "'/Bob''s apps'");
        assert_eq!(shell_quote("/Bob's apps", false), r"'/Bob'\''s apps'");
    }

    #[cfg(windows)]
    #[test]
    fn install_line_quotes_the_folder_for_powershell() {
        let line = claude_install_line(Path::new(r"C:\Bob's apps\Ceteris\extensions"));
        assert_eq!(
            line,
            "claude plugin marketplace add 'C:\\Bob''s apps\\Ceteris\\extensions'; \
             claude plugin install ceteris-next-tabs@ceteris-next"
        );
        assert!(
            claude_update_line().ends_with("claude plugin update ceteris-next-tabs@ceteris-next")
        );
    }

    #[test]
    fn marketplace_is_found_installed_first_then_in_the_source_tree() {
        let root = tempfile::tempdir().unwrap();
        let installed = root.path().join("install").join("extensions");
        let source = root.path().join("src").join("extensions");
        assert!(
            marketplace_dir_from(Some(installed.as_path()), &source)
                .unwrap_err()
                .contains("Reinstall")
        );
        std::fs::create_dir_all(source.join(".claude-plugin")).unwrap();
        std::fs::write(source.join(MARKETPLACE_MANIFEST), "{}").unwrap();
        assert_eq!(marketplace_dir_from(Some(installed.as_path()), &source).unwrap(), source);
        std::fs::create_dir_all(installed.join(".claude-plugin")).unwrap();
        std::fs::write(installed.join(MARKETPLACE_MANIFEST), "{}").unwrap();
        assert_eq!(marketplace_dir_from(Some(installed.as_path()), &source).unwrap(), installed);
        // The repository's own folder is complete.
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("extensions");
        assert!(repo.join(MARKETPLACE_MANIFEST).is_file());
    }

    #[test]
    fn preselection_follows_the_agent_homes() {
        let root = tempfile::tempdir().unwrap();
        let claude = root.path().join("claude");
        let codex = root.path().join("codex");
        assert!(preselected(Some(&claude), Some(&codex)).is_empty());
        std::fs::create_dir_all(&codex).unwrap();
        assert_eq!(preselected(Some(&claude), Some(&codex)), [SetupItem::CodexTabs]);
        std::fs::create_dir_all(&claude).unwrap();
        assert_eq!(preselected(Some(&claude), Some(&codex)), SETUP_ITEMS);
    }
}
