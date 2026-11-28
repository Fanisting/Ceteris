//! Settings rows of `next-prompt` and `frequent-prompts` on the Ceteris page:
//! delivery choice (chip or the agents' native slot), the running cost of
//! suggestion and title calls with a reset, and the user's frequent prompts.
//!
//! Provider, model and key are set on Pebrel's Providers page; this page
//! does not repeat them. The chip itself is drawn by
//! `terminal/view/ceteris_prompting.rs`.
//!
//! Do not call the network here; reading the cost file and history tails is
//! small local I/O and happens on render of the settings page only.

use gpui::{AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _, Window, div};
use gpui_component::Sizable as _;
use gpui_component::button::Button;
use pebrel_settings::ceteris::next_prompt::NextPromptSettings;

use crate::ceteris::next_prompt::{frequent, usage};
use crate::gpui_shell::settings_pane::SettingsPane;
use crate::i18n::Message;

pub(crate) fn rows(
    pane: &mut SettingsPane,
    _window: &mut Window,
    cx: &mut Context<SettingsPane>,
) -> Vec<AnyElement> {
    let language = crate::gpui_shell::config::ui_language(cx);
    let native = pane
        .switch_row(
            NextPromptSettings::NATIVE_KEY,
            language.text(Message::CeterisNextPromptNativeLabel),
            language.text(Message::CeterisNextPromptNativeDescription),
            pane.runtime.ceteris.next_prompt.native,
            cx,
        )
        .into_any_element();
    let loaded = usage::load(&usage::store_path());
    let chart = loaded.as_ref().ok().map(|data| super::cost_chart::chart(data, cx));
    let cost = match loaded {
        Ok(total) => language.format(
            Message::CeterisNextPromptCostTotal,
            &[
                ("calls", &total.calls.to_string()),
                ("cost", &format!("${:.4}", total.cost_usd)),
                ("unpriced", &total.unpriced_calls.to_string()),
            ],
        ),
        Err(error) => language.format(Message::CeterisNextPromptCostError, &[("error", &error)]),
    };
    let reset = Button::new("ceteris-next-prompt-cost-reset")
        .label(language.text(Message::CeterisNextPromptCostReset))
        .small()
        .outline()
        .on_click(cx.listener(|_, _, window, cx| {
            if let Err(error) = usage::save(&usage::store_path(), &usage::Usage::default()) {
                crate::gpui_shell::toast::toast(
                    window,
                    cx,
                    crate::gpui_shell::toast::ToastKind::Warning,
                    error,
                );
            }
            cx.notify();
        }));
    let cost_row = pane
        .row(
            language.text(Message::CeterisNextPromptCostTitle),
            "",
            gpui_component::v_flex()
                .gap_2()
                .child(
                    gpui_component::h_flex()
                        .gap_2()
                        .child(div().text_sm().child(cost))
                        .child(reset),
                )
                .children(chart),
            cx,
        )
        .into_any_element();
    let connect = Button::new("ceteris-openrouter-connect")
        .label(language.text(Message::CeterisNextPromptOpenrouterConnect))
        .small()
        .outline()
        .loading(super::openrouter::running(cx))
        .on_click(|_, _, cx| super::openrouter::connect(cx));
    let connect_row = pane
        .row(
            language.text(Message::CeterisNextPromptOpenrouterLabel),
            language.text(Message::CeterisNextPromptOpenrouterDescription),
            connect,
            cx,
        )
        .into_any_element();
    let habits = frequent::read(&frequent::history_files());
    let habit_text = if habits.is_empty() {
        language.text(Message::CeterisNextPromptHabitsNone).to_owned()
    } else {
        habits.iter().map(|h| format!("{} ({})", h.text, h.count)).collect::<Vec<_>>().join("\n")
    };
    let habits_row = pane
        .row(
            language.text(Message::CeterisNextPromptHabitsTitle),
            "",
            div().text_sm().whitespace_normal().child(habit_text),
            cx,
        )
        .into_any_element();
    vec![
        pane.group(language.text(Message::CeterisNextPromptRowsTitle), cx)
            .child(native)
            .child(connect_row)
            .child(cost_row)
            .child(habits_row)
            .into_any_element(),
    ]
}
