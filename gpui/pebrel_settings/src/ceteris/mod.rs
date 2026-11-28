//! Settings owned by Ceteris-only features (the GPUI port of Ceteris).
//!
//! Extension point: each feature puts its settings struct and parsing in its
//! own file in this directory (`ceteris/<feature>.rs`), then appends exactly
//! one line to each of the three lists below. `lib.rs`, `reset.rs` and
//! `config_defaults.rs` never need to change for a Ceteris feature.
//!
//! Do not put Pebrel settings here, and do not read Pebrel or Nebula key
//! aliases: every key is new, so there is nothing to migrate. Keys start with
//! `ceteris_` so they never collide with a Pebrel key.

pub mod behavior;
pub mod logs;

use crate::{RawSettings, UiValueKind};

/// Settings of every Ceteris feature, reachable as `RuntimeSettings::ceteris`.
/// Add one field per feature, typed with the feature's own struct.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CeterisSettings {
    pub behavior: behavior::BehaviorSettings,
    pub log_level: logs::LogLevel,
}

impl CeterisSettings {
    /// Parse every feature's keys. Add one `field: Feature::from_raw(raw)` line
    /// per feature.
    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        Self {
            behavior: behavior::BehaviorSettings::from_raw(raw),
            log_level: logs::LogLevel::from_raw(raw),
        }
    }
}

/// Keys that "Restore defaults" removes. Append each feature's keys.
pub(crate) const RESET_KEYS: &[&str] = &[
    behavior::RIGHT_CLICK_KEY,
    behavior::CONFIRM_ON_QUIT_KEY,
    behavior::BRACKETED_PASTE_KEY,
    behavior::NEW_TERMINAL_SHELL_KEY,
    logs::LOG_LEVEL_KEY,
];

/// Value kinds that Luau `ui` defaults accept for Ceteris keys. Add one match
/// arm per key; unknown keys stay `None` so the caller reports them.
pub(crate) fn ui_value_kind(key: &str) -> Option<UiValueKind> {
    Some(match key {
        behavior::CONFIRM_ON_QUIT_KEY | behavior::BRACKETED_PASTE_KEY => UiValueKind::Boolean,
        behavior::RIGHT_CLICK_KEY | behavior::NEW_TERMINAL_SHELL_KEY | logs::LOG_LEVEL_KEY => {
            UiValueKind::String
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_settings_parse_to_defaults() {
        let parsed = CeterisSettings::from_raw(&RawSettings::from_text("theme=Nord\n"));
        assert_eq!(parsed, CeterisSettings::default());
        assert_eq!(ui_value_kind("theme"), None);
    }

    #[test]
    fn every_reset_key_is_a_ceteris_key_with_a_value_kind() {
        for key in RESET_KEYS {
            assert!(key.starts_with("ceteris_"), "{key}");
            assert!(ui_value_kind(key).is_some(), "{key}");
        }
        for key in behavior::RESET_KEYS {
            assert!(RESET_KEYS.contains(key), "{key}");
        }
    }
}
