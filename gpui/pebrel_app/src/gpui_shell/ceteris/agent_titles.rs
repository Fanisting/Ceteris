//! Settings rows of `agent-titles` (ADR-029) on the Ceteris page: the AI
//! title switch, the user's title guide and the longest title.
//!
//! Text inputs need state that outlives one render, and `SettingsPane` has
//! no room for feature fields, so the guide editor is its own entity kept in
//! a GPUI global. It saves through `SettingsPane::persist`, the single
//! settings write path.
//!
//! Do not write the settings file directly from here.

use gpui::{
    AnyElement, AppContext as _, Context, Entity, Global, IntoElement, ParentElement as _, Render,
    Styled as _, WeakEntity, Window, div,
};
use gpui_component::Sizable as _;
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::h_flex;
use gpui_component::input::{Input, InputState};
use pebrel_settings::ceteris::agent_titles::{
    AgentTitleSettings, MAX_GUIDE_CHARS, MAX_MAX_CHARS, MIN_MAX_CHARS,
};

use crate::gpui_shell::settings_pane::SettingsPane;
use crate::i18n::Message;

pub(crate) struct GuideEditor {
    pane: WeakEntity<SettingsPane>,
    guide: Entity<InputState>,
    max_chars: Entity<InputState>,
    status: Option<Result<(), String>>,
}

#[derive(Default)]
struct Slot(Option<Entity<GuideEditor>>);
impl Global for Slot {}

/// Parses the longest title field.
///
/// # Errors
/// Not a whole number in 8..=60; the message says the range.
pub(crate) fn parse_max_chars(text: &str) -> Result<u32, String> {
    text.trim()
        .parse::<u32>()
        .ok()
        .filter(|n| (MIN_MAX_CHARS..=MAX_MAX_CHARS).contains(n))
        .ok_or_else(|| {
            format!("{text:?} is not a whole number from {MIN_MAX_CHARS} to {MAX_MAX_CHARS}")
        })
}

impl GuideEditor {
    fn save(&mut self, cx: &mut Context<Self>) {
        let guide: String =
            self.guide.read(cx).value().trim().chars().take(MAX_GUIDE_CHARS).collect();
        if guide.contains(['\n', '\r']) {
            self.status = Some(Err("the guide must be one line".into()));
            cx.notify();
            return;
        }
        let max = match parse_max_chars(&self.max_chars.read(cx).value()) {
            Ok(max) => max,
            Err(error) => {
                self.status = Some(Err(error));
                cx.notify();
                return;
            },
        };
        let updates = [
            (AgentTitleSettings::GUIDE_KEY, guide),
            (AgentTitleSettings::MAX_CHARS_KEY, max.to_string()),
        ];
        self.status = Some(
            self.pane
                .update(cx, |pane, cx| pane.persist(&updates, cx))
                .map_err(|_| "the settings page was closed; open it again".to_owned()),
        );
        cx.notify();
    }
}

impl Render for GuideEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let language = crate::gpui_shell::config::ui_language(cx);
        let status = match &self.status {
            None => String::new(),
            Some(Ok(())) => language.text(Message::CeterisAgentTitlesSaved).to_owned(),
            Some(Err(error)) => {
                language.format(Message::CeterisAgentTitlesSaveFailed, &[("error", error)])
            },
        };
        h_flex()
            .w_full()
            .gap_2()
            .child(div().flex_1().child(Input::new(&self.guide)))
            .child(div().w(gpui::px(56.0)).child(Input::new(&self.max_chars)))
            .child(
                Button::new("ceteris-agent-titles-save")
                    .label(language.text(Message::CeterisAgentTitlesSave))
                    .small()
                    .primary()
                    .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
            )
            .child(div().text_sm().child(status))
    }
}

fn editor(window: &mut Window, cx: &mut Context<SettingsPane>) -> Entity<GuideEditor> {
    if let Some(editor) = cx.try_global::<Slot>().and_then(|slot| slot.0.clone())
        && editor.read(cx).pane.upgrade().is_some_and(|pane| pane == cx.entity())
    {
        return editor;
    }
    let settings = crate::gpui_shell::config::ceteris(cx)
        .map(|ceteris| ceteris.agent_titles.clone())
        .unwrap_or_default();
    let language = crate::gpui_shell::config::ui_language(cx);
    let pane = cx.entity().downgrade();
    let editor = cx.new(|cx| GuideEditor {
        pane,
        guide: cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(language.text(Message::CeterisAgentTitlesGuidePlaceholder))
                .default_value(settings.guide.clone())
        }),
        max_chars: cx
            .new(|cx| InputState::new(window, cx).default_value(settings.max_chars.to_string())),
        status: None,
    });
    cx.set_global(Slot(Some(editor.clone())));
    editor
}

pub(crate) fn rows(
    pane: &mut SettingsPane,
    window: &mut Window,
    cx: &mut Context<SettingsPane>,
) -> Vec<AnyElement> {
    let language = crate::gpui_shell::config::ui_language(cx);
    let editor = editor(window, cx);
    let ai = pane
        .switch_row(
            AgentTitleSettings::AI_KEY,
            language.text(Message::CeterisAgentTitlesAiLabel),
            language.text(Message::CeterisAgentTitlesAiDescription),
            pane.runtime.ceteris.agent_titles.ai,
            cx,
        )
        .into_any_element();
    let guide = pane
        .row(
            language.text(Message::CeterisAgentTitlesGuideLabel),
            language.text(Message::CeterisAgentTitlesGuideDescription),
            editor,
            cx,
        )
        .into_any_element();
    vec![
        pane.group(language.text(Message::CeterisAgentTitlesRowsTitle), cx)
            .child(ai)
            .child(guide)
            .into_any_element(),
    ]
}
