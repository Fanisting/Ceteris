//! One-time, user-started import of an Electron Ceteris data folder
//! ("Import from Ceteris (Electron)" on the Ceteris settings page).
//!
//! `plan` reads a folder the user picked and builds everything the import
//! would write, without writing; the UI shows the summary and asks. `apply`
//! then writes the Ceteris stores (`crate::ceteris::stores`) into the GPUI
//! data dir; the caller persists `ImportPlan::settings` through the settings
//! pane so every window refreshes.
//!
//! Do not read any folder the user did not pick: no default to
//! `%APPDATA%\Ceteris`, no scanning. Do not write into the source folder.
//! Secrets (OpenRouter key, SSH passwords) and SSH profiles are not imported
//! here; they are reported in `skipped`.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use pebrel_settings::ceteris::name_commands::{self, NameCommand, NameCommandSettings};
use serde_json::{Value, json};

use super::stores;

/// Electron store files the import reads, by their Electron file name.
const SETTINGS: &str = "settings.json";
const BOOKMARKS: &str = "bookmarks.json";
const TEMPLATES: &str = "templates.json";
const SHELF: &str = "shelf.json";
const RESTORE: &str = "restore.json";
const TEMPLATE_USAGE: &str = "template-usage.json";

#[derive(Debug)]
pub(crate) enum ImportError {
    /// None of settings.json, bookmarks.json or templates.json is present.
    NotCeterisFolder(PathBuf),
    Read {
        file: PathBuf,
        error: io::Error,
    },
    Parse {
        file: PathBuf,
        error: serde_json::Error,
    },
    Version {
        file: PathBuf,
        found: Value,
    },
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotCeterisFolder(path) => write!(
                f,
                "import from Ceteris (Electron): {} has no settings.json, bookmarks.json or \
                 templates.json. Pick the data folder itself (for example the Ceteris folder \
                 under %APPDATA%), not a parent or a backup archive.",
                path.display()
            ),
            Self::Read { file, error } => write!(
                f,
                "import from Ceteris (Electron): cannot read {}: {error}. The file may be \
                 locked by a running Ceteris or not readable by this user; quit the Electron \
                 app and try again.",
                file.display()
            ),
            Self::Parse { file, error } => write!(
                f,
                "import from Ceteris (Electron): {} is not valid JSON ({error}) and its .bak \
                 copy is missing or broken too. Start the Electron app once so it repairs the \
                 file, or remove the file to import the rest.",
                file.display()
            ),
            Self::Version { file, found } => write!(
                f,
                "import from Ceteris (Electron): {} has version {found}, only version 1 is \
                 known. It was written by a newer or older app; update this build or export \
                 a settings archive from the Electron app instead.",
                file.display()
            ),
        }
    }
}

impl std::error::Error for ImportError {}

/// Counts shown to the user before the import runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Summary {
    pub folders: usize,
    pub tags: usize,
    pub custom_templates: usize,
    pub prompts: usize,
    pub shelved_tabs: usize,
    pub restore_tabs: usize,
    pub settings: usize,
}

/// Something found in the source folder that the import leaves out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Skipped {
    /// SSH folders whose server profile no longer exists.
    OrphanSshFolders(usize),
    /// Electron shell ids do not match this build's detected shells.
    DefaultShell(String),
    /// Next prompt used its own address; this build sends predictions
    /// through a provider chosen in Settings.
    NextPromptAddress(String),
    /// `secrets.json`: encrypted for the Electron app only.
    OpenRouterKey,
    /// `ssh-profiles.json`: SSH servers and their saved passwords.
    SshProfiles,
}

#[derive(Clone, Debug)]
pub(crate) struct ImportPlan {
    pub source: PathBuf,
    /// Store file name in `crate::ceteris::stores` and its JSON content.
    pub stores: Vec<(&'static str, Value)>,
    /// `pebrel_settings` keys and values to persist.
    pub settings: Vec<(String, String)>,
    pub summary: Summary,
    /// Things found but not imported, shown to the user.
    pub skipped: Vec<Skipped>,
    /// The decrypted OpenRouter key, stored in the credential store by the
    /// caller after the import is confirmed.
    pub openrouter_key: Option<SecretText>,
    /// Electron started at sign in. That is a Startup shortcut, not a stored
    /// setting, so the caller turns it on after the import is confirmed.
    pub auto_start: bool,
}

/// A secret held in memory only; `Debug` never prints it.
#[derive(Clone)]
pub(crate) struct SecretText(pub String);

impl fmt::Debug for SecretText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretText(..)")
    }
}

