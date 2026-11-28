//! Settings of the agent extension setup (Ceteris ADR-041): whether the one-time setup
//! card has been answered. Set up and Later both mark it, so the card never comes back by
//! itself; Settings, Ceteris, "Open the setup list" shows it again.
//!
//! Do not store what is installed here; that is read live from the agents' own files.

use crate::{RawSettings, UiValueKind};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtensionSettings {
    pub setup_seen: bool,
}

impl ExtensionSettings {
    pub const SETUP_SEEN_KEY: &'static str = "ceteris_extensions_setup_seen";
    pub const KEYS: &'static [&'static str] = &[Self::SETUP_SEEN_KEY];

    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        Self { setup_seen: raw.bool_on(Self::SETUP_SEEN_KEY).unwrap_or(false) }
    }

    pub(crate) fn kind(key: &str) -> Option<UiValueKind> {
        (key == Self::SETUP_SEEN_KEY).then_some(UiValueKind::Boolean)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unseen_until_the_key_says_so() {
        assert!(!ExtensionSettings::from_raw(&RawSettings::from_text("")).setup_seen);
        let raw = RawSettings::from_text("ceteris_extensions_setup_seen=1\n");
        assert!(ExtensionSettings::from_raw(&raw).setup_seen);
    }

    #[test]
    fn the_answer_survives_restore_defaults() {
        for key in ExtensionSettings::KEYS {
            assert!(!super::super::RESET_KEYS.contains(key), "{key}");
            assert!(super::super::ui_value_kind(key).is_some(), "{key}");
        }
    }
}
