//! Settings rows of the Ceteris agent notices: done notifications (ADR-048),
//! Pebrel's notifications for every agent, the AI voice (ADR-057) and
//! celebrations (ADR-027). Fields live in `pebrel_settings::ceteris::agent_notices`.
//! The voice cards, model row and test notification are drawn by `voice_cards.rs`.
//!
//! Writes go through `SettingsPane::switch_row` and `SettingsPane::persist`,
//! which save the key and reload every window; do not write files here.

use gpui::{AnyElement, Context, IntoElement as _, Window};
use pebrel_settings::RuntimeSettings;
use pebrel_settings::ceteris::agent_notices as keys;

use crate::gpui_shell::settings_pane::SettingsPane;
use crate::i18n::Message;

pub(crate) fn rows(
    pane: &mut SettingsPane,
    window: &mut Window,
    cx: &mut Context<SettingsPane>,
) -> Vec<AnyElement> {
    let language = crate::gpui_shell::config::ui_language(cx);
    let current = pane.runtime.ceteris.agent_notices.clone();
    let rows: [(&'static str, Message, Message, bool); 6] = [
        (
            keys::NOTIFY_ENABLED,
            Message::CeterisNoticesSettingsNotifyLabel,
            Message::CeterisNoticesSettingsNotifyDescription,
            current.notify_enabled,
        ),
        (
            keys::NOTIFY_ALL_AGENTS,
            Message::CeterisNoticesSettingsAllAgentsLabel,
            Message::CeterisNoticesSettingsAllAgentsDescription,
            current.notify_all_agents,
        ),
        (
            keys::VOICE_ENABLED,
            Message::CeterisNoticesSettingsVoiceLabel,
            Message::CeterisNoticesSettingsVoiceDescription,
            current.voice_enabled,
        ),
        (
            keys::VOICE_INCLUDE_ANSWER,
            Message::CeterisNoticesSettingsIncludeAnswerLabel,
            Message::CeterisNoticesSettingsIncludeAnswerDescription,
            current.voice_include_answer,
        ),
        (
            keys::CELEBRATIONS,
            Message::CeterisNoticesSettingsCelebrationsLabel,
            Message::CeterisNoticesSettingsCelebrationsDescription,
            current.celebrations,
        ),
        (
            keys::PEBBLE,
            Message::CeterisNoticesSettingsPebbleLabel,
            Message::CeterisNoticesSettingsPebbleDescription,
            current.pebble,
        ),
    ];
    let mut rows: Vec<AnyElement> = rows
        .into_iter()
        .map(|(key, label, description, checked)| {
            pane.switch_row(key, language.text(label), language.text(description), checked, cx)
                .into_any_element()
        })
        .collect();
    // Electron order: the switches of the voice, then its cards and model
    // (only while the voice is on), and the test notification last.
    if current.voice_enabled {
        let model = super::voice_cards::model_row(pane, window, cx);
        rows.insert(4, model);
        rows.insert(4, super::voice_cards::voice_block(pane, cx));
    }
    rows.insert(rows.len() - 2, super::voice_cards::test_row(pane, cx));
    rows
}

/// Reset markers of the boolean keys above.
pub(crate) fn setting_override(
    key: &str,
    current: &RuntimeSettings,
    defaults: &RuntimeSettings,
) -> Option<(bool, String)> {
    let (current, defaults) = (&current.ceteris.agent_notices, &defaults.ceteris.agent_notices);
    let flag = |current: bool, default: bool| {
        Some((current != default, String::from(if default { "1" } else { "0" })))
    };
    match key {
        keys::NOTIFY_ENABLED => flag(current.notify_enabled, defaults.notify_enabled),
        keys::NOTIFY_ALL_AGENTS => flag(current.notify_all_agents, defaults.notify_all_agents),
        keys::VOICE_ENABLED => flag(current.voice_enabled, defaults.voice_enabled),
        keys::VOICE_INCLUDE_ANSWER => {
            flag(current.voice_include_answer, defaults.voice_include_answer)
        },
        keys::CELEBRATIONS => flag(current.celebrations, defaults.celebrations),
        keys::PEBBLE => flag(current.pebble, defaults.pebble),
        _ => None,
    }
}