/// Read the Electron data folder at `source` and build the import.
///
/// # Errors
/// See [`ImportError`]; a missing optional store is not an error.
pub(crate) fn plan(source: &Path) -> Result<ImportPlan, ImportError> {
    let settings = read_store(source, SETTINGS)?;
    let bookmarks = read_store(source, BOOKMARKS)?;
    let templates = read_store(source, TEMPLATES)?;
    if settings.is_none() && bookmarks.is_none() && templates.is_none() {
        return Err(ImportError::NotCeterisFolder(source.to_owned()));
    }
    let mut plan = ImportPlan {
        source: source.to_owned(),
        stores: Vec::new(),
        settings: Vec::new(),
        summary: Summary::default(),
        skipped: Vec::new(),
        openrouter_key: None,
        auto_start: false,
    };

    if let Some(bookmarks) = bookmarks {
        add_bookmarks(&mut plan, bookmarks);
    }
    if let Some(templates) = templates {
        add_templates(&mut plan, templates);
    }
    if let Some(shelf) = read_store(source, SHELF)? {
        plan.summary.shelved_tabs = array_len(&shelf["entries"]);
        plan.stores.push((stores::SHELF, shelf));
    }
    if let Some(restore) = read_store(source, RESTORE)? {
        plan.summary.restore_tabs = array_len(&restore["tabs"]);
        plan.stores.push((stores::RESTORE, restore));
    }
    if let Some(usage) = read_store(source, TEMPLATE_USAGE)? {
        plan.stores.push((stores::TEMPLATE_USAGE, usage));
    }
    if let Some(settings) = settings {
        add_settings(&mut plan, settings);
    }
    match super::electron_secrets::openrouter_key(source) {
        Ok(key) => plan.openrouter_key = key.map(SecretText),
        Err(error) => {
            log::warn!("{error}");
            plan.skipped.push(Skipped::OpenRouterKey);
        },
    }
    if source.join("ssh-profiles.json").is_file() {
        plan.skipped.push(Skipped::SshProfiles);
    }
    Ok(plan)
}

/// Add a v1 `bookmarks.json` value (folders and tag colours) to `plan`.
pub(crate) fn add_bookmarks(plan: &mut ImportPlan, mut bookmarks: Value) {
    let dropped = drop_orphan_ssh_folders(&mut bookmarks);
    if dropped > 0 {
        plan.skipped.push(Skipped::OrphanSshFolders(dropped));
    }
    let paths = bookmarks["paths"].as_array().map(Vec::as_slice).unwrap_or_default();
    plan.summary.folders = paths.len();
    let mut tags: Vec<&str> = paths
        .iter()
        .filter_map(|path| path["tags"].as_array())
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    tags.sort_unstable();
    tags.dedup();
    plan.summary.tags = tags.len();
    plan.stores.push((stores::BOOKMARKS, bookmarks));
}

/// Add a v1 `templates.json` value to `plan`.
pub(crate) fn add_templates(plan: &mut ImportPlan, templates: Value) {
    plan.summary.custom_templates = templates["templates"]
        .as_array()
        .map(|all| all.iter().filter(|t| t["isBuiltin"] != Value::Bool(true)).count())
        .unwrap_or_default();
    plan.stores.push((stores::TEMPLATES, templates));
}

