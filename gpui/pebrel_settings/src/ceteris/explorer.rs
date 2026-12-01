//! Settings of the Explorer context menu ("Open in Ceteris"): where a folder
//! opened from Explorer goes while Ceteris already runs. Whether the menu is
//! registered is not a setting: it is the registry's state, read live.

use crate::{RawSettings, UiValueKind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExplorerSettings {
    /// A folder opened from Explorer while Ceteris runs gets a new window
    /// (default, as in the Electron build); off: a tab in the most recent window.
    pub open_in_new_window: bool,
}

impl Default for ExplorerSettings {
    fn default() -> Self {
        Self { open_in_new_window: true }
    }
}

impl ExplorerSettings {
    pub const NEW_WINDOW_KEY: &'static str = "ceteris_explorer_new_window";
    pub(crate) const KEYS: &'static [&'static str] = &[Self::NEW_WINDOW_KEY];

    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        Self { open_in_new_window: raw.bool_on(Self::NEW_WINDOW_KEY).unwrap_or(true) }
    }

    pub(crate) fn kind(key: &str) -> Option<UiValueKind> {
        Self::KEYS.contains(&key).then_some(UiValueKind::Boolean)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_window_by_default_and_off_when_written_off() {
        assert!(ExplorerSettings::from_raw(&RawSettings::from_text("")).open_in_new_window);
        let raw = RawSettings::from_text("ceteris_explorer_new_window=0\n");
        assert!(!ExplorerSettings::from_raw(&raw).open_in_new_window);
    }
}
