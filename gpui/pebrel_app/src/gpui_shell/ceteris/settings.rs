//! Settings rows of Ceteris features, shown on the "Ceteris" settings page
//! (route `ceteris`, `navigation::CETERIS_SECTION`).
//!
//! To add rows: write `fn rows(pane, window, cx) -> Vec<AnyElement>` in the
//! feature's own file (use the `ceteris_*_row` builders in
//! `settings_pane/ceteris_rows.rs`) and append it to [`ROWS`]. Add reset
//! markers for its keys to [`setting_override`]. The page stays hidden while
//! [`ROWS`] is empty.
//!
//! Do not edit `settings_pane.rs` or `settings_pane/overrides.rs` for Ceteris
//! keys; both delegate here.

use gpui::{AnyElement, Context, ParentElement as _, Styled as _, Window};
use gpui_component::v_flex;
use pebrel_settings::RuntimeSettings;
use pebrel_settings::ceteris::behavior::{
    BRACKETED_PASTE_KEY, CONFIRM_ON_QUIT_KEY, NEW_TERMINAL_SHELL_KEY, RIGHT_CLICK_KEY,
};
use pebrel_settings::ceteris::logs::LOG_LEVEL_KEY;

use crate::gpui_shell::settings_pane::SettingsPane;
use crate::i18n::Message;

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
    behavior_rows,
    super::electron_import::rows,
    super::archive::rows,
    super::data_bundle::rows,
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

/// Terminal and app behaviour carried over from the Electron build.
fn behavior_rows(
    pane: &mut SettingsPane,
    _window: &mut Window,
    cx: &mut Context<SettingsPane>,
) -> Vec<AnyElement> {
    let language = crate::gpui_shell::config::ui_language(cx);
    let settings = pane.ceteris_settings().clone();
    let text = |message| language.text(message);
    vec![
        pane.ceteris_choice_row(
            RIGHT_CLICK_KEY,
            text(Message::CeterisSettingsRightClickLabel),
            text(Message::CeterisSettingsRightClickDescription),
            &[
                ("menu", text(Message::CeterisSettingsRightClickMenu)),
                ("paste", text(Message::CeterisSettingsRightClickPaste)),
            ],
            settings.behavior.right_click.settings_value(),
            cx,
        ),
        pane.ceteris_switch_row(
            BRACKETED_PASTE_KEY,
            text(Message::CeterisSettingsBracketedPasteLabel),
            text(Message::CeterisSettingsBracketedPasteDescription),
            settings.behavior.bracketed_paste,
            cx,
        ),
        pane.ceteris_choice_row(
            NEW_TERMINAL_SHELL_KEY,
            text(Message::CeterisSettingsNewTerminalShellLabel),
            text(Message::CeterisSettingsNewTerminalShellDescription),
            &[
                ("default", text(Message::CeterisSettingsNewTerminalShellDefault)),
                ("last-used", text(Message::CeterisSettingsNewTerminalShellLastUsed)),
            ],
            settings.behavior.new_terminal_shell.settings_value(),
            cx,
        ),
        pane.ceteris_switch_row(
            CONFIRM_ON_QUIT_KEY,
            text(Message::CeterisSettingsConfirmOnQuitLabel),
            text(Message::CeterisSettingsConfirmOnQuitDescription),
            settings.behavior.confirm_on_quit,
            cx,
        ),
        pane.ceteris_choice_row(
            LOG_LEVEL_KEY,
            text(Message::CeterisSettingsLogLevelLabel),
            text(Message::CeterisSettingsLogLevelDescription),
            &[
                ("info", text(Message::CeterisSettingsLogLevelInfo)),
                ("debug", text(Message::CeterisSettingsLogLevelDebug)),
            ],
            settings.log_level.settings_value(),
            cx,
        ),
    ]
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
        RIGHT_CLICK_KEY => Some((
            now.behavior.right_click != base.behavior.right_click,
            base.behavior.right_click.settings_value().to_owned(),
        )),
        BRACKETED_PASTE_KEY => flag(now.behavior.bracketed_paste, base.behavior.bracketed_paste),
        CONFIRM_ON_QUIT_KEY => flag(now.behavior.confirm_on_quit, base.behavior.confirm_on_quit),
        NEW_TERMINAL_SHELL_KEY => Some((
            now.behavior.new_terminal_shell != base.behavior.new_terminal_shell,
            base.behavior.new_terminal_shell.settings_value().to_owned(),
        )),
        LOG_LEVEL_KEY => {
            Some((now.log_level != base.log_level, base.log_level.settings_value().to_owned()))
        },
        _ => super::agent_notices_settings::setting_override(key, current, defaults)
            .or_else(|| super::sessions_settings::setting_override(key, current, defaults)),
    }
}

#[cfg(test)]
mod tests {
    use pebrel_settings::{RawSettings, RuntimeSettings};

    #[test]
    fn page_is_listed_once_a_feature_registers_rows() {
        assert!(super::has_rows());
        let defaults = pebrel_settings::RuntimeSettings::from_raw(&Default::default());
        assert_eq!(super::setting_override("theme", &defaults, &defaults), None);
    }

    #[test]
    fn reset_markers_follow_changed_behavior_keys() {
        let defaults = RuntimeSettings::from_raw(&RawSettings::default());
        let changed = RuntimeSettings::from_raw(&RawSettings::from_text(
            "ceteris_terminal_right_click=paste
ceteris_confirm_on_quit=0
",
        ));
        assert_eq!(super::setting_override("theme", &defaults, &defaults), None);
        assert_eq!(
            super::setting_override("ceteris_terminal_right_click", &changed, &defaults),
            Some((true, "menu".to_owned()))
        );
        assert_eq!(
            super::setting_override("ceteris_confirm_on_quit", &changed, &defaults),
            Some((true, "1".to_owned()))
        );
        assert_eq!(
            super::setting_override("ceteris_bracketed_paste", &changed, &defaults),
            Some((false, "1".to_owned()))
        );
    }
}
