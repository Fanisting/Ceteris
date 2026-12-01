//! Settings of the Ceteris session features: the app shortcut policy and the
//! tab shelf idle timeout.
//!
//! Ceteris keeps every key the terminal key table does not list for the PTY
//! (docs/键盘交互规范.md), so Pebrel's in-app shortcuts (new tab, close tab,
//! Ctrl+Tab, split, palette, ...) are off unless the user turns them on.
//! The shelf puts idle tabs away after a number of hours; 0 means never,
//! which is the default (ADR-036).
//!
//! Do not add per-shortcut keys here; the policy is one switch.

use crate::{RawSettings, UiValueKind};

pub const APP_SHORTCUTS_KEY: &str = "ceteris_app_shortcuts";
pub const SHELVE_IDLE_HOURS_KEY: &str = "ceteris_shelve_idle_hours";
pub const SSH_DROP_UPLOAD_KEY: &str = "ceteris_ssh_drop_upload";

/// Hours a user may pick for the idle shelf: 1, 3, 5 hours or 1, 3, 5 days.
/// Other values in the file are refused so a typo never shelves tabs early.
pub const SHELVE_IDLE_CHOICES: &[u32] = &[0, 1, 3, 5, 24, 72, 120];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionsSettings {
    /// Pebrel's workspace shortcuts outside the Ceteris key table.
    pub app_shortcuts: bool,
    /// Shelve a tab after this many hours without output or keys; 0 = never.
    pub shelve_idle_hours: u32,
    /// Pebrel's upload of files dropped on an SSH pane (off: paths are typed).
    pub ssh_drop_upload: bool,
}

impl Default for SessionsSettings {
    fn default() -> Self {
        Self { app_shortcuts: false, shelve_idle_hours: 0, ssh_drop_upload: false }
    }
}

impl SessionsSettings {
    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        let defaults = Self::default();
        Self {
            app_shortcuts: raw.bool_on(APP_SHORTCUTS_KEY).unwrap_or(defaults.app_shortcuts),
            shelve_idle_hours: raw
                .value(SHELVE_IDLE_HOURS_KEY)
                .and_then(|value| value.trim().parse::<u32>().ok())
                .filter(|hours| SHELVE_IDLE_CHOICES.contains(hours))
                .unwrap_or(defaults.shelve_idle_hours),
            ssh_drop_upload: raw.bool_on(SSH_DROP_UPLOAD_KEY).unwrap_or(defaults.ssh_drop_upload),
        }
    }
}

#[cfg(test)]
pub(crate) const KEYS: &[&str] = &[APP_SHORTCUTS_KEY, SHELVE_IDLE_HOURS_KEY, SSH_DROP_UPLOAD_KEY];

pub(crate) fn ui_value_kind(key: &str) -> Option<UiValueKind> {
    match key {
        APP_SHORTCUTS_KEY | SSH_DROP_UPLOAD_KEY => Some(UiValueKind::Boolean),
        SHELVE_IDLE_HOURS_KEY => Some(UiValueKind::Number),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_keep_shortcuts_off_and_never_shelve() {
        let parsed = SessionsSettings::from_raw(&RawSettings::from_text(""));
        assert!(!parsed.app_shortcuts);
        assert_eq!(parsed.shelve_idle_hours, 0);
        assert!(!parsed.ssh_drop_upload);
    }

    #[test]
    fn parses_switch_and_allowed_hours() {
        let raw =
            RawSettings::from_text("ceteris_app_shortcuts=true\nceteris_shelve_idle_hours=72\n");
        let parsed = SessionsSettings::from_raw(&raw);
        assert!(parsed.app_shortcuts);
        assert_eq!(parsed.shelve_idle_hours, 72);
    }

    #[test]
    fn refuses_hours_outside_the_choices() {
        for value in ["2", "-1", "abc", "9999"] {
            let raw = RawSettings::from_text(&format!("ceteris_shelve_idle_hours={value}\n"));
            assert_eq!(SessionsSettings::from_raw(&raw).shelve_idle_hours, 0, "{value}");
        }
    }

    #[test]
    fn every_key_has_a_kind() {
        for key in KEYS {
            assert!(ui_value_kind(key).is_some(), "{key}");
        }
    }
}
