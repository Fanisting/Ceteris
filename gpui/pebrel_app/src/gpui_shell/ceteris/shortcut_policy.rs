//! Ceteris keyboard policy: in-app shortcuts are off unless the user turns
//! on `ceteris_app_shortcuts` (Ceteris page in Settings).
//!
//! Ceteris red line (docs/键盘交互规范.md, 软件定义书 7.2.2): only the
//! terminal key table belongs to the app (copy, paste, Ctrl+F search, Esc for
//! the top overlay, Ctrl+wheel zoom). Every other key reaches the PTY, so
//! Pebrel's workspace defaults (Ctrl+Shift+T, Ctrl+Tab, Ctrl+K, splits, F2,
//! Ctrl+1..9, ...) are masked with `NoAction` while the switch is off, and the
//! terminal view encodes those keys instead of letting them bubble.
//!
//! The mask is a user-priority source placed before the user's own keybinds,
//! so a shortcut the user binds explicitly in the keymap editor still works.
//!
//! Do not list individual keys here: the key table actions are the authority,
//! and every other workspace default is masked.

use gpui::{App, KeyBinding};

/// Workspace actions that the Ceteris terminal key table owns. Bindings of
/// these actions stay active with the switch off.
const KEY_TABLE_ACTIONS: &[&str] = &[
    "nebula_workspace::CopySelection",
    "nebula_workspace::PasteClipboard",
    // Esc closes the top overlay (the palette is the only one bound here).
    "nebula_workspace::CloseCommandPalette",
    "input::Paste",
];

/// Whether Pebrel's in-app shortcuts are on. Without a settings snapshot
/// (unit tests that never load settings) Pebrel's registration stays as is.
pub(crate) fn app_shortcuts(cx: &App) -> bool {
    #[cfg(test)]
    if let Some(enabled) = TEST_OVERRIDE.with(std::cell::Cell::get) {
        return enabled;
    }
    cx.try_global::<crate::gpui_shell::config::Settings>()
        .is_none_or(|settings| settings.ceteris.sessions.app_shortcuts)
}

/// True when the key table owns this binding.
pub(crate) fn in_key_table(binding: &KeyBinding) -> bool {
    KEY_TABLE_ACTIONS.contains(&binding.action().name())
}

/// `NoAction` masks for every default binding outside the key table, in the
/// default's own context. Empty when the switch is on.
pub(crate) fn masks(defaults: &[KeyBinding], app_shortcuts: bool) -> Vec<KeyBinding> {
    if app_shortcuts {
        return Vec::new();
    }
    defaults
        .iter()
        .filter(|binding| !in_key_table(binding))
        .map(|binding| {
            let combo = binding
                .keystrokes()
                .iter()
                .map(|stroke| stroke.inner().unparse())
                .collect::<Vec<_>>()
                .join(" ");
            let context = binding.predicate().map(|predicate| predicate.to_string());
            KeyBinding::new(&combo, gpui::NoAction, context.as_deref())
        })
        .collect()
}

#[cfg(test)]
thread_local! {
    static TEST_OVERRIDE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Test helper: force the switch for this test thread, whatever settings
/// snapshot the test loads later. Pebrel's own shortcut tests describe
/// Pebrel's defaults, so they turn the switch on.
#[cfg(test)]
pub(crate) fn set_for_test(enabled: bool, _cx: &mut App) {
    TEST_OVERRIDE.with(|cell| cell.set(Some(enabled)));
}

/// Keys the terminal view lets bubble to workspace actions (Ctrl+Shift+T,
/// Ctrl+Tab, Ctrl+Alt+arrows, ...). With the switch off they are encoded for
/// the PTY like any other key.
pub(crate) fn terminal_lets_bubble(cx: &App) -> bool {
    app_shortcuts(cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    gpui::actions!(ceteris_policy_test, [NewTerminal]);

    #[test]
    fn masks_everything_outside_the_key_table_when_off() {
        let defaults = vec![
            KeyBinding::new("ctrl-shift-v", gpui_component::input::Paste, Some("Input")),
            KeyBinding::new("ctrl-shift-t", NewTerminal, None),
            KeyBinding::new("ctrl-tab", NewTerminal, Some("NebulaTerminal")),
        ];
        let masks = masks(&defaults, false);
        assert_eq!(masks.len(), 2);
        assert!(masks.iter().all(|mask| mask.action().as_any().is::<gpui::NoAction>()));
        assert_eq!(masks[0].keystrokes()[0].inner().unparse(), "ctrl-shift-t");
        assert_eq!(masks[1].keystrokes()[0].inner().unparse(), "ctrl-tab");
        assert_eq!(masks[1].predicate().map(|p| p.to_string()).as_deref(), Some("NebulaTerminal"));
    }

    #[test]
    fn masks_nothing_when_on() {
        let defaults = vec![KeyBinding::new("ctrl-shift-t", NewTerminal, None)];
        assert!(masks(&defaults, true).is_empty());
    }
}