/// Add an Electron v1 `settings.json` value: prompts store, mapped settings
/// and the full copy for packages that own the rest.
pub(crate) fn add_settings(plan: &mut ImportPlan, settings: Value) {
    if let Some(items) = settings["prompts"]["items"].as_array() {
        plan.summary.prompts = items.len();
        plan.stores.push((stores::PROMPTS, json!({ "version": 1, "items": items })));
    }
    plan.settings = settings_updates(&settings, &mut plan.skipped)
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect();
    plan.summary.settings = plan.settings.len();
    plan.auto_start = settings["behavior"]["autoStart"] == json!(true);
    let bookmarks = plan.stores.iter().find(|(name, _)| *name == stores::BOOKMARKS);
    if let Some(models) = folder_models(&settings, bookmarks.map(|(_, value)| value)) {
        plan.stores.push((stores::FOLDER_MODELS, models));
    }
    plan.stores.push((stores::ELECTRON_SETTINGS, settings));
}

/// Electron `agents.folderDefaults[]` as the GPUI folder model store. Electron
/// named each folder by its bookmark id; this build names it by folder id, so
/// entries whose bookmark is not imported, or whose values are not safe flag
/// values, are left out. `None` when nothing is left.
fn folder_models(settings: &Value, bookmarks: Option<&Value>) -> Option<Value> {
    let entries = settings["agents"]["folderDefaults"].as_array()?;
    let folders: std::collections::HashMap<String, String> = bookmarks?["paths"]
        .as_array()?
        .iter()
        .filter_map(|path| {
            let bookmark: super::folders::Bookmark = serde_json::from_value(path.clone()).ok()?;
            Some((bookmark.id.clone(), bookmark.folder_id()))
        })
        .collect();
    let safe = |value: &Value| {
        let value = value.as_str()?;
        (value.is_empty() || super::agent_model::is_safe_value(value)).then(|| value.to_owned())
    };
    let items: Vec<Value> = entries
        .iter()
        .filter_map(|entry| {
            let folder = folders.get(entry["pathId"].as_str()?)?;
            let agent @ ("claude-code" | "codex") = entry["agent"].as_str()? else { return None };
            Some(json!({
                "folder": folder,
                "agent": agent,
                "model": safe(&entry["model"])?,
                "effort": safe(&entry["effort"])?,
            }))
        })
        .collect();
    (!items.is_empty()).then(|| json!({ "version": 1, "items": items }))
}

/// Write the planned stores into `<data_dir>/ceteris/`, each atomically.
/// Existing stores are replaced; the UI asked before calling this.
///
/// # Errors
/// The first store that cannot be written; earlier stores stay written, so a
/// retry after fixing the cause completes the import.
pub(crate) fn apply(plan: &ImportPlan, data_dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(stores::dir(data_dir))?;
    for (name, value) in &plan.stores {
        let mut bytes = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
        bytes.push(b'\n');
        let path = stores::path(data_dir, name);
        crate::atomic_file::write(&path, &bytes).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("import from Ceteris (Electron): writing {}: {error}", path.display()),
            )
        })?;
    }
    Ok(())
}

/// Electron JsonStore semantics: a broken file falls back to its `.bak`;
/// only version 1 is accepted.
fn read_store(source: &Path, name: &str) -> Result<Option<Value>, ImportError> {
    let file = source.join(name);
    let value = match parse_file(&file)? {
        Some(Ok(value)) => value,
        None => return Ok(None),
        Some(Err(error)) => {
            let backup = source.join(format!("{name}.bak"));
            match parse_file(&backup)? {
                Some(Ok(value)) => value,
                _ => return Err(ImportError::Parse { file, error }),
            }
        },
    };
    if value["version"] != json!(1) {
        return Err(ImportError::Version { file, found: value["version"].clone() });
    }
    Ok(Some(value))
}

fn parse_file(file: &Path) -> Result<Option<Result<Value, serde_json::Error>>, ImportError> {
    match std::fs::read(file) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(ImportError::Read { file: file.to_owned(), error }),
    }
}

/// The Electron app drops SSH folders whose server profile is gone when it
/// loads `bookmarks.json`; the import does the same so they do not reappear.
fn drop_orphan_ssh_folders(bookmarks: &mut Value) -> usize {
    let Some(paths) = bookmarks["paths"].as_array_mut() else { return 0 };
    let before = paths.len();
    paths.retain(|path| path["kind"] != json!("ssh") || path["sshProfileId"].is_string());
    before - paths.len()
}

fn array_len(value: &Value) -> usize {
    value.as_array().map_or(0, Vec::len)
}

