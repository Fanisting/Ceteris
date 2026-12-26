//! The wide decision panel (ADR-035, fix/choice-panel-wide option A): the
//! prompt an agent stopped at, shown as the agent drew it on its tab, answered
//! from here. "Options" on the decision card opens it.
//!
//! Key design:
//! - A copy, not a rebuild: the rows come from the pane
//!   (`TerminalView::ceteris_choice_view`) with the agent's colours and marks.
//!   Each option's rows are one button.
//! - The panel spans the window minus 16 px on each side, so a prompt drawn
//!   for the tab's width fits; long rows scroll sideways instead of wrapping.
//! - While open it re-reads the prompt every 200 ms: answering page one of a
//!   paged prompt shows page two in place, and when the prompt is gone (the
//!   agent works again) the panel closes by itself.
//! - "Type something" opens a one-line field under the copy and needs text;
//!   "Chat about this" (and "No, and tell Claude") may go without, which just
//!   leaves the prompt.
//!
//! Hooks: `toast.rs::confirmation_for_pane` adds the Options button calling
//! [`open`]; `workspace/render.rs` draws [`render_layer`] above the toasts.
//!
//! Do not send keys from here: every answer goes through
//! `TerminalView::ceteris_answer_choice`, which checks the screen between stages.

use std::collections::HashMap;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FontWeight, Global, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledText, Task, TextRun, Window, WindowId, div,
    px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{ActiveTheme as _, IconName, Sizable as _, h_flex, v_flex};

use crate::ceteris::choice_prompt::ChoiceInput;
use crate::gpui_shell::terminal::view::{ChoiceAction, ChoiceRefusal, ChoiceView, StyledRun};
use crate::i18n::Message;

const POLL: Duration = Duration::from_millis(200);
/// Polls without a prompt before the panel closes (the agent moved on).
const GONE_AFTER: u32 = 2;
const SIDE_GAP: f32 = 16.0;
const ROW_TEXT: f32 = 13.0;

#[derive(Default)]
struct Panels(HashMap<WindowId, Entity<ChoicePanel>>);
impl Global for Panels {}

pub(crate) struct ChoicePanel {
    pane: u64,
    title: SharedString,
    view: Option<ChoiceView>,
    missing: u32,
    /// The option whose text field is open, with its input.
    field: Option<(usize, Entity<InputState>)>,
    refusal: Option<ChoiceRefusal>,
    _poll: Task<()>,
    answer: Option<Task<()>>,
}

fn pane_view(
    pane: u64,
    cx: &App,
) -> Option<Entity<crate::gpui_shell::terminal::view::TerminalView>> {
    crate::gpui_shell::workspace::windowing::notification_view(pane, cx)
}

/// Opens the panel for `pane` in `window`, replacing one already open there.
pub(crate) fn open(pane: u64, title: String, window: &mut Window, cx: &mut App) {
    let panel = cx.new(|cx| ChoicePanel::new(pane, title.into(), window, cx));
    cx.default_global::<Panels>().0.insert(window.window_handle().window_id(), panel);
    window.refresh();
}

fn close(window_id: WindowId, cx: &mut App) {
    if cx.default_global::<Panels>().0.remove(&window_id).is_some() {
        cx.refresh_windows();
    }
}

/// The open panel of `window`, if any.
pub(crate) fn render_layer(window: &Window, cx: &App) -> Option<AnyElement> {
    let panel = cx.try_global::<Panels>()?.0.get(&window.window_handle().window_id())?.clone();
    Some(
        div()
            .absolute()
            .left(px(SIDE_GAP))
            .right(px(SIDE_GAP))
            .bottom(px(SIDE_GAP))
            .child(panel)
            .into_any_element(),
    )
}

