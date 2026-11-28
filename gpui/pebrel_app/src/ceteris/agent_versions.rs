//! Installed and latest versions of the built-in agent CLIs and the command
//! that updates each one the way it was installed (`agent-updates`), ported
//! from Electron `M:agent-versions.ts`.
//!
//! - Only the fixed [`SPECS`] table: the UI passes an agent id, the update
//!   command is derived here, so no caller can make Ceteris run an arbitrary
//!   command.
//! - The command follows where the first copy on PATH (the one that runs)
//!   lives: Homebrew, WinGet, scoop, pipx, uv, bun, pnpm, npm; else the
//!   agent's own update subcommand; else none. Updating a bun install with
//!   npm would leave two copies.
//! - The registry is asked only for installed agents (npm or PyPI JSON).
//!
//! Blocking I/O (PATH scan, `--version`, HTTP); call from the background
//! executor. Never runs an update itself: updates run in a visible terminal
//! tab (`gpui_shell/ceteris/agent_updates.rs`).

use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Registry {
    Npm(&'static str),
    Pypi(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Spec {
    /// Ceteris template id (Electron `BUILTIN_TEMPLATES`).
    pub id: &'static str,
    pub name: &'static str,
    /// Command on PATH.
    pub command: &'static str,
    pub registry: Option<Registry>,
    pub self_update: Option<&'static [&'static str]>,
}

const fn spec(
    id: &'static str,
    name: &'static str,
    command: &'static str,
    registry: Option<Registry>,
    self_update: Option<&'static [&'static str]>,
) -> Spec {
    Spec { id, name, command, registry, self_update }
}

use Registry::{Npm, Pypi};

pub(crate) const SPECS: &[Spec] = &[
    spec(
        "claude-code",
        "Claude Code",
        "claude",
        Some(Npm("@anthropic-ai/claude-code")),
        Some(&["claude", "update"]),
    ),
    spec("codex", "Codex", "codex", Some(Npm("@openai/codex")), None),
    spec(
        "opencode",
        "OpenCode",
        "opencode",
        Some(Npm("opencode-ai")),
        Some(&["opencode", "upgrade"]),
    ),
    spec("gemini-cli", "Gemini CLI", "gemini", Some(Npm("@google/gemini-cli")), None),
    spec("github-copilot", "GitHub Copilot", "copilot", Some(Npm("@github/copilot")), None),
    spec("cursor", "Cursor", "agent", None, Some(&["agent", "update"])),
    spec("aider", "Aider", "aider", Some(Pypi("aider-chat")), Some(&["aider", "--upgrade"])),
    spec("pi", "Pi", "pi", Some(Npm("@mariozechner/pi-coding-agent")), None),
    spec(
        "omp",
        "Oh My Pi",
        "omp",
        Some(Npm("@oh-my-pi/pi-coding-agent")),
        Some(&["omp", "update"]),
    ),
    spec("qwen-code", "Qwen Code", "qwen", Some(Npm("@qwen-code/qwen-code")), None),
    spec("amp", "Amp", "amp", Some(Npm("@sourcegraph/amp")), None),
    spec("crush", "Crush", "crush", Some(Npm("@charmland/crush")), None),
    spec("kimi", "Kimi", "kimi", Some(Pypi("kimi-cli")), None),
    spec("goose", "Goose", "goose", None, None),
    spec("droid", "Droid", "droid", Some(Npm("@factory/cli")), None),
    spec("kiro", "Kiro", "kiro-cli", None, Some(&["kiro-cli", "update"])),
    spec("cline", "Cline", "cline", Some(Npm("cline")), None),
    spec("auggie", "Auggie", "auggie", Some(Npm("@augmentcode/auggie")), None),
    spec("kilo", "Kilo", "kilo", Some(Npm("@kilocode/cli")), None),
    spec("codebuddy", "CodeBuddy", "codebuddy", Some(Npm("@tencent-ai/codebuddy-code")), None),
    spec("qoder", "Qoder", "qodercli", Some(Npm("@qoder-ai/qodercli")), None),
    spec("letta", "Letta", "letta", Some(Npm("@letta-ai/letta-code")), None),
];

pub(crate) fn find_spec(id: &str) -> Option<&'static Spec> {
    SPECS.iter().find(|spec| spec.id == id)
}

/// The words that update an agent; `method` names the installer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UpgradePlan {
    pub method: &'static str,
    pub words: Vec<String>,
}

impl UpgradePlan {
    pub(crate) fn line(&self) -> String {
        self.words.join(" ")
    }
}

fn plan(method: &'static str, words: &[&str]) -> Option<UpgradePlan> {
    Some(UpgradePlan { method, words: words.iter().map(|w| (*w).to_owned()).collect() })
}

/// Read only file probes, faked in tests.
pub(crate) trait Probe {
    fn exists(&self, path: &Path) -> bool;
    fn read_text(&self, path: &Path) -> Option<String>;
}

fn capture<'a>(haystack: &'a str, before: &str, stop: &[char]) -> Option<&'a str> {
    let lower = haystack.to_lowercase();
    let at = lower.find(&before.to_lowercase())? + before.len();
    let rest = &haystack[at..];
    let end = rest.find(stop).unwrap_or(rest.len());
    (end > 0).then(|| &rest[..end])
}

