//! Launch templates: the Shell, the built-in agent CLIs and the user's own
//! commands that the new tab page, the ghost tab and a folder's double click
//! start. Port of the Electron `src/main/templates-manager.ts` (ADR-034).
//!
//! Key design:
//! - Built-in ids and commands are the Electron ones, so `templates.json`,
//!   `template-usage.json` and a folder's `defaultTemplateId` keep meaning
//!   the same thing after an import.
//! - `templates.json` overrides built-ins by id (they are editable, never
//!   deletable) and adds custom templates; a missing file means built-ins only.
//! - Every template runs shell first: the tab opens the default shell in the
//!   folder and types the command, so the shell stays when the agent exits.
//! - "Installed" means the command resolves on PATH (plus the per user
//!   install folders Pebrel already probes for agents). Local folders list
//!   only installed agents; that check runs off the UI thread.
//!
//! Do not spawn processes here; the workspace opens the tab. Do not install
//! anything (red line: never install tools on the user's behalf).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::ai_agents::AgentKind;

pub(crate) const FILE_NAME: &str = "templates.json";
pub(crate) const SHELL_ID: &str = "shell";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Template {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub is_builtin: bool,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: std::collections::BTreeMap<String, String>,
    #[serde(default = "yes")]
    pub shell_first: bool,
    #[serde(default = "keep_shell")]
    pub post_exit_action: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

fn yes() -> bool {
    true
}

fn keep_shell() -> String {
    "keep_shell".into()
}

/// (id, name, emoji, command). Same order as the Electron new tab page.
const BUILTIN: &[(&str, &str, &str, &str)] = &[
    (SHELL_ID, "Shell", "🐚", ""),
    ("claude-code", "Claude Code", "🤖", "claude"),
    ("codex", "Codex", "⚡", "codex"),
    ("opencode", "OpenCode", "📦", "opencode"),
    ("gemini-cli", "Gemini CLI", "✨", "gemini"),
    ("github-copilot", "GitHub Copilot", "🐙", "copilot"),
    ("cursor", "Cursor", "🖱️", "agent"),
    ("aider", "Aider", "🛠️", "aider"),
    ("pi", "Pi", "🥧", "pi"),
    ("omp", "Oh My Pi", "🧩", "omp"),
    ("qwen-code", "Qwen Code", "☁️", "qwen"),
    ("amp", "Amp", "⚡", "amp"),
    ("crush", "Crush", "💘", "crush"),
    ("kimi", "Kimi CLI", "🌙", "kimi"),
    ("goose", "Goose", "🪿", "goose"),
    ("droid", "Droid", "🤖", "droid"),
    ("kiro", "Kiro CLI", "👻", "kiro-cli"),
    ("cline", "Cline", "🧱", "cline"),
    ("auggie", "Auggie", "🐶", "auggie"),
    ("kilo", "Kilo Code", "⚖️", "kilo"),
    ("codebuddy", "CodeBuddy", "🤝", "codebuddy"),
    ("qoder", "Qoder CLI", "🧭", "qodercli"),
    ("letta", "Letta Code", "🧠", "letta"),
    ("antigravity", "Antigravity CLI", "🚀", "agy"),
    (ADMIN_SHELL_ID, "Admin Shell", "🛡️", "powershell.exe"),
];

pub(crate) const ADMIN_SHELL_ID: &str = "admin-shell";

/// Opens an administrator shell in the tab's folder (Electron
/// `ADMIN_SHELL_SCRIPT`). Ceteris runs unelevated and Windows will not let it
/// host an elevated process, so Windows sudo in inline mode (Enabled = 3)
/// is the one way to get one inside the tab; without it the shell opens in
/// its own window after the usual UAC prompt.
const ADMIN_SHELL_SCRIPT: &str = r#"$dir = (Get-Location).Path
$shell = (Get-Command pwsh -ErrorAction SilentlyContinue).Source
if (-not $shell) { $shell = 'powershell.exe' }
$key = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Sudo'
$sudo = (Get-ItemProperty $key -ErrorAction SilentlyContinue).Enabled
if ($sudo -eq 3) { & sudo $shell -NoLogo; exit }
$enter = "Set-Location -LiteralPath '" + $dir.Replace("'", "''") + "'"
$encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($enter))
try {
  Start-Process $shell -Verb RunAs -ErrorAction Stop -ArgumentList '-NoExit', '-NoLogo', '-EncodedCommand', $encoded
  Write-Host 'Administrator window opened.'
} catch {
  Write-Host 'Administrator window was not opened.'
}"#;

