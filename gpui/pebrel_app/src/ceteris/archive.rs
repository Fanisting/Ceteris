//! Settings archive: one JSON file with settings, folders and templates, in
//! the Electron `ceteris-archive` v1 format so archives move both ways
//! between the Electron and GPUI builds (features/settings-export-import.md,
//! ADR-009).
//!
//! Export builds the Electron-shaped `settings` from the imported Electron
//! settings (if any) overlaid with this build's current values, and adds the
//! GPUI preferences under `gpuiSettings`, which the Electron app ignores.
//! Link tokens are always removed. Template environment values and proxy
//! settings are removed unless the user chose to include secrets.
//!
//! Import accepts `ceteris-archive` and the pre-rename `easyterm-archive`
//! and turns the archive into the same `ImportPlan` the Electron folder
//! import uses, so the dialogs and the write path are shared.

use std::fmt;
use std::path::Path;

use serde_json::{Map, Value, json};

use super::electron_import::{self, ImportPlan, Skipped, Summary};
use super::stores;

pub(crate) const FORMAT: &str = "ceteris-archive";
const LEGACY_FORMAT: &str = "easyterm-archive";
/// Top-level field with this build's own preferences (`key -> value`).
const GPUI_SETTINGS: &str = "gpuiSettings";

#[derive(Debug)]
pub(crate) enum ArchiveError {
    Parse(serde_json::Error),
    Format(Value),
    Version(Value),
}

impl fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(error) => write!(
                f,
                "import settings archive: the file is not valid JSON ({error}). Pick the .json \
                 file that Export settings archive wrote; a data bundle folder is imported with \
                 Import data bundle instead."
            ),
            Self::Format(found) => write!(
                f,
                "import settings archive: format {found} is not a Ceteris settings archive \
                 (expected \"ceteris-archive\"). The file may be a different app's export."
            ),
            Self::Version(found) => write!(
                f,
                "import settings archive: version {found} is not supported (only 1). It was \
                 written by a newer Ceteris; update this build first."
            ),
        }
    }
}

impl std::error::Error for ArchiveError {}

/// Build the archive for the GPUI data dir `data_dir` and the current
/// `settings` file text.
///
/// # Errors
/// When a store exists but cannot be read or parsed.
pub(crate) fn export(
    data_dir: &Path,
    settings_text: &str,
    include_secrets: bool,
    exported_from: &str,
    exported_at_ms: u64,
) -> std::io::Result<Value> {
    let read = |name: &str| -> std::io::Result<Option<Value>> {
        let path = stores::path(data_dir, name);
        match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map(Some).map_err(|error| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("export settings archive: {} is broken: {error}", path.display()),
                )
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    };
    let raw = pebrel_settings::RawSettings::from_text(settings_text);
    let mut settings = read(stores::ELECTRON_SETTINGS)?.unwrap_or_else(|| json!({ "version": 1 }));
    overlay_settings(&mut settings, &raw);
    if let Some(prompts) = read(stores::PROMPTS)? {
        settings["prompts"] = json!({ "items": prompts["items"].clone() });
    }
    strip_link_secrets(&mut settings);

    let bookmarks = read(stores::BOOKMARKS)?.unwrap_or_else(|| json!({ "paths": [] }));
    let mut templates = read(stores::TEMPLATES)?
        .unwrap_or_else(|| json!({ "defaultTemplateId": "shell", "templates": [] }));
    let mut gpui = Map::new();
    for line in settings_text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim();
        if key.is_empty() || (!include_secrets && is_secret_key(key)) {
            continue;
        }
        gpui.insert(key.to_owned(), Value::String(value.trim().to_owned()));
    }
    if !include_secrets && let Some(all) = templates["templates"].as_array_mut() {
        for template in all {
            template["env"] = json!({});
        }
    }
    Ok(json!({
        "format": FORMAT,
        "version": 1,
        "exportedAt": exported_at_ms,
        "exportedFrom": exported_from,
        "settings": settings,
        "bookmarks": { "paths": bookmarks["paths"].clone(), "tagColors": bookmarks["tagColors"].clone() },
        "recent": { "paths": [] },
        "templates": {
            "defaultTemplateId": templates["defaultTemplateId"].clone(),
            "templates": templates["templates"].clone()
        },
        GPUI_SETTINGS: gpui,
    }))
}

/// Whether an export would carry secrets the user should be asked about.
pub(crate) fn has_secrets(data_dir: &Path, settings_text: &str) -> bool {
    let template_env = std::fs::read(stores::path(data_dir, stores::TEMPLATES))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|templates| templates["templates"].as_array().cloned())
        .is_some_and(|all| {
            all.iter().any(|t| t["env"].as_object().is_some_and(|env| !env.is_empty()))
        });
    template_env
        || settings_text.lines().any(|line| {
            line.split_once('=')
                .is_some_and(|(key, value)| is_secret_key(key.trim()) && !value.trim().is_empty())
        })
}

