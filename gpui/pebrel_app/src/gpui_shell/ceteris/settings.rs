//! Settings rows of Ceteris features, shown on the "Ceteris" settings page
//! (route `ceteris`, `navigation::CETERIS_SECTION`).
//!
//! To add rows: write `fn rows(pane, window, cx) -> Vec<AnyElement>` in the
//! feature's own file (use the `ceteris_*_row` builders in
//! `settings_pane/ceteris_rows.rs`) and append it to [`ROWS`] with a
//! `ceteris.search.<feature>` message of the words people would search for
//! (English and Chinese both filled). Add reset markers for its keys to
//! [`setting_override`]. The page stays hidden while [`ROWS`] is empty.
//!
//! Search: the settings search finds this page when a query matches a
//! feature's words and no Pebrel page (Pebrel's routes keep priority), and
//! while a query is typed the page shows only the features it matches (all
//! of them when it names the page itself or matches no feature).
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

/// Registered features, in page order, each with its search words. Append
/// one entry per feature.
static ROWS: &[(RowsFn, Message)] = &[
    (super::next_prompt::rows, Message::CeterisSearchNextPrompt),
    (super::agent_titles::rows, Message::CeterisSearchAgentTitles),
    (super::name_commands::rows, Message::CeterisSearchNameCommands),
    (super::auto_compact::rows, Message::CeterisSearchAutoCompact),
    (super::update_notice::rows, Message::CeterisSearchUpdateNotice),
    (super::agent_updates::rows, Message::CeterisSearchAgentUpdates),
    (super::profile::rows, Message::CeterisSearchProfile),
    (super::agent_notices_settings::rows, Message::CeterisSearchAgentNotices),
    (super::sessions_settings::rows, Message::CeterisSearchSessions),
    (super::look::rows, Message::CeterisSearchLook),
    (super::explorer_menu::rows, Message::CeterisSearchExplorerMenu),
    (super::extensions::rows, Message::CeterisSearchExtensions),
    (super::template_editor::rows, Message::CeterisSearchTemplates),
    (behavior_rows, Message::CeterisSearchBehavior),
    (super::electron_import::rows, Message::CeterisSearchElectronImport),
    (super::archive::rows, Message::CeterisSearchArchive),
    (super::data_bundle::rows, Message::CeterisSearchDataBundle),
    (super::link_settings::rows, Message::CeterisLinkSearch),
    (super::remote_setup::rows, Message::CeterisSearchRemoteSetup),
];

/// Whether `query` matches any feature's words, for the settings search to
/// find this page when no Pebrel page matches.
pub(crate) fn query_matches(query: &str, language: crate::display::UiLanguage) -> bool {
    ROWS.iter().any(|(_, words)| matches(query, &words_of(*words, language)))
}

fn words_of(words: Message, language: crate::display::UiLanguage) -> String {
    use crate::display::UiLanguage;
    format!(
        "{} {} {}",
        UiLanguage::EnUs.text(words),
        UiLanguage::ZhCn.text(words),
        language.text(words)
    )
    .to_lowercase()
}

/// Whether every word of `query` appears in `haystack` (lower case).
fn matches(query: &str, haystack: &str) -> bool {
    let query = query.trim().to_lowercase();
    !query.is_empty() && query.split_whitespace().all(|token| haystack.contains(token))
}

/// Which features to show for `query`: all of them while it is empty, names
/// the page itself ("Ceteris") or matches no feature, else the matching ones.
fn shown(query: &str, language: crate::display::UiLanguage) -> Vec<bool> {
    if matches(query, &words_of(Message::CeterisSettingsSearchTerms, language)) {
        return vec![true; ROWS.len()];
    }
    let hits: Vec<bool> =
        ROWS.iter().map(|(_, words)| matches(query, &words_of(*words, language))).collect();
    if hits.iter().any(|hit| *hit) { hits } else { vec![true; ROWS.len()] }
}

/// The page is only listed when at least one feature has rows.
pub(crate) fn has_rows() -> bool {
    !ROWS.is_empty()
}

pub(crate) fn section(
    pane: &mut SettingsPane,
    window: &mut Window,
    cx: &mut Context<SettingsPane>,
) -> gpui::Div {
    let language = crate::gpui_shell::config::ui_language(cx);
    let query = pane.search_query(cx);
    let shown = shown(&query, language);
    v_flex().w_full().gap_4().children(
        ROWS.iter()
            .zip(shown)
            .filter(|(_, show)| *show)
            .flat_map(|((rows, _), _)| rows(pane, window, cx)),
    )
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

    #[test]
    fn search_finds_a_feature_by_its_words_in_either_language() {
        use crate::display::UiLanguage;
        let en = super::shown("environment variables", UiLanguage::EnUs);
        let templates = super::ROWS
            .iter()
            .position(|(_, words)| {
                *words as usize == super::Message::CeterisSearchTemplates as usize
            })
            .unwrap();
        assert!(en[templates], "the template list matches its words");
        assert!(en.iter().filter(|hit| **hit).count() < en.len(), "others are hidden");
        let zh = super::shown("启动模板", UiLanguage::EnUs);
        assert!(zh[templates], "Chinese words match whatever the UI language");
        assert!(super::shown("ceteris", UiLanguage::EnUs).iter().all(|hit| *hit));
        assert!(super::query_matches("admin shell", UiLanguage::EnUs));
        assert!(!super::query_matches("no such words", UiLanguage::EnUs));
    }
}
