//! Settings rows of the AI-written done notifications (ADR-057) and the
//! test notification (ADR-048), Electron `PushVoiceSettings.tsx` and the
//! Test row of its Notifications panel:
//! - five voice cards (letter, name, blurb); a click picks the voice;
//! - the picked voice's two example notifications, real outputs of our test;
//! - "Send a real one in this voice": the model writes a sample for a made
//!   up turn; when it writes nothing the plain test goes out and the reason
//!   shows under the button;
//! - the model row (an OpenRouter id, empty for the default);
//! - "Send a test notification".
//!
//! The data and the sample flow live in `ceteris::push_voice_cards`; this
//! file only draws and starts the background request. Writes go through
//! `SettingsPane::persist`; do not write the settings file here.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _,
    IntoElement as _, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, px,
};
use gpui_component::button::Button;
use gpui_component::input::{Input, InputState};
use gpui_component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use pebrel_settings::ceteris::agent_notices::{self as keys, DEFAULT_VOICE_MODEL, NoticeVoice};

use crate::ceteris::push_voice_cards::{self as cards, SampleOutcome};
use crate::ceteris::push_voice_client::VoiceRequest;
use crate::gpui_shell::settings_pane::SettingsPane;
use crate::i18n::{Message, UiLanguage};

/// Notifications that belong to no pane (the tests) use this pane id; real
/// panes start at 1, so the notification throttle keeps them apart.
const TEST_PANE: u64 = 0;

#[derive(Clone, Debug, Default, PartialEq)]
enum Sample {
    #[default]
    Idle,
    Sending,
    Done(SampleOutcome),
}

/// Page state that must survive redraws: the model input and the results of
/// the two send buttons.
#[derive(Default)]
struct VoiceUi {
    model: Option<Entity<InputState>>,
    sample: Sample,
    test_sent: bool,
}
impl gpui::Global for VoiceUi {}

fn deliver_test(title: String, body: String) {
    crate::notify::deliver_gpui(
        &crate::notify::Notification::Runtime { title: Some(title), message: body },
        TEST_PANE,
    );
}

/// The voice cards, the examples of the picked voice and the sample button.
pub(crate) fn voice_block(pane: &SettingsPane, cx: &mut Context<SettingsPane>) -> AnyElement {
    let language = crate::gpui_shell::config::ui_language(cx);
    let chosen = pane.runtime.ceteris.agent_notices.voice;
    let user_name = pane.runtime.ceteris.profile.user_name.clone();
    let connected = crate::ceteris::next_prompt::recommended::openrouter_provider(
        &crate::ai_providers::load().providers,
    )
    .is_some();
    let cards: Vec<AnyElement> = NoticeVoice::ALL
        .into_iter()
        .map(|voice| card(voice, voice == chosen, language, cx))
        .collect();
    let examples: Vec<AnyElement> = cards::examples(chosen, language, &user_name)
        .into_iter()
        .map(|example| example_toast(example, language, cx))
        .collect();
    let sample = cx.default_global::<VoiceUi>().sample.clone();
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let warning = theme.warning;
    let status = match &sample {
        Sample::Done(SampleOutcome::Written) => {
            Some(language.text(Message::CeterisNoticesSampleSent).to_owned())
        },
        Sample::Done(SampleOutcome::Plain(error)) => {
            Some(language.format(Message::CeterisNoticesSamplePlain, &[("error", error)]))
        },
        Sample::Idle | Sample::Sending => None,
    };
    let sending = sample == Sample::Sending;
    let button = Button::new("ceteris-voice-sample")
        .debug_selector(|| "ceteris-voice-sample".to_owned())
        .small()
        .outline()
        .loading(sending)
        .disabled(sending)
        .label(language.text(if sending {
            Message::CeterisNoticesSampleSending
        } else {
            Message::CeterisNoticesSampleButton
        }))
        .on_click(cx.listener(|pane, _, _, cx| send_sample(pane, cx)));
    v_flex()
        .id("ceteris-voice-block")
        .w_full()
        .px(px(16.0))
        .py(px(12.0))
        .gap_3()
        .child(
            v_flex()
                .gap_1()
                .child(
                    div()
                        .text_sm()
                        .child(language.text(Message::CeterisNoticesSettingsVoicePickLabel)),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(language.text(Message::CeterisNoticesSettingsVoicePickDescription)),
                ),
        )
        .child(h_flex().flex_wrap().gap_2().items_start().children(cards))
        .child(
            div()
                .text_xs()
                .text_color(muted)
                .child(language.text(Message::CeterisNoticesExamplesCaption)),
        )
        .child(h_flex().flex_wrap().gap_2().items_start().children(examples))
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .flex_wrap()
                .child(button)
                .children(status.map(|text| div().text_xs().text_color(muted).child(text))),
        )
        .when(!connected, |block| {
            block.child(
                div()
                    .text_xs()
                    .text_color(warning)
                    .child(language.text(Message::CeterisNoticesVoiceNotConnected)),
            )
        })
        .into_any_element()
}