/// Electron settings that have a GPUI setting with the same meaning (see
/// the mapping table in `docs/gpui-port/progress/settings.md`).
fn settings_updates(settings: &Value, skipped: &mut Vec<Skipped>) -> Vec<(&'static str, String)> {
    use pebrel_settings::ceteris::behavior as behavior_keys;
    let mut updates = Vec::new();
    let appearance = &settings["appearance"];
    let behavior = &settings["behavior"];
    let flag = |value: &Value| value.as_bool().map(|on| String::from(if on { "1" } else { "0" }));

    if let Some(language @ ("system" | "zh-CN" | "en-US")) = appearance["language"].as_str() {
        updates.push(("language", language.to_owned()));
    }
    if let Some(family) = appearance["terminalFontFamily"].as_str().and_then(first_font_family) {
        updates.push(("font_family", family));
    }
    if let Some(size) = appearance["terminalFontSize"].as_f64().filter(|size| *size > 0.0) {
        updates.push(("font_size", size.to_string()));
    }
    // The GPUI setting clamps to its own range when read, like a hand edited value.
    if let Some(height) = appearance["terminalLineHeight"].as_f64().filter(|h| *h > 0.0) {
        updates.push((
            pebrel_settings::ceteris::look::LookSettings::LINE_HEIGHT_KEY,
            height.to_string(),
        ));
    }
    if let Some(family) = appearance["uiFontFamily"].as_str().and_then(first_font_family) {
        updates.push(("ui_font_family", family));
    }
    if let Some(value) = flag(&behavior["selectOnCopy"]) {
        updates.push(("copy_on_select", value));
    }
    if let Some(value) = flag(&behavior["restoreTabsOnLaunch"]) {
        updates.push(("restore_session", value));
    }
    match behavior["startupBehavior"].as_str() {
        Some("tray-only") => {
            updates.push(("silent_start", "1".to_owned()));
            updates.push(("tray", "1".to_owned()));
        },
        Some("open-window") => updates.push(("silent_start", "0".to_owned())),
        _ => {},
    }
    if let Some(value) = flag(&behavior["confirmOnQuit"]) {
        updates.push((behavior_keys::CONFIRM_ON_QUIT_KEY, value));
    }
    if let Some(value) = flag(&behavior["bracketedPaste"]) {
        updates.push((behavior_keys::BRACKETED_PASTE_KEY, value));
    }
    if let Some(value @ ("menu" | "paste")) = behavior["terminalRightClick"].as_str() {
        updates.push((behavior_keys::RIGHT_CLICK_KEY, value.to_owned()));
    }
    if let Some(value @ ("default" | "last-used")) =
        settings["shell"]["newTerminalShellPolicy"].as_str()
    {
        updates.push((behavior_keys::NEW_TERMINAL_SHELL_KEY, value.to_owned()));
    }
    if let Some(level @ ("INFO" | "DEBUG")) = settings["advanced"]["logLevel"].as_str() {
        updates.push((pebrel_settings::ceteris::logs::LOG_LEVEL_KEY, level.to_ascii_lowercase()));
    }
    // Electron shell ids name shells it detected itself; this build detects
    // its own list, so the user picks the default shell again.
    if let Some(shell) = settings["shell"]["defaultShellId"].as_str().filter(|id| !id.is_empty()) {
        skipped.push(Skipped::DefaultShell(shell.to_owned()));
    }
    updates.extend(profile_updates(behavior));
    updates.extend(ai_updates(&settings["ai"], skipped));
    let colon = &settings["extensions"]["colonCommands"];
    if let Some(value) = flag(&colon["enabled"]) {
        updates.push((NameCommandSettings::ENABLED_KEY, value));
    }
    if let Some(list) = colon["commands"].as_array() {
        let commands: Vec<NameCommand> = list
            .iter()
            .filter_map(|item| {
                Some(NameCommand {
                    name: item["name"].as_str()?.to_owned(),
                    command: item["command"].as_str()?.to_owned(),
                })
            })
            .collect();
        // A list the settings would refuse keeps this build's defaults.
        if let Ok(value) = name_commands::format_commands(&commands) {
            updates.push((NameCommandSettings::COMMANDS_KEY, value));
        }
    }
    updates
}