/// The update command for the copy at `exe` (real path `real` after links).
pub(crate) fn plan_upgrade(
    spec: &Spec,
    exe: &Path,
    real: &Path,
    probe: &dyn Probe,
) -> Option<UpgradePlan> {
    let p = real.to_string_lossy().replace('\\', "/");
    if let Some(name) = capture(&p, "/Cellar/", &['/']) {
        return plan("brew", &["brew", "upgrade", name]);
    }
    if let Some(name) = capture(&p, "/Caskroom/", &['/']) {
        return plan("brew", &["brew", "upgrade", "--cask", name]);
    }
    if let Some(id) = capture(&p, "/WinGet/Packages/", &['/', '_']) {
        return plan("winget", &["winget", "upgrade", "--id", id, "--exact"]);
    }
    if let Some(app) = scoop_app(&p, exe, probe) {
        return plan("scoop", &["scoop", "update", &app]);
    }
    if let Some(name) = capture(&p, "/pipx/venvs/", &['/']) {
        return plan("pipx", &["pipx", "upgrade", name]);
    }
    if let Some(name) = capture(&p, "/uv/tools/", &['/']) {
        return plan("uv", &["uv", "tool", "upgrade", name]);
    }
    if let Some(Registry::Npm(package)) = spec.registry {
        let latest = format!("{package}@latest");
        let lower = p.to_lowercase();
        if lower.contains("/.bun/") {
            return plan("bun", &["bun", "add", "-g", &latest]);
        }
        if lower.contains("/pnpm/") {
            return plan("pnpm", &["pnpm", "add", "-g", &latest]);
        }
        let dir = exe.parent().unwrap_or(Path::new(""));
        let npm = lower.contains(&format!("/node_modules/{}/", package.to_lowercase()))
            || probe.exists(&dir.join("node_modules").join(package).join("package.json"))
            || probe.exists(
                &dir.join("..").join("lib").join("node_modules").join(package).join("package.json"),
            );
        if npm {
            return plan("npm", &["npm", "install", "-g", &latest]);
        }
    }
    spec.self_update.and_then(|words| plan("self", words))
}

/// scoop's `shims\codex.exe` is no link; `codex.shim` beside it names the app.
fn scoop_app(real: &str, exe: &Path, probe: &dyn Probe) -> Option<String> {
    if let Some(app) = capture(real, "/scoop/apps/", &['/']) {
        return Some(app.to_owned());
    }
    if !real.to_lowercase().contains("/scoop/shims/") {
        return None;
    }
    let text = probe.read_text(&exe.with_extension("shim"))?.replace('\\', "/");
    capture(&text, "/scoop/apps/", &['/']).map(str::to_owned)
}

/// First `x.y` or `x.y.z` in `--version` output ("2.1.3 (Claude Code)").
pub(crate) fn parse_version(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut start = 0;
    while start < bytes.len() {
        if bytes[start].is_ascii_digit() && (start == 0 || !bytes[start - 1].is_ascii_digit()) {
            let rest = &text[start..];
            let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(rest.len());
            let parts: Vec<&str> =
                rest[..end].split('.').filter(|part| !part.is_empty()).take(3).collect();
            if parts.len() >= 2 {
                return Some(parts.join("."));
            }
        }
        start += 1;
    }
    None
}

/// Numeric, part by part; missing parts count as 0.
pub(crate) fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let parts = |v: &str| -> Vec<u64> { v.split('.').map(|p| p.parse().unwrap_or(0)).collect() };
    let (a, b) = (parts(a), parts(b));
    (0..a.len().max(b.len()))
        .map(|i| a.get(i).unwrap_or(&0).cmp(b.get(i).unwrap_or(&0)))
        .find(|order| order.is_ne())
        .unwrap_or(std::cmp::Ordering::Equal)
}

pub(crate) fn registry_url(registry: Registry) -> String {
    match registry {
        Registry::Npm(name) => format!("https://registry.npmjs.org/{name}/latest"),
        Registry::Pypi(name) => format!("https://pypi.org/pypi/{name}/json"),
    }
}

/// npm: `{ version }`; PyPI: `{ info: { version } }`.
pub(crate) fn read_registry_version(
    registry: Registry,
    body: &serde_json::Value,
) -> Option<String> {
    let raw = match registry {
        Registry::Npm(_) => body.get("version"),
        Registry::Pypi(_) => body.get("info").and_then(|info| info.get("version")),
    };
    parse_version(raw?.as_str()?)
}

