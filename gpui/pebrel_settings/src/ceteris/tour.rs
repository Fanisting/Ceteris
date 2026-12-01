//! Settings of the coordinator tour (ADR-024): whether it was finished or
//! dismissed for good. A new data dir has not seen it, so the tour starts on
//! the first launch.

use crate::{RawSettings, UiValueKind};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TourSettings {
    /// Done or "Don't show again" was pressed; launches no longer open it.
    pub seen: bool,
}

impl TourSettings {
    pub const SEEN_KEY: &'static str = "ceteris_coordinator_tour_seen";
    pub(crate) const KEYS: &'static [&'static str] = &[Self::SEEN_KEY];

    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        Self { seen: raw.bool_on(Self::SEEN_KEY).unwrap_or(false) }
    }

    pub(crate) fn kind(key: &str) -> Option<UiValueKind> {
        Self::KEYS.contains(&key).then_some(UiValueKind::Boolean)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unseen_by_default_and_seen_once_written() {
        assert!(!TourSettings::from_raw(&RawSettings::from_text("")).seen);
        let raw = RawSettings::from_text("ceteris_coordinator_tour_seen=1\n");
        assert!(TourSettings::from_raw(&raw).seen);
        assert_eq!(TourSettings::kind(TourSettings::SEEN_KEY), Some(UiValueKind::Boolean));
    }
}
