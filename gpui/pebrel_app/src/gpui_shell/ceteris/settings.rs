//! Settings rows of Ceteris features, shown on the "Ceteris" settings page
//! (route `ceteris`, `navigation::CETERIS_SECTION`).
//!
//! To add rows: write `fn rows(pane, window, cx) -> Vec<AnyElement>` in the
//! feature's own file (use the pane's row builders such as `switch_row`) and
//! append it to [`ROWS`] with a `ceteris.search.<feature>` message of the
//! words people would search for (English and Chinese both filled). Add reset
//! markers for its keys to [`setting_override`]. The page stays hidden while
//! [`ROWS`] is empty.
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

use crate::i18n::Message;

use crate::gpui_shell::settings_pane::SettingsPane;

/// Renders one feature's rows on the Ceteris settings page.
pub(crate) type RowsFn =
    fn(&mut SettingsPane, &mut Window, &mut Context<SettingsPane>) -> Vec<AnyElement>;

/// Registered features, in page order, each with its search words. Append
/// one entry per feature.
static ROWS: &[(RowsFn, Message)] = &[
    (super::next_prompt::rows, Message::CeterisSearchNextPrompt),
    (super::agent_titles::rows, Message::CeterisSearchAgentTitles),
    (super::name_commands::rows, Message::CeterisSearchNameCommands),
    (super::update_notice::rows, Message::CeterisSearchUpdateNotice),
    (super::agent_updates::rows, Message::CeterisSearchAgentUpdates),
    (super::profile::rows, Message::CeterisSearchProfile),
    (super::agent_notices_settings::rows, Message::CeterisSearchAgentNotices),
    (super::look::rows, Message::CeterisSearchLook),
    (super::extensions::rows, Message::CeterisSearchExtensions),
    (super::template_editor::rows, Message::CeterisSearchTemplates),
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
        _ => super::agent_notices_settings::setting_override(key, current, defaults),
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
