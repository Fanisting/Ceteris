//! Settings rows of `next-prompt` and `frequent-prompts` on the Ceteris page:
//! delivery choice (chip or the agents' native slot), the running cost of
//! suggestion and title calls with a reset, and the user's frequent prompts.
//!
//! Provider, model and key are set on Pebrel's Providers page; this page
//! adds the recommended OpenRouter models with their prices
//! (`ceteris::next_prompt::recommended`), one click to use one. The chip
//! itself is drawn by `terminal/view/ceteris_prompting.rs`.
//!
//! Do not call the network here; reading the cost file and history tails is
//! small local I/O and happens on render of the settings page only.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};
use gpui_component::button::Button;
use gpui_component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use pebrel_settings::PromptSuggestions;
use pebrel_settings::ceteris::next_prompt::NextPromptSettings;

use crate::ceteris::next_prompt::recommended::{self, RECOMMENDED, RecommendedModel};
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
            .child(recommended_row(pane, cx))
            .child(cost_row)
            .child(habits_row)
            .into_any_element(),
    ]
}

/// The recommended OpenRouter models with reason and price; the one in use
/// is ticked. A click saves it with the OpenRouter provider.
fn recommended_row(pane: &SettingsPane, cx: &mut Context<SettingsPane>) -> AnyElement {
    let language = crate::gpui_shell::config::ui_language(cx);
    let store = crate::ai_providers::load();
    let connected = recommended::openrouter_provider(&store.providers).map(|p| p.id.clone());
    let current = &pane.runtime.prompt_suggestions;
    let in_use = |model: &RecommendedModel| {
        connected.as_deref() == Some(current.provider_id.as_str()) && current.model == model.id
    };
    let theme = cx.theme();
    let (muted, hover, chosen_bg) = (theme.muted_foreground, theme.muted, theme.accent);
    let items: Vec<AnyElement> = RECOMMENDED
        .iter()
        .enumerate()
        .map(|(index, model)| {
            let model = *model;
            let chosen = in_use(&model);
            h_flex()
                .id(("ceteris-next-prompt-model", index))
                .debug_selector(move || format!("ceteris-next-prompt-model-{index}"))
                .w_full()
                .gap_2()
                .px_2()
                .py_1()
                .rounded(super::look::block_radius())
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .when(chosen, |row| row.bg(chosen_bg))
                .child(
                    div()
                        .w(gpui::px(16.0))
                        .when(chosen, |slot| slot.child(Icon::new(IconName::Check).small())),
                )
                .child(div().flex_1().text_sm().child(language.text(model.reason)))
                .child(div().text_xs().text_color(muted).child(recommended::format_price(
                    model.input_per_million,
                    model.output_per_million,
                )))
                .on_click(cx.listener(move |pane, _, window, cx| pick(pane, model, window, cx)))
                .into_any_element()
        })
        .collect();
    let prices = language.format(
        Message::CeterisNextPromptRecommendedPrices,
        &[("date", recommended::PRICES_CHECKED)],
    );
    // Full width under its own heading: the list does not fit the row's control column.
    v_flex()
        .w_full()
        .px(gpui::px(16.0))
        .py(gpui::px(12.0))
        .gap_2()
        .child(div().text_sm().child(language.text(Message::CeterisNextPromptRecommendedLabel)))
        .child(
            div()
                .text_xs()
                .text_color(muted)
                .child(language.text(Message::CeterisNextPromptRecommendedDescription)),
        )
        .child(v_flex().w_full().gap_0p5().children(items))
        .child(div().px_2().text_xs().text_color(muted).child(prices))
        .into_any_element()
}

/// Saves `model` with the OpenRouter provider for suggestions, or says to
/// connect OpenRouter first.
fn pick(
    pane: &mut SettingsPane,
    model: RecommendedModel,
    window: &mut Window,
    cx: &mut Context<SettingsPane>,
) {
    use crate::gpui_shell::toast::{ToastKind, toast};
    let language = crate::gpui_shell::config::ui_language(cx);
    let store = crate::ai_providers::load();
    let Some(provider) = recommended::openrouter_provider(&store.providers) else {
        toast(
            window,
            cx,
            ToastKind::Warning,
            language.text(Message::CeterisNextPromptRecommendedConnectFirst),
        );
        return;
    };
    let updates = [
        (PromptSuggestions::PROVIDER_KEY, provider.id.clone()),
        (PromptSuggestions::MODEL_KEY, model.id.to_owned()),
    ];
    match pane.ceteris_persist_predictions(&updates, cx) {
        Ok(()) => {
            log::info!("next prompt: recommended model {} on provider {}", model.id, provider.id);
            toast(
                window,
                cx,
                ToastKind::Success,
                language.format(Message::CeterisNextPromptRecommendedSaved, &[("model", model.id)]),
            );
        },
        Err(error) => toast(
            window,
            cx,
            ToastKind::Warning,
            format!("next prompt model {} could not be saved: {error}", model.id),
        ),
    }
}
