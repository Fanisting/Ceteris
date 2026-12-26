//! Settings of the remote features (ADR-032 remote setup guide): whether the
//! one-time question "set up another machine with your AI agent?" was
//! answered. Asked once; not a preference, so "Restore defaults" keeps it.

use crate::{RawSettings, UiValueKind};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteSettings {
    pub setup_guide_seen: bool,
}

impl RemoteSettings {
    pub const SETUP_GUIDE_SEEN_KEY: &'static str = "ceteris_remote_setup_guide_seen";

    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        Self { setup_guide_seen: raw.bool_on(Self::SETUP_GUIDE_SEEN_KEY).unwrap_or(false) }
    }

    pub(crate) fn kind(key: &str) -> Option<UiValueKind> {
        (key == Self::SETUP_GUIDE_SEEN_KEY).then_some(UiValueKind::Boolean)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_question_is_unanswered_until_saved_and_never_reset() {
        assert!(!RemoteSettings::from_raw(&RawSettings::default()).setup_guide_seen);
        assert_eq!(
            RemoteSettings::kind(RemoteSettings::SETUP_GUIDE_SEEN_KEY),
            Some(UiValueKind::Boolean)
        );
        assert!(!super::super::RESET_KEYS.contains(&RemoteSettings::SETUP_GUIDE_SEEN_KEY));
    }
}