fn card(
    voice: NoticeVoice,
    chosen: bool,
    language: UiLanguage,
    cx: &mut Context<SettingsPane>,
) -> AnyElement {
    let theme = cx.theme();
    let (primary, border, accent, muted, hover) =
        (theme.primary, theme.border, theme.accent, theme.muted_foreground, theme.muted);
    v_flex()
        .id(SharedString::from(format!("ceteris-voice-{}", voice.id())))
        .debug_selector(move || format!("ceteris-voice-{}", voice.id()))
        .w(px(176.0))
        .gap_2()
        .p(px(super::look::CARD_PAD))
        // A card in a row of cards: card radius, the same padding all round.
        .rounded(super::look::card_radius())
        .border_1()
        .border_color(if chosen { primary } else { border })
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .when(chosen, |card| card.bg(accent))
        .child(
            h_flex()
                .gap_1p5()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(primary)
                        .child(cards::letter(voice).to_string()),
                )
                .child(div().text_sm().child(language.text(cards::name(voice)))),
        )
        .child(
            div()
                .text_xs()
                .text_color(muted)
                .whitespace_normal()
                .child(language.text(cards::blurb(voice))),
        )
        .on_click(cx.listener(move |pane, _, _, cx| {
            cx.default_global::<VoiceUi>().sample = Sample::Idle;
            if pane.runtime.ceteris.agent_notices.voice != voice {
                pane.persist(&[(keys::VOICE, voice.id().to_owned())], cx);
            }
        }))
        .into_any_element()
}

/// One example drawn like a system notification: app name, kind, title, body.
fn example_toast(
    example: cards::Example,
    language: UiLanguage,
    cx: &Context<SettingsPane>,
) -> AnyElement {
    let theme = cx.theme();
    let kind_color = if example.waiting { theme.warning } else { theme.primary };
    let kind = language.text(if example.waiting {
        Message::CeterisNoticesExampleKindWait
    } else {
        Message::CeterisNoticesExampleKindDone
    });
    v_flex()
        .w(px(300.0))
        .p(px(super::look::CARD_PAD))
        .gap_2()
        // Drawn as a notification, so it takes the notice card radius.
        .rounded(super::look::card_radius())
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .child(
            h_flex()
                .gap_1p5()
                .items_center()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child("Ceteris")
                .child(
                    div()
                        .px_1p5()
                        .rounded(px(crate::display::ui::tokens::radius::CHIP))
                        .bg(kind_color.opacity(0.15))
                        .text_color(kind_color)
                        .child(kind),
                ),
        )
        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(example.title))
        .child(div().text_xs().whitespace_normal().child(example.body))
        .into_any_element()
}

