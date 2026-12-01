//! Settings rows of the Ceteris session features: the in-app shortcut switch
//! and the idle shelf timeout. Fields live in
//! `pebrel_settings::ceteris::sessions`.
//!
//! Do not add behaviour here; consumers read `Settings::ceteris.sessions`.

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    SharedString, Styled as _, Window,
};
use gpui_component::{
    Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
};
use pebrel_settings::ceteris::sessions::{
    APP_SHORTCUTS_KEY, SHELVE_IDLE_CHOICES, SHELVE_IDLE_HOURS_KEY, SSH_DROP_UPLOAD_KEY,
    SessionsSettings,
};

use crate::gpui_shell::settings_pane::SettingsPane;
use crate::i18n::Message;

fn hours_label(hours: u32) -> Message {
    match hours {
        0 => Message::CeterisSessionsShelfNever,
        1 => Message::CeterisSessionsShelfOneHour,
        3 => Message::CeterisSessionsShelfThreeHours,
        5 => Message::CeterisSessionsShelfFiveHours,
        24 => Message::CeterisSessionsShelfOneDay,
        72 => Message::CeterisSessionsShelfThreeDays,
        120 => Message::CeterisSessionsShelfFiveDays,
        other => unreachable!("shelf hours {other} is not in SHELVE_IDLE_CHOICES"),
    }
}

pub(crate) fn rows(
    pane: &mut SettingsPane,
    _window: &mut Window,
    cx: &mut Context<SettingsPane>,
) -> Vec<AnyElement> {
    let language = crate::gpui_shell::config::ui_language(cx);
    let current = pane.runtime.ceteris.sessions.clone();
    let shortcuts = pane
        .switch_row(
            APP_SHORTCUTS_KEY,
            language.text(Message::CeterisSessionsAppShortcutsLabel),
            language.text(Message::CeterisSessionsAppShortcutsDescription),
            current.app_shortcuts,
            cx,
        )
        .into_any_element();

    let choices = h_flex().gap_1().children(SHELVE_IDLE_CHOICES.iter().map(|&hours| {
        Button::new(SharedString::from(format!("ceteris-shelf-hours-{hours}")))
            .debug_selector(move || format!("ceteris-shelf-hours-{hours}"))
            .small()
            .ghost()
            .label(language.text(hours_label(hours)))
            .selected(current.shelve_idle_hours == hours)
            .on_click(cx.listener(move |pane, _, _, cx| {
                pane.persist(&[(SHELVE_IDLE_HOURS_KEY, hours.to_string())], cx);
            }))
    }));
    let default_hours = SessionsSettings::default().shelve_idle_hours;
    let shelf = pane
        .row_with_reset(
            language.text(Message::CeterisSessionsShelfIdleLabel),
            language.text(Message::CeterisSessionsShelfIdleDescription),
            current.shelve_idle_hours != default_hours,
            move |pane, _, cx| {
                pane.persist(&[(SHELVE_IDLE_HOURS_KEY, default_hours.to_string())], cx);
            },
            choices,
            cx,
        )
        .into_any_element();
    let ssh_upload = pane
        .switch_row(
            SSH_DROP_UPLOAD_KEY,
            language.text(Message::CeterisSessionsSshDropUploadLabel),
            language.text(Message::CeterisSessionsSshDropUploadDescription),
            current.ssh_drop_upload,
            cx,
        )
        .into_any_element();
    vec![shortcuts, shelf, ssh_upload]
}

/// Reset markers for the switches (the shelf row draws its own).
pub(crate) fn setting_override(
    key: &str,
    current: &pebrel_settings::RuntimeSettings,
    defaults: &pebrel_settings::RuntimeSettings,
) -> Option<(bool, String)> {
    match key {
        APP_SHORTCUTS_KEY => {
            let value = current.ceteris.sessions.app_shortcuts;
            let default = defaults.ceteris.sessions.app_shortcuts;
            Some((value != default, (default as u8).to_string()))
        },
        SSH_DROP_UPLOAD_KEY => {
            let value = current.ceteris.sessions.ssh_drop_upload;
            let default = defaults.ceteris.sessions.ssh_drop_upload;
            Some((value != default, (default as u8).to_string()))
        },
        _ => None,
    }
}
