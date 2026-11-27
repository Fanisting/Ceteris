//! Settings rows of Ceteris features, shown on the "Ceteris" settings page
//! (route `ceteris`, `navigation::CETERIS_SECTION`).
//!
//! To add rows: write `fn rows(pane, window, cx) -> Vec<AnyElement>` in the
//! feature's own file (use the pane's row builders such as `switch_row`) and
//! append it to [`ROWS`]. Add reset markers for its keys to
//! [`setting_override`]. The page stays hidden while [`ROWS`] is empty.
//!
//! Do not edit `settings_pane.rs` or `settings_pane/overrides.rs` for Ceteris
//! keys; both delegate here.

use gpui::{AnyElement, Context, ParentElement as _, Styled as _, Window};
use gpui_component::v_flex;
use pebrel_settings::RuntimeSettings;

use crate::gpui_shell::settings_pane::SettingsPane;

/// Renders one feature's rows on the Ceteris settings page.
pub(crate) type RowsFn =
    fn(&mut SettingsPane, &mut Window, &mut Context<SettingsPane>) -> Vec<AnyElement>;

/// Registered features, in page order. Append one entry per feature.
static ROWS: &[RowsFn] = &[super::agent_notices_settings::rows];

/// The page is only listed when at least one feature has rows.
pub(crate) fn has_rows() -> bool {
    !ROWS.is_empty()
}

pub(crate) fn section(
    pane: &mut SettingsPane,
    window: &mut Window,
    cx: &mut Context<SettingsPane>,
) -> gpui::Div {
    v_flex().w_full().gap_4().children(ROWS.iter().flat_map(|rows| rows(pane, window, cx)))
}

/// Reset marker for a Ceteris key: whether `current` differs from `defaults`
/// and the value the reset button writes back. `None` means the key has no
/// marker. Add one arm per key, reading `current.ceteris` and
/// `defaults.ceteris`.
pub(crate) fn setting_override(
    key: &str,
    current: &RuntimeSettings,
    defaults: &RuntimeSettings,
) -> Option<(bool, String)> {
    super::agent_notices_settings::setting_override(key, current, defaults)
}

#[cfg(test)]
mod tests {
    #[test]
    fn pebrel_keys_have_no_ceteris_reset_marker() {
        let defaults = pebrel_settings::RuntimeSettings::from_raw(&Default::default());
        assert_eq!(super::setting_override("theme", &defaults, &defaults), None);
    }
}