/// The Admin Shell arguments: the script goes as `-EncodedCommand` (UTF-16LE
/// base64) so no layer between here and PowerShell can break its quotes.
fn admin_shell_args() -> Vec<String> {
    use base64::Engine as _;
    let bytes: Vec<u8> = ADMIN_SHELL_SCRIPT.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    ["-NoProfile", "-NoLogo", "-EncodedCommand"]
        .into_iter()
        .map(str::to_owned)
        .chain([encoded])
        .collect()
}

pub(crate) fn builtins() -> Vec<Template> {
    BUILTIN
        .iter()
        .map(|(id, name, icon, command)| Template {
            id: (*id).into(),
            name: (*name).into(),
            icon: (*icon).into(),
            is_builtin: true,
            command: (*command).into(),
            args: if *id == ADMIN_SHELL_ID { admin_shell_args() } else { Vec::new() },
            env: Default::default(),
            shell_first: true,
            post_exit_action: if *id == SHELL_ID { "close_session".into() } else { keep_shell() },
            hidden: false,
        })
        .collect()
}

impl Template {
    pub(crate) fn is_shell(&self) -> bool {
        self.command.trim().is_empty()
    }

    /// The agent Pebrel's runtime knows this template as, for its logo,
    /// installed check and hook state.
    pub(crate) fn agent_kind(&self) -> Option<AgentKind> {
        if self.is_shell() {
            return None;
        }
        AgentKind::parse(&self.command)
    }

    /// The line typed into the folder's shell, or `None` for a plain shell.
    /// Arguments with spaces or quotes are single quoted for PowerShell.
    pub(crate) fn command_line(&self) -> Option<String> {
        if self.is_shell() {
            return None;
        }
        let mut line = quote_arg(self.command.trim());
        for arg in &self.args {
            line.push(' ');
            line.push_str(&quote_arg(arg));
        }
        Some(line)
    }
}

fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && arg.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:=@\\".contains(c))
    {
        arg.to_owned()
    } else {
        format!("'{}'", arg.replace('\'', "''"))
    }
}

/// The template list in use: built-ins (with the user's edits) then custom.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Templates {
    pub templates: Vec<Template>,
    pub default_template_id: String,
}

impl Default for Templates {
    fn default() -> Self {
        Self { templates: builtins(), default_template_id: SHELL_ID.into() }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TemplatesFile {
    version: u32,
    #[serde(default)]
    default_template_id: Option<String>,
    #[serde(default)]
    templates: Vec<serde_json::Value>,
}

impl Templates {
    /// Merges an Electron `templates.json` over the built-ins.
    ///
    /// # Errors
    /// Text that is not a v1 templates file.
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let file: TemplatesFile =
            serde_json::from_str(text).map_err(|error| format!("not a templates file: {error}"))?;
        if file.version != 1 {
            return Err(format!("templates file version {} is not 1", file.version));
        }
        let mut list = builtins();
        for raw in file.templates {
            let Ok(mut template) = serde_json::from_value::<Template>(raw.clone()) else {
                log::warn!("ceteris templates: dropping unreadable template {raw}");
                continue;
            };
            match list.iter_mut().find(|t| t.id == template.id) {
                Some(builtin) => {
                    template.is_builtin = true;
                    *builtin = template;
                },
                None => {
                    template.is_builtin = false;
                    list.push(template);
                },
            }
        }
        let default_template_id = file
            .default_template_id
            .filter(|id| list.iter().any(|t| &t.id == id))
            .unwrap_or_else(|| SHELL_ID.into());
        Ok(Self { templates: list, default_template_id })
    }

    /// Loads `dir/templates.json`; a missing file gives the built-ins.
    ///
    /// # Errors
    /// An unreadable or invalid file, with its path.
    pub(crate) fn load(dir: &Path) -> Result<Self, String> {
        let path = dir.join(FILE_NAME);
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text).map_err(|error| format!("{}: {error}", path.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("cannot read {}: {error}", path.display())),
        }
    }

    pub(crate) fn get(&self, id: &str) -> Option<&Template> {
        self.templates.iter().find(|t| t.id == id)
    }

    /// Templates shown on the new tab page, in order, without hidden ones.
    pub(crate) fn visible(&self) -> impl Iterator<Item = &Template> {
        self.templates.iter().filter(|t| !t.hidden)
    }
}

/// Folders searched for agent commands besides PATH: the per user install
/// folders agent installers use on Windows.
pub(crate) fn search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|value| std::env::split_paths(&value).filter(|p| p.is_absolute()).collect())
        .unwrap_or_default();
    if let Some(home) = crate::platform::dirs::home_dir() {
        dirs.extend([home.join(".local/bin"), home.join(".cargo/bin"), home.join(".bun/bin")]);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        dirs.push(PathBuf::from(appdata).join("npm"));
    }
    dirs
}

