//! Settings row of `auto-compact` on the Ceteris page: the context size at
//! which `/compact` is sent, with minus and plus buttons. Minus at the smallest
//! size turns it off.
//!
//! Do not add behaviour here; see `terminal/view/ceteris_auto_compact.rs`.

use gpui::InteractiveElement as _;
use gpui::{
    AnyElement, ClickEvent, Context, IntoElement as _, ParentElement as _, Styled as _, Window,
    div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{Disableable as _, IconName, h_flex};
use pebrel_settings::ceteris::auto_compact::{AutoCompactSettings, MAX_TOKENS};

use crate::gpui_shell::settings_pane::SettingsPane;
use crate::i18n::Message;

pub(crate) fn rows(
    pane: &mut SettingsPane,
    _window: &mut Window,
    cx: &mut Context<SettingsPane>,
) -> Vec<AnyElement> {
    let language = crate::gpui_shell::config::ui_language(cx);
    let current = pane.runtime.ceteris.auto_compact;
    let value = match current.threshold {
        Some(tokens) => format!("{}k", tokens / 1000),
        None => language.text(Message::CeterisAutoCompactOff).to_owned(),
    };
    let step = |up: bool| {
        move |pane: &mut SettingsPane,
              _: &ClickEvent,
              _: &mut Window,
              cx: &mut Context<SettingsPane>| {
            let next = pane.runtime.ceteris.auto_compact.stepped(up);
            pane.persist(&[(AutoCompactSettings::TOKENS_KEY, next.settings_value())], cx);
        }
    };
    let stepper = h_flex()
        .items_center()
        .gap(px(4.0))
        .child(
            Button::new("ceteris-auto-compact-less")
                .debug_selector(|| "ceteris-auto-compact-less".to_owned())
                .icon(IconName::Minus)
                .ghost()
                .disabled(current.threshold.is_none())
                .on_click(cx.listener(step(false))),
        )
        .child(div().w(px(64.0)).text_center().child(value))
        .child(
            Button::new("ceteris-auto-compact-more")
                .debug_selector(|| "ceteris-auto-compact-more".to_owned())
                .icon(IconName::Plus)
                .ghost()
                .disabled(current.threshold == Some(MAX_TOKENS))
                .on_click(cx.listener(step(true))),
        );
    let row = pane
        .row_with_reset(
            language.text(Message::CeterisAutoCompactLabel),
            language.text(Message::CeterisAutoCompactDescription),
            current != AutoCompactSettings::default(),
            |pane, _, cx| {
                let off = AutoCompactSettings::default().settings_value();
                pane.persist(&[(AutoCompactSettings::TOKENS_KEY, off)], cx);
            },
            stepper,
            cx,
        )
        .into_any_element();
    vec![row]
}