/// Main agent and user name (ADR-042, ADR-052), with their asked flags.
fn profile_updates(behavior: &Value) -> Vec<(&'static str, String)> {
    use pebrel_settings::ceteris::profile::{ProfileSettings, clean_user_name};
    let mut updates = Vec::new();
    let flag = |value: &Value| value.as_bool().map(|on| String::from(if on { "1" } else { "0" }));
    if let Some(agent) = behavior["mainAgent"]
        .as_str()
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_graphic()))
    {
        updates.push((ProfileSettings::MAIN_AGENT_KEY, agent.to_owned()));
    }
    if let Some(asked) = flag(&behavior["mainAgentAsked"]) {
        updates.push((ProfileSettings::MAIN_AGENT_ASKED_KEY, asked));
    }
    if let Some(name) = behavior["userName"].as_str().and_then(clean_user_name) {
        updates.push((ProfileSettings::USER_NAME_KEY, name));
    }
    if let Some(asked) = flag(&behavior["userNameAsked"]) {
        updates.push((ProfileSettings::USER_NAME_ASKED_KEY, asked));
    }
    updates
}

/// AI tab titles (ADR-029) and next prompt. Next prompt's OpenRouter key is
/// imported separately (`secrets.json`); a custom address is reported.
fn ai_updates(ai: &Value, skipped: &mut Vec<Skipped>) -> Vec<(&'static str, String)> {
    use pebrel_settings::PromptSuggestions;
    use pebrel_settings::ceteris::agent_titles::{AgentTitleSettings, MAX_GUIDE_CHARS};
    let mut updates = Vec::new();
    let flag = |value: &Value| value.as_bool().map(|on| String::from(if on { "1" } else { "0" }));
    let titles = &ai["tabTitles"];
    if let Some(value) = flag(&titles["enabled"]) {
        updates.push((AgentTitleSettings::AI_KEY, value));
    }
    if let Some(guide) = titles["guide"].as_str().filter(|guide| !guide.is_empty()) {
        let guide: String = guide.chars().take(MAX_GUIDE_CHARS).collect();
        // Settings values are one line each; the guide keeps its words.
        updates.push((AgentTitleSettings::GUIDE_KEY, guide.replace(['\r', '\n'], " ")));
    }
    if let Some(max) = titles["maxChars"].as_f64().filter(|max| max.is_finite() && *max > 0.0) {
        updates.push((AgentTitleSettings::MAX_CHARS_KEY, max.round().to_string()));
    }
    let next = &ai["nextPrompt"];
    if let Some(address) = next["baseURL"].as_str().map(str::trim).filter(|a| !a.is_empty()) {
        skipped.push(Skipped::NextPromptAddress(address.to_owned()));
        return updates;
    }
    if let Some(value) = flag(&next["enabled"]) {
        updates.push((PromptSuggestions::ENABLED_KEY, value));
    }
    let model = next["model"].as_str().map(str::trim).filter(|model| !model.is_empty());
    if let Some(model) = model.or(Some(NEXT_PROMPT_DEFAULT_MODEL).filter(|_| next.is_object()))
        && PromptSuggestions::valid_value(model)
    {
        updates.push((PromptSuggestions::MODEL_KEY, model.to_owned()));
    }
    updates
}

/// Electron's model when `ai.nextPrompt.model` was left empty.
const NEXT_PROMPT_DEFAULT_MODEL: &str = "meta-llama/llama-3.1-8b-instruct";

/// First concrete family of a CSS font stack: `'Cascadia Mono', monospace`
/// gives `Cascadia Mono`. Generic families are not font names.
fn first_font_family(stack: &str) -> Option<String> {
    stack
        .split(',')
        .map(|family| family.trim().trim_matches(['\'', '"']).trim())
        .find(|family| {
            !family.is_empty()
                && !matches!(
                    family.to_ascii_lowercase().as_str(),
                    "monospace" | "sans-serif" | "serif" | "system-ui" | "ui-monospace"
                )
        })
        .map(str::to_owned)
}

#[cfg(test)]
mod tests;
