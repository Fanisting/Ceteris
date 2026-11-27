//! Settings of the agent extension setup (Ceteris ADR-041): whether the one-time setup
//! card has been answered. Set up and Later both mark it, so the card never comes back by
//! itself; Settings, Ceteris, "Open the setup list" shows it again.
//!
//! Do not store what is installed here; that is read live from the agents' own files.

use crate::RawSettings;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtensionSettings {
    pub setup_seen: bool,
}

impl ExtensionSettings {
    pub const SETUP_SEEN_KEY: &'static str = "ceteris_extensions_setup_seen";

    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        Self { setup_seen: raw.bool_on(Self::SETUP_SEEN_KEY).unwrap_or(false) }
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
}
