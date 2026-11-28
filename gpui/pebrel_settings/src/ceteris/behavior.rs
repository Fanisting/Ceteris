//! Ceteris behaviour settings that Pebrel has no equivalent for (Electron
//! `settings.json` `behavior` and `shell` groups). Defaults match the Electron
//! defaults in `src/main/settings-manager.ts`.

use crate::RawSettings;

pub const RIGHT_CLICK_KEY: &str = "ceteris_terminal_right_click";
pub const CONFIRM_ON_QUIT_KEY: &str = "ceteris_confirm_on_quit";
pub const BRACKETED_PASTE_KEY: &str = "ceteris_bracketed_paste";
pub const NEW_TERMINAL_SHELL_KEY: &str = "ceteris_new_terminal_shell";
pub const LAST_USED_SHELL_KEY: &str = "ceteris_last_used_shell";

/// What a plain right click in a terminal does. Ctrl+right click always opens
/// the menu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RightClickAction {
    /// Open the terminal context menu (Electron default).
    #[default]
    Menu,
    /// Copy the selection, or paste when nothing is selected.
    Paste,
}

impl RightClickAction {
    pub const VALUES: &'static [&'static str] = &["menu", "paste"];

    pub fn from_settings(value: &str) -> Option<Self> {
        match value.trim() {
            value if value.eq_ignore_ascii_case("menu") => Some(Self::Menu),
            value if value.eq_ignore_ascii_case("paste") => Some(Self::Paste),
            _ => None,
        }
    }

    pub fn settings_value(self) -> &'static str {
        match self {
            Self::Menu => "menu",
            Self::Paste => "paste",
        }
    }
}

/// Which shell a new terminal tab starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NewTerminalShell {
    /// The default shell from the Shell setting.
    #[default]
    Default,
    /// The shell of the last terminal the user opened.
    LastUsed,
}

impl NewTerminalShell {
    pub const VALUES: &'static [&'static str] = &["default", "last-used"];

    pub fn from_settings(value: &str) -> Option<Self> {
        match value.trim() {
            value if value.eq_ignore_ascii_case("default") => Some(Self::Default),
            value if value.eq_ignore_ascii_case("last-used") => Some(Self::LastUsed),
            _ => None,
        }
    }

    pub fn settings_value(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::LastUsed => "last-used",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BehaviorSettings {
    pub right_click: RightClickAction,
    /// Ask before quitting while terminals are still running.
    pub confirm_on_quit: bool,
    /// Wrap pastes in bracketed paste markers when the program asks for them.
    pub bracketed_paste: bool,
    pub new_terminal_shell: NewTerminalShell,
    /// Shell id of the last terminal opened, used by `NewTerminalShell::LastUsed`.
    pub last_used_shell: Option<String>,
}

impl Default for BehaviorSettings {
    fn default() -> Self {
        Self {
            right_click: RightClickAction::default(),
            confirm_on_quit: true,
            bracketed_paste: true,
            new_terminal_shell: NewTerminalShell::default(),
            last_used_shell: None,
        }
    }
}

impl BehaviorSettings {
    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        let defaults = Self::default();
        Self {
            right_click: raw
                .value(RIGHT_CLICK_KEY)
                .and_then(RightClickAction::from_settings)
                .unwrap_or(defaults.right_click),
            confirm_on_quit: raw.bool_on(CONFIRM_ON_QUIT_KEY).unwrap_or(defaults.confirm_on_quit),
            bracketed_paste: raw.bool_on(BRACKETED_PASTE_KEY).unwrap_or(defaults.bracketed_paste),
            new_terminal_shell: raw
                .value(NEW_TERMINAL_SHELL_KEY)
                .and_then(NewTerminalShell::from_settings)
                .unwrap_or(defaults.new_terminal_shell),
            last_used_shell: raw
                .value(LAST_USED_SHELL_KEY)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned),
        }
    }
}

/// Keys "Restore defaults" removes. The last used shell is history, not a
/// preference, so it is kept.
pub(crate) const RESET_KEYS: &[&str] =
    &[RIGHT_CLICK_KEY, CONFIRM_ON_QUIT_KEY, BRACKETED_PASTE_KEY, NEW_TERMINAL_SHELL_KEY];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_electron_build() {
        let parsed = BehaviorSettings::from_raw(&RawSettings::from_text(""));
        assert_eq!(parsed, BehaviorSettings::default());
        assert_eq!(parsed.right_click, RightClickAction::Menu);
        assert!(parsed.confirm_on_quit && parsed.bracketed_paste);
        assert_eq!(parsed.new_terminal_shell, NewTerminalShell::Default);
    }

    #[test]
    fn values_round_trip_and_invalid_values_fall_back() {
        let parsed = BehaviorSettings::from_raw(&RawSettings::from_text(
            "ceteris_terminal_right_click=Paste\nceteris_confirm_on_quit=0\n\
             ceteris_bracketed_paste=off\nceteris_new_terminal_shell=last-used\n\
             ceteris_last_used_shell= pwsh \n",
        ));
        assert_eq!(parsed.right_click, RightClickAction::Paste);
        assert!(!parsed.confirm_on_quit && !parsed.bracketed_paste);
        assert_eq!(parsed.new_terminal_shell, NewTerminalShell::LastUsed);
        assert_eq!(parsed.last_used_shell.as_deref(), Some("pwsh"));
        for value in RightClickAction::VALUES {
            let action = RightClickAction::from_settings(value).unwrap();
            assert_eq!(action.settings_value(), *value);
        }
        for value in NewTerminalShell::VALUES {
            let shell = NewTerminalShell::from_settings(value).unwrap();
            assert_eq!(shell.settings_value(), *value);
        }
        let invalid = BehaviorSettings::from_raw(&RawSettings::from_text(
            "ceteris_terminal_right_click=middle\nceteris_new_terminal_shell=\n",
        ));
        assert_eq!(invalid.right_click, RightClickAction::Menu);
        assert_eq!(invalid.new_terminal_shell, NewTerminalShell::Default);
    }
}