impl ChoicePanel {
    fn new(pane: u64, title: SharedString, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let window_id = window.window_handle().window_id();
        let poll = cx.spawn(async move |panel, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                let alive = panel.update(cx, |panel, cx| panel.refresh(cx));
                match alive {
                    Ok(true) => {},
                    Ok(false) | Err(_) => {
                        cx.update(|cx| close(window_id, cx));
                        return;
                    },
                }
            }
        });
        let mut panel = Self {
            pane,
            title,
            view: None,
            missing: 0,
            field: None,
            refusal: None,
            _poll: poll,
            answer: None,
        };
        panel.refresh(cx);
        panel
    }

    /// Re-reads the prompt. Returns false once it has been gone for a while.
    fn refresh(&mut self, cx: &mut Context<Self>) -> bool {
        let next = pane_view(self.pane, cx).and_then(|view| view.read(cx).ceteris_choice_view());
        match next {
            Some(next) => {
                self.missing = 0;
                let changed = self
                    .view
                    .as_ref()
                    .is_none_or(|old| old.prompt != next.prompt || old.rows != next.rows);
                if changed {
                    // A new page drops a field that belonged to the old one.
                    if self
                        .view
                        .as_ref()
                        .is_some_and(|old| old.prompt.options != next.prompt.options)
                    {
                        self.field = None;
                    }
                    self.view = Some(next);
                    cx.notify();
                }
                true
            },
            None => {
                self.missing += 1;
                self.missing < GONE_AFTER
            },
        }
    }

    fn act(&mut self, action: ChoiceAction, cx: &mut Context<Self>) {
        let Some(view) = pane_view(self.pane, cx) else {
            self.refusal = Some(ChoiceRefusal::NoPrompt);
            cx.notify();
            return;
        };
        let task = view.update(cx, |view, cx| view.ceteris_answer_choice(action, cx));
        self.refusal = None;
        self.answer = Some(cx.spawn(async move |panel, cx| {
            let result = task.await;
            let _ = panel.update(cx, |panel, cx| {
                panel.refusal = result.err();
                if panel.refusal.is_none() {
                    panel.field = None;
                }
                panel.refresh(cx);
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn pick(
        &mut self,
        index: usize,
        input: ChoiceInput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if input == ChoiceInput::None {
            self.act(ChoiceAction::Pick { index, text: String::new() }, cx);
            return;
        }
        let language = crate::gpui_shell::config::ui_language(cx);
        let placeholder = language.text(if input == ChoiceInput::Type {
            Message::CeterisChoiceTypePlaceholder
        } else {
            Message::CeterisChoiceChatPlaceholder
        });
        let state = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        cx.subscribe_in(&state, window, move |panel, state, event, _window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                let text = state.read(cx).value().to_string();
                panel.act(ChoiceAction::Pick { index, text }, cx);
            }
        })
        .detach();
        state.update(cx, |state, cx| state.focus(window, cx));
        self.field = Some((index, state));
        cx.notify();
    }

    fn send_field(&mut self, cx: &mut Context<Self>) {
        let Some((index, state)) = &self.field else { return };
        let text = state.read(cx).value().to_string();
        let index = *index;
        self.act(ChoiceAction::Pick { index, text }, cx);
    }
}

fn styled_row(runs: &[StyledRun], font: SharedString, fallback: Hsla) -> AnyElement {
    let text: String = runs.iter().map(|run| run.text.as_str()).collect();
    if text.is_empty() {
        return div().h(px(ROW_TEXT * 1.4)).into_any_element();
    }
    let styled: Vec<TextRun> = runs
        .iter()
        .map(|run| TextRun {
            len: run.text.len(),
            font: gpui::Font {
                family: font.clone(),
                weight: if run.bold { FontWeight::BOLD } else { FontWeight::NORMAL },
                style: if run.italic { gpui::FontStyle::Italic } else { gpui::FontStyle::Normal },
                ..gpui::font(font.clone())
            },
            color: if run.fg.a == 0.0 { fallback } else { run.fg },
            background_color: run.bg,
            underline: run.underline.then(|| gpui::UnderlineStyle {
                thickness: px(1.0),
                color: Some(run.fg),
                wavy: false,
            }),
            strikethrough: None,
        })
        .collect();
    div().whitespace_nowrap().child(StyledText::new(text).with_runs(styled)).into_any_element()
}

fn refusal_text(reason: ChoiceRefusal) -> Message {
    match reason {
        ChoiceRefusal::NoPrompt | ChoiceRefusal::OptionGone => Message::CeterisChoiceGone,
        ChoiceRefusal::TextNeeded => Message::CeterisChoiceTextNeeded,
        ChoiceRefusal::NotPaged => Message::CeterisChoiceGone,
        ChoiceRefusal::PointerStuck | ChoiceRefusal::PromptStuck => Message::CeterisChoiceStuck,
        ChoiceRefusal::Busy => Message::CeterisChoiceBusy,
    }
}

impl Render for ChoicePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let language = crate::gpui_shell::config::ui_language(cx);
        let theme = cx.theme();
        let font: SharedString = cx
            .try_global::<crate::gpui_shell::config::Settings>()
            .map(|settings| settings.font_family.clone().into())
            .unwrap_or_else(|| theme.mono_font_family.clone());
        let (popover, border, hover, muted) =
            (theme.popover, theme.border, theme.list_hover, theme.muted_foreground);
        let pane = self.pane;
        let window_id = window.window_handle().window_id();

        let go = Button::new("ceteris-choice-panel-go")
            .label(language.text(Message::CeterisNoticesGoToTab))
            .ghost()
            .small()
            .on_click(move |_, _, cx| {
                close(window_id, cx);
                cx.defer(move |cx| {
                    crate::gpui_shell::workspace::windowing::focus_notification(Some(pane), cx)
                });
            });
        let paged = self
            .view
            .as_ref()
            .is_some_and(|view| !view.prompt.steps.is_empty() && !view.prompt.reviewing);
        let next =
            paged.then(|| {
                Button::new("ceteris-choice-panel-next")
                    .label(language.text(Message::CeterisChoiceNextPage))
                    .ghost()
                    .small()
                    .on_click(cx.listener(|panel, _: &ClickEvent, _, cx| {
                        panel.act(ChoiceAction::NextPage, cx)
                    }))
            });
        let shut = Button::new("ceteris-choice-panel-close")
            .icon(IconName::Close)
            .ghost()
            .small()
            .tooltip(language.text(Message::CeterisChoiceClose))
            .on_click(move |_, _, cx| close(window_id, cx));
        let header = h_flex()
            .gap_2()
            .items_center()
            .child(div().flex_1().min_w_0().text_size(px(13.0)).child(self.title.clone()))
            .children(next)
            .child(go)
            .child(shut);

        let mut body = v_flex()
            .id("ceteris-choice-panel-rows")
            .debug_selector(|| "ceteris-choice-panel-rows".to_owned())
            .w_full()
            .max_h(px(420.0))
            .overflow_scroll()
            .p_2()
            .rounded(super::look::block_radius())
            .text_size(px(ROW_TEXT))
            .line_height(px(ROW_TEXT * 1.4));
        match &self.view {
            None => {
                body = body.child(
                    div().text_color(muted).child(language.text(Message::CeterisChoiceReading)),
                );
            },
            Some(view) => {
                body = body.bg(view.background);
                let from = view.prompt.region.from;
                let mut row = 0;
                while row < view.rows.len() {
                    let at = from + row;
                    let option = view
                        .prompt
                        .options
                        .iter()
                        .find(|option| option.rows.from <= at && at <= option.rows.to);
                    match option {
                        Some(option) => {
                            let end = option.rows.to - from;
                            let (index, input) = (option.index, option.input);
                            let rows = view.rows[row..=end.min(view.rows.len() - 1)]
                                .iter()
                                .map(|runs| styled_row(runs, font.clone(), muted));
                            body = body.child(
                                div()
                                    .id(("ceteris-choice-option", index))
                                    .debug_selector(move || {
                                        format!("ceteris-choice-option-{index}")
                                    })
                                    // 8 px inside the 10 px block: the
                                    // smallest corner on the scale.
                                    .rounded(px(crate::display::ui::tokens::radius::CHIP))
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(hover))
                                    .children(rows)
                                    .on_click(cx.listener(
                                        move |panel, _: &ClickEvent, window, cx| {
                                            panel.pick(index, input, window, cx)
                                        },
                                    )),
                            );
                            row = end + 1;
                        },
                        None => {
                            body = body.child(styled_row(&view.rows[row], font.clone(), muted));
                            row += 1;
                        },
                    }
                }
            },
        }

        let field = self.field.as_ref().map(|(_, state)| {
            h_flex().gap_2().child(div().flex_1().child(Input::new(state))).child(
                Button::new("ceteris-choice-panel-send")
                    .label(language.text(Message::CeterisChoiceSend))
                    .primary()
                    .small()
                    .on_click(cx.listener(|panel, _: &ClickEvent, _, cx| panel.send_field(cx))),
            )
        });
        let refusal = self.refusal.map(|reason| {
            div()
                .text_size(px(12.0))
                .text_color(cx.theme().warning)
                .child(language.text(refusal_text(reason)))
        });

        v_flex()
            .id("ceteris-choice-panel")
            .debug_selector(|| "ceteris-choice-panel".to_owned())
            .occlude()
            .w_full()
            .gap(px(super::look::TITLE_GAP))
            .p(px(super::look::CARD_PAD))
            .bg(popover)
            .border_1()
            .border_color(border)
            // A notice (decision toast): card radius and padding, like toast.rs.
            .rounded(super::look::card_radius())
            .shadow_lg()
            .child(header)
            .child(body)
            .children(field)
            .children(refusal)
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests {
    use gpui::{AppContext as _, TestAppContext};

    use super::*;

    impl ChoicePanel {
        /// A panel over a fixed prompt, without a pane or polling.
        fn fixture(view: ChoiceView) -> Self {
            Self {
                pane: 0,
                title: "fake is waiting for your decision".into(),
                view: Some(view),
                missing: 0,
                field: None,
                refusal: None,
                _poll: Task::ready(()),
                answer: None,
            }
        }
    }

    fn view(screen: &str) -> ChoiceView {
        let prompt = crate::ceteris::choice_prompt::read_choice_prompt(screen).expect("a prompt");
        let lines: Vec<&str> = screen.split('\n').collect();
        let rows = (prompt.region.from..=prompt.region.to)
            .map(|row| {
                let text = lines[row].to_owned();
                if text.is_empty() {
                    return Vec::new();
                }
                vec![StyledRun {
                    text,
                    fg: gpui::white(),
                    bg: None,
                    bold: false,
                    italic: false,
                    underline: false,
                }]
            })
            .collect();
        ChoiceView { prompt, rows, background: gpui::black() }
    }

    #[gpui::test]
    fn each_option_is_one_clickable_block_and_type_opens_a_field(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let rule = "─".repeat(30);
        let screen = [
            rule.as_str(),
            "Which colour?",
            "❯ 1. Red",
            "     Choose red.",
            "  2. Blue",
            "  3. Type something.",
            rule.as_str(),
            "  4. Chat about this",
            "Enter to select · ↑/↓ to navigate · Esc to cancel",
        ]
        .join("\n");
        let panel = cx.new(|_| ChoicePanel::fixture(view(&screen)));
        let (_, window) =
            cx.add_window_view(|window, cx| gpui_component::Root::new(panel.clone(), window, cx));
        window.run_until_parked();
        for index in 1..=4 {
            assert!(
                window
                    .debug_bounds(Box::leak(
                        format!("ceteris-choice-option-{index}").into_boxed_str()
                    ))
                    .is_some(),
                "option {index} has a block"
            );
        }
        // Option 1 spans its description row: taller than option 2.
        let one = window.debug_bounds("ceteris-choice-option-1").unwrap();
        let two = window.debug_bounds("ceteris-choice-option-2").unwrap();
        assert!(one.size.height > two.size.height);
        let three = window.debug_bounds("ceteris-choice-option-3").unwrap().center();
        window.simulate_click(three, gpui::Modifiers::default());
        window.run_until_parked();
        let field = window.update(|_, cx| panel.read(cx).field.as_ref().map(|(index, _)| *index));
        assert_eq!(field, Some(3), "Type something opens the text field");
    }
}
