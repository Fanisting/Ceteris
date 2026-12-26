//! Settings owned by Ceteris-only features (the GPUI port of Ceteris).
//!
//! Extension point: each feature puts its settings struct and parsing in its
//! own file in this directory (`ceteris/<feature>.rs`), then appends exactly
//! one line to each of the three lists below. `lib.rs`, `reset.rs` and
//! `config_defaults.rs` never need to change for a Ceteris feature.
//!
//! Do not put Pebrel settings here, and do not read Pebrel or Nebula key
//! aliases: every key is new, so there is nothing to migrate.

pub mod agent_notices;
pub mod auto_compact;
pub mod behavior;
pub mod logs;
pub mod sidebar;

use crate::{RawSettings, UiValueKind};

pub mod agent_titles;
pub mod explorer;
pub mod look;
pub mod tour;
pub mod extensions;
pub mod link;
pub mod name_commands;
pub mod next_prompt;
pub mod profile;
pub mod remote;
pub mod sessions;
pub mod updates;

use agent_titles::AgentTitleSettings;
use auto_compact::AutoCompactSettings;
use extensions::ExtensionSettings;
use name_commands::NameCommandSettings;
use next_prompt::NextPromptSettings;
use profile::ProfileSettings;
use updates::UpdateSettings;

/// Settings of every Ceteris feature, reachable as `RuntimeSettings::ceteris`.
/// Add one field per feature, typed with the feature's own struct.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CeterisSettings {
    pub sidebar: sidebar::SidebarSettings,
    pub next_prompt: NextPromptSettings,
    pub agent_titles: AgentTitleSettings,
    pub name_commands: NameCommandSettings,
    pub profile: ProfileSettings,
    pub updates: UpdateSettings,
    pub agent_notices: agent_notices::AgentNoticeSettings,
    pub sessions: sessions::SessionsSettings,
    pub look: look::LookSettings,
    pub tour: tour::TourSettings,
    pub explorer: explorer::ExplorerSettings,
    pub extensions: ExtensionSettings,
    pub remote: remote::RemoteSettings,
    pub behavior: behavior::BehaviorSettings,
    pub log_level: logs::LogLevel,
    pub link: link::LinkSettings,
    pub auto_compact: AutoCompactSettings,
}

impl CeterisSettings {
    /// Parse every feature's keys. Add one `field: Feature::from_raw(raw)` line
    /// per feature.
    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        Self {
            sidebar: sidebar::SidebarSettings::from_raw(raw),
            next_prompt: NextPromptSettings::from_raw(raw),
            agent_titles: AgentTitleSettings::from_raw(raw),
            name_commands: NameCommandSettings::from_raw(raw),
            profile: ProfileSettings::from_raw(raw),
            updates: UpdateSettings::from_raw(raw),
            agent_notices: agent_notices::AgentNoticeSettings::from_raw(raw),
            sessions: sessions::SessionsSettings::from_raw(raw),
            look: look::LookSettings::from_raw(raw),
            tour: tour::TourSettings::from_raw(raw),
            explorer: explorer::ExplorerSettings::from_raw(raw),
            extensions: ExtensionSettings::from_raw(raw),
            remote: remote::RemoteSettings::from_raw(raw),
            behavior: behavior::BehaviorSettings::from_raw(raw),
            log_level: logs::LogLevel::from_raw(raw),
            link: link::LinkSettings::from_raw(raw),
            auto_compact: AutoCompactSettings::from_raw(raw),
        }
    }
}

/// Keys that "Restore defaults" removes. Append each feature's keys.
/// Profile answers (user name, main agent) and the extension setup card
/// answer are not reset: they are asked once and are not preferences.
pub(crate) const RESET_KEYS: &[&str] = &[
    NextPromptSettings::NATIVE_KEY,
    AgentTitleSettings::AI_KEY,
    AgentTitleSettings::GUIDE_KEY,
    AgentTitleSettings::MAX_CHARS_KEY,
    NameCommandSettings::ENABLED_KEY,
    NameCommandSettings::COMMANDS_KEY,
    UpdateSettings::CHECK_CETERIS_KEY,
    UpdateSettings::CHECK_AGENTS_KEY,
    UpdateSettings::AUTO_UPDATE_AGENTS_KEY,
    sidebar::RESET_KEYS[0],
    sidebar::RESET_KEYS[1],
    sidebar::RESET_KEYS[2],
    sidebar::RESET_KEYS[3],
    agent_notices::NOTIFY_ENABLED,
    agent_notices::NOTIFY_ALL_AGENTS,
    agent_notices::VOICE_ENABLED,
    agent_notices::VOICE,
    agent_notices::VOICE_MODEL,
    agent_notices::VOICE_INCLUDE_ANSWER,
    agent_notices::CELEBRATIONS,
    agent_notices::PEBBLE,
    sessions::APP_SHORTCUTS_KEY,
    sessions::SHELVE_IDLE_HOURS_KEY,
    sessions::SSH_DROP_UPLOAD_KEY,
    look::LookSettings::LINE_HEIGHT_KEY,
    explorer::ExplorerSettings::NEW_WINDOW_KEY,
    behavior::RIGHT_CLICK_KEY,
    behavior::CONFIRM_ON_QUIT_KEY,
    behavior::BRACKETED_PASTE_KEY,
    behavior::NEW_TERMINAL_SHELL_KEY,
    logs::LOG_LEVEL_KEY,
    AutoCompactSettings::TOKENS_KEY,
    link::LinkSettings::RESET_KEYS[0],
    link::LinkSettings::RESET_KEYS[1],
    link::LinkSettings::RESET_KEYS[2],
];

/// Value kinds that Luau `ui` defaults accept for Ceteris keys. Add one match
/// arm per key; unknown keys stay `None` so the caller reports them.
pub(crate) fn ui_value_kind(key: &str) -> Option<UiValueKind> {
    NextPromptSettings::kind(key)
        .or_else(|| AgentTitleSettings::kind(key))
        .or_else(|| NameCommandSettings::kind(key))
        .or_else(|| ProfileSettings::kind(key))
        .or_else(|| UpdateSettings::kind(key))
        .or_else(|| sidebar::ui_value_kind(key))
        .or_else(|| agent_notices::AgentNoticeSettings::ui_value_kind(key))
        .or_else(|| sessions::ui_value_kind(key))
        .or_else(|| look::LookSettings::kind(key))
        .or_else(|| tour::TourSettings::kind(key))
        .or_else(|| explorer::ExplorerSettings::kind(key))
        .or_else(|| ExtensionSettings::kind(key))
        .or_else(|| remote::RemoteSettings::kind(key))
        .or_else(|| behavior_value_kind(key))
        .or_else(|| link::LinkSettings::kind(key))
        .or_else(|| AutoCompactSettings::kind(key))
}

/// Terminal behaviour and log level keys (`behavior.rs`, `logs.rs`).
fn behavior_value_kind(key: &str) -> Option<UiValueKind> {
    Some(match key {
        behavior::CONFIRM_ON_QUIT_KEY | behavior::BRACKETED_PASTE_KEY => UiValueKind::Boolean,
        behavior::RIGHT_CLICK_KEY | behavior::NEW_TERMINAL_SHELL_KEY | logs::LOG_LEVEL_KEY => {
            UiValueKind::String
        },
        _ => return None,
    })
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
