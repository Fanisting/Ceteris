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

use crate::{RawSettings, UiValueKind};

/// Settings of every Ceteris feature, reachable as `RuntimeSettings::ceteris`.
/// Add one field per feature, typed with the feature's own struct.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CeterisSettings {
    pub agent_notices: agent_notices::AgentNoticeSettings,
}

impl CeterisSettings {
    /// Parse every feature's keys. Add one `field: Feature::from_raw(raw)` line
    /// per feature.
    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        Self { agent_notices: agent_notices::AgentNoticeSettings::from_raw(raw) }
    }
}

/// Keys that "Restore defaults" removes. Append each feature's keys.
pub(crate) const RESET_KEYS: &[&str] = &[
    agent_notices::NOTIFY_ENABLED,
    agent_notices::NOTIFY_ALL_AGENTS,
    agent_notices::VOICE_ENABLED,
    agent_notices::VOICE,
    agent_notices::VOICE_MODEL,
    agent_notices::VOICE_INCLUDE_ANSWER,
    agent_notices::CELEBRATIONS,
    agent_notices::PEBBLE,
];

/// Value kinds that Luau `ui` defaults accept for Ceteris keys. Add one match
/// arm per key; unknown keys stay `None` so the caller reports them.
pub(crate) fn ui_value_kind(key: &str) -> Option<UiValueKind> {
    agent_notices::AgentNoticeSettings::ui_value_kind(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_settings_parse_to_defaults_and_reset_every_key() {
        let parsed = CeterisSettings::from_raw(&RawSettings::from_text("theme=Nord\n"));
        assert_eq!(parsed, CeterisSettings::default());
        for key in agent_notices::KEYS {
            assert!(RESET_KEYS.contains(key), "{key} is reset");
        }
        assert_eq!(ui_value_kind("theme"), None);
    }
}
