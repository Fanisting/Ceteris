//! Settings rows of the Ceteris agent notices: done notifications (ADR-048),
//! Pebrel's notifications for every agent, the AI voice (ADR-057) and
//! celebrations (ADR-027). Fields live in `pebrel_settings::ceteris::agent_notices`.
//!
//! Writes go through `SettingsPane::switch_row` and `SettingsPane::persist`,
//! which save the key and reload every window; do not write files here.

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Styled as _, Window,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{Sizable as _, h_flex};
use pebrel_settings::RuntimeSettings;
use pebrel_settings::ceteris::agent_notices::{self as keys, NoticeVoice};

use crate::gpui_shell::settings_pane::SettingsPane;
use crate::i18n::Message;

pub(crate) fn rows(
    pane: &mut SettingsPane,
    _window: &mut Window,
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
    // The voice picker follows the two voice switches (rows 2 and 3).
    rows.insert(4, voice_picker(pane, current.voice, language, cx));
    rows
}

fn voice_name(voice: NoticeVoice) -> Message {
    match voice {
        NoticeVoice::Mascot => Message::CeterisNoticesVoiceMascot,
        NoticeVoice::Nudge => Message::CeterisNoticesVoiceNudge,
        NoticeVoice::Cat => Message::CeterisNoticesVoiceCat,
        NoticeVoice::Quest => Message::CeterisNoticesVoiceQuest,
        NoticeVoice::Stickers => Message::CeterisNoticesVoiceStickers,
    }
}

/// Five buttons, A to E, the chosen one filled.
fn voice_picker(
    pane: &SettingsPane,
    chosen: NoticeVoice,
    language: crate::i18n::UiLanguage,
    cx: &mut Context<SettingsPane>,
) -> AnyElement {
    let buttons = NoticeVoice::ALL.into_iter().zip('A'..='E').map(|(voice, letter)| {
        let button = Button::new(voice.id())
            .debug_selector(move || format!("ceteris-voice-{}", voice.id()))
            .label(format!("{letter} {}", language.text(voice_name(voice))))
            .small()
            .on_click(cx.listener(move |pane, _, _, cx| {
                pane.persist(&[(keys::VOICE, voice.id().to_owned())], cx);
            }));
        if voice == chosen { button.primary() } else { button.ghost() }
    });
    pane.row(
        language.text(Message::CeterisNoticesSettingsVoicePickLabel),
        language.text(Message::CeterisNoticesSettingsVoicePickDescription),
        h_flex().gap_1().flex_wrap().children(buttons),
        cx,
    )
    .into_any_element()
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
