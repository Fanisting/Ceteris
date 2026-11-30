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
static ROWS: &[RowsFn] = &[
    super::next_prompt::rows,
    super::agent_titles::rows,
    super::name_commands::rows,
    super::update_notice::rows,
    super::agent_updates::rows,
    super::profile::rows,
    super::agent_notices_settings::rows,
    super::sessions_settings::rows,
    super::look::rows,
    super::extensions::rows,
    super::template_editor::rows,
];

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
    use pebrel_settings::ceteris::agent_titles::AgentTitleSettings;
    use pebrel_settings::ceteris::name_commands::NameCommandSettings;
    use pebrel_settings::ceteris::next_prompt::NextPromptSettings;
    use pebrel_settings::ceteris::updates::UpdateSettings;
    let (now, base) = (&current.ceteris, &defaults.ceteris);
    let flag = |a: bool, b: bool| Some((a != b, (b as u8).to_string()));
    match key {
        NextPromptSettings::NATIVE_KEY => flag(now.next_prompt.native, base.next_prompt.native),
        AgentTitleSettings::AI_KEY => flag(now.agent_titles.ai, base.agent_titles.ai),
        NameCommandSettings::ENABLED_KEY => {
            flag(now.name_commands.enabled, base.name_commands.enabled)
        },
        UpdateSettings::CHECK_CETERIS_KEY => {
            flag(now.updates.check_ceteris, base.updates.check_ceteris)
        },
        UpdateSettings::CHECK_AGENTS_KEY => {
            flag(now.updates.check_agents, base.updates.check_agents)
        },
        UpdateSettings::AUTO_UPDATE_AGENTS_KEY => {
            flag(now.updates.auto_update_agents, base.updates.auto_update_agents)
        },
        _ => super::agent_notices_settings::setting_override(key, current, defaults)
            .or_else(|| super::sessions_settings::setting_override(key, current, defaults)),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn page_is_listed_once_a_feature_registers_rows() {
        assert!(super::has_rows());
        let defaults = pebrel_settings::RuntimeSettings::from_raw(&Default::default());
        assert_eq!(super::setting_override("theme", &defaults, &defaults), None);
    }
}
