//! Settings owned by Ceteris-only features (the GPUI port of Ceteris).
//!
//! Extension point: each feature puts its settings struct and parsing in its
//! own file in this directory (`ceteris/<feature>.rs`), then appends exactly
//! one line to each of the three lists below. `lib.rs`, `reset.rs` and
//! `config_defaults.rs` never need to change for a Ceteris feature.
//!
//! Do not put Pebrel settings here, and do not read Pebrel or Nebula key
//! aliases: every key is new, so there is nothing to migrate.

pub mod sidebar;

use crate::{RawSettings, UiValueKind};

/// Settings of every Ceteris feature, reachable as `RuntimeSettings::ceteris`.
/// Add one field per feature, typed with the feature's own struct.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CeterisSettings {
    pub sidebar: sidebar::SidebarSettings,
}

impl CeterisSettings {
    /// Parse every feature's keys. Add one `field: Feature::from_raw(raw)` line
    /// per feature.
    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        Self { sidebar: sidebar::SidebarSettings::from_raw(raw) }
    }
}

/// Keys that "Restore defaults" removes. Append each feature's keys.
pub(crate) const RESET_KEYS: &[&str] =
    &[sidebar::RESET_KEYS[0], sidebar::RESET_KEYS[1], sidebar::RESET_KEYS[2]];

/// Value kinds that Luau `ui` defaults accept for Ceteris keys. Add one match
/// arm per key; unknown keys stay `None` so the caller reports them.
pub(crate) fn ui_value_kind(key: &str) -> Option<UiValueKind> {
    sidebar::ui_value_kind(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_settings_parse_to_defaults_and_own_no_keys() {
        let parsed = CeterisSettings::from_raw(&RawSettings::from_text("theme=Nord\n"));
        assert_eq!(parsed, CeterisSettings::default());
        assert!(RESET_KEYS.iter().all(|key| ui_value_kind(key).is_some()));
        assert_eq!(ui_value_kind("theme"), None);
    }
}