/// Asks the model for a sample on the background executor; the result is
/// sent (or the plain test) and reported under the button.
fn send_sample(pane: &mut SettingsPane, cx: &mut Context<SettingsPane>) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let notices = &pane.runtime.ceteris.agent_notices;
    let request = VoiceRequest {
        voice: notices.voice,
        chinese: language == UiLanguage::ZhCn,
        model: notices.voice_model.clone(),
        turn: cards::sample_turn(&pane.runtime.ceteris.profile.user_name, language, 1),
    };
    let plain = (
        language.text(Message::CeterisNoticesTestTitle).to_owned(),
        language.text(Message::CeterisNoticesTestBody).to_owned(),
    );
    cx.default_global::<VoiceUi>().sample = Sample::Sending;
    cx.notify();
    let ask = request.clone();
    let task = cx
        .background_executor()
        .spawn(async move { crate::ceteris::push_voice_client::request(&ask) });
    cx.spawn(async move |pane, cx| {
        let result = task.await;
        let _ = pane.update(cx, |_, cx| {
            let outcome = cards::send_sample(&request, |_| result, plain, deliver_test);
            log::info!("ceteris voice sample: model {} outcome {outcome:?}", request.model);
            cx.default_global::<VoiceUi>().sample = Sample::Done(outcome);
            cx.notify();
        });
    })
    .detach();
}

/// The model row: an OpenRouter id typed by hand; empty saves the default.
pub(crate) fn model_row(
    pane: &SettingsPane,
    window: &mut Window,
    cx: &mut Context<SettingsPane>,
) -> AnyElement {
    let language = crate::gpui_shell::config::ui_language(cx);
    let saved = pane.runtime.ceteris.agent_notices.voice_model.clone();
    let input = match cx.default_global::<VoiceUi>().model.clone() {
        Some(input) => input,
        None => {
            let input = cx.new(|cx| {
                InputState::new(window, cx).placeholder(DEFAULT_VOICE_MODEL).default_value(saved)
            });
            cx.default_global::<VoiceUi>().model = Some(input.clone());
            input
        },
    };
    let save_input = input.clone();
    let save = Button::new("ceteris-voice-model-save")
        .debug_selector(|| "ceteris-voice-model-save".to_owned())
        .small()
        .outline()
        .label(language.text(Message::CeterisNoticesSettingsVoiceModelSave))
        .on_click(cx.listener(move |pane, _, window, cx| {
            let typed = save_input.read(cx).value().trim().to_owned();
            pane.persist(&[(keys::VOICE_MODEL, typed)], cx);
            let model = pane.runtime.ceteris.agent_notices.voice_model.clone();
            crate::gpui_shell::toast::toast(
                window,
                cx,
                crate::gpui_shell::toast::ToastKind::Success,
                language
                    .format(Message::CeterisNoticesSettingsVoiceModelSaved, &[("model", &model)]),
            );
        }));
    pane.row(
        language.text(Message::CeterisNoticesSettingsVoiceModelLabel),
        language.text(Message::CeterisNoticesSettingsVoiceModelDescription),
        h_flex().gap_1().child(div().w(px(170.0)).child(Input::new(&input))).child(save),
        cx,
    )
    .into_any_element()
}

/// "Send a test notification", with a hint once sent.
pub(crate) fn test_row(pane: &SettingsPane, cx: &mut Context<SettingsPane>) -> AnyElement {
    let language = crate::gpui_shell::config::ui_language(cx);
    let sent = cx.default_global::<VoiceUi>().test_sent;
    let muted = cx.theme().muted_foreground;
    let button = Button::new("ceteris-notify-test")
        .debug_selector(|| "ceteris-notify-test".to_owned())
        .small()
        .outline()
        .label(language.text(Message::CeterisNoticesTestButton))
        .on_click(cx.listener(move |_, _, _, cx| {
            log::info!("ceteris done notice: test notification sent");
            deliver_test(
                language.text(Message::CeterisNoticesTestTitle).to_owned(),
                language.text(Message::CeterisNoticesTestBody).to_owned(),
            );
            cx.default_global::<VoiceUi>().test_sent = true;
            cx.notify();
        }));
    pane.row(
        language.text(Message::CeterisNoticesTestLabel),
        language.text(Message::CeterisNoticesTestDescription),
        v_flex().items_end().gap_1().child(button).when(sent, |column| {
            column.child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .whitespace_normal()
                    .child(language.text(Message::CeterisNoticesTestSent)),
            )
        }),
        cx,
    )
    .into_any_element()
}