/// Every hit of `command` on `path_var`, in PATH order, one per folder.
/// With `pathext` (Windows) only names with those extensions count, which
/// skips the extensionless sh script npm puts next to its `.cmd`.
pub(crate) fn find_on_path(command: &str, path_var: &str, pathext: Option<&str>) -> Vec<PathBuf> {
    let names: Vec<String> = match pathext {
        Some(exts) => exts
            .split(';')
            .filter(|e| !e.is_empty())
            .map(|e| format!("{command}{}", e.to_lowercase()))
            .collect(),
        None => vec![command.to_owned()],
    };
    let mut seen = std::collections::HashSet::new();
    let mut hits = Vec::new();
    for dir in std::env::split_paths(path_var) {
        if dir.as_os_str().is_empty() || !seen.insert(dir.to_string_lossy().to_lowercase()) {
            continue;
        }
        if let Some(hit) = names.iter().map(|name| dir.join(name)).find(|path| path.is_file()) {
            hits.push(hit);
        }
    }
    hits
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    Missing,
    /// Installed, newest version unknown.
    Installed,
    Current,
    Outdated,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AgentVersion {
    pub id: &'static str,
    pub status: Status,
    pub installed: Option<String>,
    pub latest: Option<String>,
    pub path: Option<PathBuf>,
    pub other_copies: Vec<PathBuf>,
    pub plan: Option<UpgradePlan>,
}

pub(crate) fn status(found: bool, installed: Option<&str>, latest: Option<&str>) -> Status {
    match (found, installed, latest) {
        (false, _, _) => Status::Missing,
        (true, Some(i), Some(l)) if compare_versions(i, l).is_lt() => Status::Outdated,
        (true, Some(_), Some(_)) => Status::Current,
        _ => Status::Installed,
    }
}

/// The real system: environment PATH, files, `--version` and HTTP.
pub(crate) struct System;

impl Probe for System {
    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }
    fn read_text(&self, path: &Path) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }
}

const VERSION_TIMEOUT: Duration = Duration::from_secs(10);

impl System {
    /// `<exe> --version` through `cmd /c`, since npm installs `.cmd` wrappers.
    ///
    /// # Errors
    /// The process cannot start, fails, or prints nothing within 10 s.
    pub(crate) fn run_version(exe: &Path) -> Result<String, String> {
        let mut command = std::process::Command::new("cmd");
        command.arg("/d").arg("/c").arg(exe).arg("--version");
        command.stdin(std::process::Stdio::null());
        crate::platform::process::hidden_command(&mut command);
        let mut child = command
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| format!("{} --version could not start: {e}", exe.display()))?;
        let started = std::time::Instant::now();
        loop {
            if child.try_wait().map_err(|e| format!("{} --version: {e}", exe.display()))?.is_some()
            {
                break;
            }
            if started.elapsed() > VERSION_TIMEOUT {
                let _ = child.kill();
                return Err(format!("{} --version did not answer within 10 s", exe.display()));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let out =
            child.wait_with_output().map_err(|e| format!("{} --version: {e}", exe.display()))?;
        Ok(format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ))
    }

    /// # Errors
    /// Network failure, a non-success status or a reply that is not JSON.
    pub(crate) fn fetch_json(url: &str) -> Result<serde_json::Value, String> {
        let agent = ureq::config::Config::builder()
            .timeout_global(Some(Duration::from_secs(8)))
            .build()
            .new_agent();
        agent
            .get(url)
            .header("User-Agent", "Ceteris-agent-check")
            .call()
            .map_err(|e| {
                format!("agent version check {url} failed: {e}; check the network or the proxy")
            })?
            .body_mut()
            .with_config()
            .limit(4 * 1024 * 1024)
            .read_json()
            .map_err(|e| format!("agent version check {url}: reply is not JSON: {e}"))
    }

    fn path_hits(command: &str) -> Vec<PathBuf> {
        let path = std::env::var("PATH").unwrap_or_default();
        let pathext = std::env::var("PATHEXT").ok();
        find_on_path(command, &path, pathext.as_deref())
    }

    /// Which built-in agents are on PATH (PATH scan only, fast).
    pub(crate) fn installed() -> Vec<(&'static str, bool)> {
        SPECS.iter().map(|spec| (spec.id, !Self::path_hits(spec.command).is_empty())).collect()
    }

    /// Full check of one agent; the registry is asked only when installed.
    /// Failures degrade to [`Status::Installed`] and are logged.
    pub(crate) fn check(spec: &Spec) -> AgentVersion {
        let mut hits = Self::path_hits(spec.command).into_iter();
        let Some(first) = hits.next() else {
            return AgentVersion {
                id: spec.id,
                status: Status::Missing,
                installed: None,
                latest: None,
                path: None,
                other_copies: Vec::new(),
                plan: None,
            };
        };
        let installed = Self::run_version(&first)
            .map_err(|error| log::warn!("agent_versions: {error}"))
            .ok()
            .and_then(|out| parse_version(&out));
        let latest = spec.registry.and_then(|registry| {
            Self::fetch_json(&registry_url(registry))
                .map_err(|error| log::warn!("agent_versions: {error}"))
                .ok()
                .and_then(|body| read_registry_version(registry, &body))
        });
        let real = std::fs::canonicalize(&first).unwrap_or_else(|_| first.clone());
        AgentVersion {
            id: spec.id,
            status: status(true, installed.as_deref(), latest.as_deref()),
            plan: plan_upgrade(spec, &first, &real, &System),
            installed,
            latest,
            path: Some(first),
            other_copies: hits.collect(),
        }
    }
}

#[cfg(test)]
#[path = "agent_versions_tests.rs"]
mod tests;