/// Turn an archive into an import plan.
///
/// # Errors
/// See [`ArchiveError`].
pub(crate) fn plan(bytes: &[u8], source: &Path) -> Result<ImportPlan, ArchiveError> {
    let archive: Value = serde_json::from_slice(bytes).map_err(ArchiveError::Parse)?;
    match archive["format"].as_str() {
        Some(FORMAT | LEGACY_FORMAT) => {},
        _ => return Err(ArchiveError::Format(archive["format"].clone())),
    }
    if archive["version"] != json!(1) {
        return Err(ArchiveError::Version(archive["version"].clone()));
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
    let mut bookmarks = json!({ "version": 1, "paths": archive["bookmarks"]["paths"].clone() });
    if archive["bookmarks"]["tagColors"].is_object() {
        bookmarks["tagColors"] = archive["bookmarks"]["tagColors"].clone();
    }
    if bookmarks["paths"].is_array() {
        electron_import::add_bookmarks(&mut plan, bookmarks);
    }
    if archive["templates"]["templates"].is_array() {
        let mut templates = archive["templates"].clone();
        templates["version"] = json!(1);
        electron_import::add_templates(&mut plan, templates);
    }
    if archive["settings"].is_object() {
        let mut settings = archive["settings"].clone();
        settings["version"] = json!(1);
        electron_import::add_settings(&mut plan, settings);
    }
    if let Some(gpui) = archive[GPUI_SETTINGS].as_object() {
        for (key, value) in gpui {
            let Some(value) = value.as_str() else { continue };
            // Archive content is data: a key must look like a settings key and
            // a value must stay on one line, or the settings file would gain
            // lines the archive did not name.
            let well_formed = !key.is_empty()
                && key
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
                && !value.contains(['\n', '\r']);
            if well_formed {
                plan.settings.retain(|(existing, _)| existing != key);
                plan.settings.push((key.clone(), value.to_owned()));
            }
        }
        plan.summary.settings = plan.settings.len();
    }
    if archive["sshProfiles"]["profiles"].as_array().is_some_and(|all| !all.is_empty()) {
        plan.skipped.push(Skipped::SshProfiles);
    }
    Ok(plan)
}

/// Settings keys that may carry credentials (proxy URLs with a password).
fn is_secret_key(key: &str) -> bool {
    key.to_ascii_lowercase().contains("proxy")
}

fn overlay_settings(settings: &mut Value, raw: &pebrel_settings::RawSettings) {
    use pebrel_settings::ceteris::{behavior, logs};
    let mut set = |group: &str, key: &str, value: Value| {
        if !settings[group].is_object() {
            settings[group] = json!({});
        }
        settings[group][key] = value;
    };
    if let Some(language) = raw.value("language") {
        set("appearance", "language", json!(language));
    }
    if let Some(family) = raw.value("font_family") {
        set("appearance", "terminalFontFamily", json!(family));
    }
    if let Some(size) = raw.f32("font_size") {
        set("appearance", "terminalFontSize", json!(size));
    }
    if let Some(family) = raw.value("ui_font_family") {
        set("appearance", "uiFontFamily", json!(family));
    }
    if let Some(on) = raw.bool_on("copy_on_select") {
        set("behavior", "selectOnCopy", json!(on));
    }
    if let Some(on) = raw.bool_on("restore_session") {
        set("behavior", "restoreTabsOnLaunch", json!(on));
    }
    if let Some(on) = raw.bool_on("silent_start") {
        set("behavior", "startupBehavior", json!(if on { "tray-only" } else { "open-window" }));
    }
    if let Some(on) = raw.bool_on(behavior::CONFIRM_ON_QUIT_KEY) {
        set("behavior", "confirmOnQuit", json!(on));
    }
    if let Some(on) = raw.bool_on(behavior::BRACKETED_PASTE_KEY) {
        set("behavior", "bracketedPaste", json!(on));
    }
    if let Some(value) = raw.value(behavior::RIGHT_CLICK_KEY) {
        set("behavior", "terminalRightClick", json!(value));
    }
    if let Some(value) = raw.value(behavior::NEW_TERMINAL_SHELL_KEY) {
        set("shell", "newTerminalShellPolicy", json!(value));
    }
    if let Some(value) = raw.value(logs::LOG_LEVEL_KEY) {
        set("advanced", "logLevel", json!(value.to_ascii_uppercase()));
    }
}

/// Link host and saved host tokens give full terminal access; archives are
/// shared and synced, so they never carry them (Electron `buildArchive`).
fn strip_link_secrets(settings: &mut Value) {
    let Some(link) = settings["link"].as_object_mut() else { return };
    link.insert("hostEnabled".to_owned(), json!(false));
    link.insert("hostToken".to_owned(), json!(""));
    if let Some(hosts) = link.get_mut("savedHosts").and_then(Value::as_array_mut) {
        for host in hosts {
            host["token"] = json!("");
        }
    }
}

#[cfg(test)]
mod tests;
