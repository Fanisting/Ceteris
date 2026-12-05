//! Settings of the agent extension setup (Ceteris ADR-041): whether the one-time setup
//! card has been answered. Set up and Later both mark it, so the card never comes back by
//! itself; Settings, Ceteris, "Open the setup list" shows it again.
//!
//! The answer is stored as the [`SETUP_REVISION`] it was given for (`1` for the first, so
//! older `true` values keep working). An update that adds an extension item bumps the
//! revision, and the card shows once more after that update, like the Electron card did
//! after the update that introduced it.
//!
//! Do not store what is installed here; that is read live from the agents' own files.

use crate::{RawSettings, UiValueKind};

/// The extension set the card offers. Bump when an update adds an item.
pub const SETUP_REVISION: u32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtensionSettings {
    /// The card was answered for the current [`SETUP_REVISION`].
    pub setup_seen: bool,
}

impl ExtensionSettings {
    pub const SETUP_SEEN_KEY: &'static str = "ceteris_extensions_setup_seen";
    pub const KEYS: &'static [&'static str] = &[Self::SETUP_SEEN_KEY];

    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        let revision = match raw.value(Self::SETUP_SEEN_KEY).map(str::trim) {
            None | Some("false" | "off" | "no") => 0,
            Some("true" | "on" | "yes") => 1,
            Some(number) => number.parse::<u32>().unwrap_or(0),
        };
        Self { setup_seen: revision >= SETUP_REVISION }
    }

    /// The value that marks the card answered for this build's items.
    pub fn answered_value() -> String {
        SETUP_REVISION.to_string()
    }

    pub(crate) fn kind(key: &str) -> Option<UiValueKind> {
        (key == Self::SETUP_SEEN_KEY).then_some(UiValueKind::Number)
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
        let raw = RawSettings::from_text("ceteris_extensions_setup_seen=true\n");
        assert!(ExtensionSettings::from_raw(&raw).setup_seen, "older boolean answers");
    }

    #[test]
    fn an_answer_for_an_older_revision_shows_the_card_again() {
        let older = format!("ceteris_extensions_setup_seen={}\n", SETUP_REVISION - 1);
        assert!(!ExtensionSettings::from_raw(&RawSettings::from_text(&older)).setup_seen);
        let current =
            format!("ceteris_extensions_setup_seen={}\n", ExtensionSettings::answered_value());
        assert!(ExtensionSettings::from_raw(&RawSettings::from_text(&current)).setup_seen);
    }

    #[test]
    fn the_answer_survives_restore_defaults() {
        for key in ExtensionSettings::KEYS {
            assert!(!super::super::RESET_KEYS.contains(key), "{key}");
            assert!(super::super::ui_value_kind(key).is_some(), "{key}");
        }
    }
}