/// Whether `command` resolves to a file in `dirs` (with the Windows
/// executable extensions).
pub(crate) fn resolves_in(command: &str, dirs: &[PathBuf]) -> bool {
    let command = command.trim();
    if command.is_empty() {
        return true;
    }
    let extensions: &[&str] = &["", ".exe", ".cmd", ".bat", ".ps1", ".com"];
    let as_path = Path::new(command);
    if as_path.is_absolute() {
        return extensions.iter().any(|ext| PathBuf::from(format!("{command}{ext}")).is_file());
    }
    dirs.iter()
        .any(|dir| extensions.iter().any(|ext| dir.join(format!("{command}{ext}")).is_file()))
}

/// Ids of templates whose command is installed. Blocking file system probes:
/// call from a background task.
pub(crate) fn installed_ids(templates: &[Template]) -> Vec<String> {
    let dirs = search_dirs();
    templates
        .iter()
        .filter(|t| {
            t.is_shell()
                || resolves_in(&t.command, &dirs)
                || t.agent_kind()
                    .is_some_and(|kind| crate::ai_hook::integrations::executable(kind).is_some())
        })
        .map(|t| t.id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_keep_the_electron_ids_and_commands() {
        let list = builtins();
        assert_eq!(list.len(), 25, "shell, 23 agents and the Admin Shell");
        assert_eq!(list[0].id, SHELL_ID);
        assert!(list[0].is_shell());
        let ids: Vec<_> = list.iter().map(|t| t.id.as_str()).collect();
        for id in ["claude-code", "codex", "kiro", "qoder", "letta"] {
            assert!(ids.contains(&id), "{id}");
        }
        assert_eq!(list[1].command_line().as_deref(), Some("claude"));
        assert_eq!(list[1].agent_kind(), Some(AgentKind::Claude));
    }

    #[test]
    fn file_overrides_builtins_and_adds_custom_templates() {
        let text = r#"{"version":1,"defaultTemplateId":"mine","templates":[
          {"id":"codex","name":"Codex","command":"codex","args":["--full-auto"],"hidden":true},
          {"id":"mine","name":"My tool","icon":"🦀","command":"my tool","args":["a b","it's"]},
          {"broken":1}
        ]}"#;
        let templates = Templates::parse(text).unwrap();
        assert_eq!(templates.default_template_id, "mine");
        let codex = templates.get("codex").unwrap();
        assert!(codex.is_builtin && codex.hidden);
        assert!(!templates.visible().any(|t| t.id == "codex"));
        let mine = templates.get("mine").unwrap();
        assert!(!mine.is_builtin);
        assert_eq!(mine.command_line().as_deref(), Some("'my tool' 'a b' 'it''s'"));
        assert_eq!(templates.templates.len(), 26);
    }

    #[test]
    fn admin_shell_sends_its_script_encoded() {
        use base64::Engine as _;
        let admin = builtins().into_iter().find(|t| t.id == ADMIN_SHELL_ID).unwrap();
        assert_eq!(admin.args[..3], ["-NoProfile", "-NoLogo", "-EncodedCommand"]);
        let bytes = base64::engine::general_purpose::STANDARD.decode(&admin.args[3]).unwrap();
        let units: Vec<u16> =
            bytes.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
        let script = String::from_utf16(&units).unwrap();
        assert!(script.contains("-Verb RunAs") && script.contains(r"HKLM:\SOFTWARE"));
        let line = admin.command_line().unwrap();
        assert!(line.starts_with("powershell.exe -NoProfile -NoLogo -EncodedCommand "), "{line}");
    }

    #[test]
    fn unknown_default_falls_back_to_shell_and_bad_versions_are_refused() {
        let templates = Templates::parse(r#"{"version":1,"defaultTemplateId":"gone"}"#).unwrap();
        assert_eq!(templates.default_template_id, SHELL_ID);
        assert!(Templates::parse(r#"{"version":3}"#).is_err());
    }

    #[test]
    fn resolves_commands_with_windows_extensions() {
        let dir = tempfile::tempdir().unwrap();
        let name = "fakeagent.cmd";
        std::fs::write(dir.path().join(name), "").unwrap();
        let dirs = vec![dir.path().to_path_buf()];
        assert!(resolves_in("fakeagent", &dirs));
        assert!(!resolves_in("missingagent", &dirs));
        assert!(resolves_in("", &dirs), "the shell template is always available");
    }

    #[test]
    fn load_without_a_file_gives_builtins() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Templates::load(dir.path()).unwrap(), Templates::default());
        std::fs::write(dir.path().join(FILE_NAME), "nope").unwrap();
        assert!(Templates::load(dir.path()).unwrap_err().contains(FILE_NAME));
    }
}
