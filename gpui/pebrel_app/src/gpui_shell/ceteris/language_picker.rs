//! The language picker of a code block (user, 2026-12-25): a rounded trigger
//! that opens a search box over pebbles, one per language. The pebbles fill
//! each line like the folder pebbles in the sidebar, so all languages show in
//! a few lines instead of one long column.
//!
//! Used by code blocks in terminal results and in the Markdown reader, which
//! own the meaning of a choice: they subscribe to [`LanguageChosen`]. Do not
//! change any document here.

use gpui::AppContext as _;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, anchored, deferred, div,
    px,
};
use gpui_component::input::{Escape, Input, InputEvent, InputState, MoveDown, MoveUp};
use gpui_component::{ActiveTheme as _, IconName, Sizable as _, h_flex};

use super::look;
use crate::display::ui::tokens::space;
use crate::i18n::Message;

const POPUP_WIDTH: f32 = 340.0;
const POPUP_HEIGHT: f32 = 300.0;
const SEARCH_HEIGHT: f32 = 32.0;
/// Height of a folder pebble.
const PEBBLE_HEIGHT: f32 = 28.0;

pub(crate) struct LanguageChosen(pub SharedString);

pub(crate) struct LanguagePicker {
    languages: Vec<SharedString>,
    current: SharedString,
    height: Pixels,
    query: Entity<InputState>,
    /// Match under the arrow keys.
    marked: Option<usize>,
    open: bool,
    /// Whether the popup was open when the mouse went down: a press on the
    /// trigger counts as outside the popup and has closed it by the click.
    pressed_open: bool,
    focus: FocusHandle,
    scroll: ScrollHandle,
    _query: Subscription,
}

impl EventEmitter<LanguageChosen> for LanguagePicker {}

/// Other names a language is searched by.
fn aliases(name: &str) -> &'static [&'static str] {
    match name {
        "rust" => &["rs"],
        "javascript" => &["js"],
        "typescript" => &["ts"],
        "python" => &["py"],
        "cpp" => &["c++"],
        "csharp" => &["c#"],
        "html" => &["xml"],
        "bash" => &["shell", "sh", "zsh"],
        "markdown" => &["md"],
        "plaintext" | "text" | "plain text" | "纯文本" => &["plaintext", "text", "纯文本"],
        _ => &[],
    }
}

/// Languages matching `query`: exact names and aliases first, then names that
/// start with it, then the rest.
fn matches(languages: &[SharedString], query: &str) -> Vec<SharedString> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return languages.to_vec();
    }
    let rank = |language: &SharedString| {
        let name = language.to_lowercase();
        let other = aliases(&name);
        if name == query || other.contains(&query.as_str()) {
            Some(0)
        } else if name.starts_with(&query) {
            Some(1)
        } else if name.contains(&query) || other.iter().any(|alias| alias.contains(&query)) {
            Some(2)
        } else {
            None
        }
    };
    let mut found: Vec<_> =
        languages.iter().filter_map(|name| rank(name).map(|rank| (rank, name.clone()))).collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, name)| name).collect()
}

impl LanguagePicker {
    /// `plain` is the label for "no language" and comes first in the list.
    pub(crate) fn new(
        plain: SharedString,
        current: SharedString,
        height: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut languages = gpui_component::highlighter::LanguageRegistry::singleton().languages();
        languages.sort();
        languages.insert(0, plain);
        let placeholder =
            crate::gpui_shell::config::ui_language(cx).text(Message::EditorSearchCodeLanguage);
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let events =
            cx.subscribe_in(&query, window, |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.marked = None;
                    this.scroll.set_offset(gpui::Point::default());
                    cx.notify();
                },
                InputEvent::PressEnter { .. } => this.enter(window, cx),
                InputEvent::Focus | InputEvent::Blur => {},
            });
        let mut picker = Self {
            languages,
            current: SharedString::default(),
            height,
            query,
            marked: None,
            open: false,
            pressed_open: false,
            focus: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            _query: events,
        };
        picker.set_current(current, cx);
        picker
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Shows `current` as chosen; a name the highlighter does not know is kept.
    pub(crate) fn set_current(&mut self, current: SharedString, cx: &mut Context<Self>) {
        if self.current == current {
            return;
        }
        if !self.languages.contains(&current) {
            self.languages.push(current.clone());
        }
        self.current = current;
        cx.notify();
    }

    fn found(&self, cx: &App) -> Vec<SharedString> {
        matches(&self.languages, &self.query.read(cx).value())
    }

    fn toggle(&mut self, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let was_open = if event.is_keyboard() { self.open } else { self.pressed_open };
        if was_open {
            self.close(window, cx);
            return;
        }
        self.open = true;
        self.marked = None;
        self.scroll.set_offset(gpui::Point::default());
        self.query.update(cx, |query, cx| {
            query.set_value("", window, cx);
            query.focus(window, cx);
        });
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    fn choose(&mut self, language: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.set_current(language.clone(), cx);
        self.close(window, cx);
        cx.emit(LanguageChosen(language));
    }

    /// Enter takes the marked pebble, else the best match of what was typed.
    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = !self.query.read(cx).value().trim().is_empty();
        let index = self.marked.or(typed.then_some(0));
        let Some(index) = index else { return self.close(window, cx) };
        if let Some(language) = self.found(cx).get(index).cloned() {
            self.choose(language, window, cx);
        }
    }

    fn mark(&mut self, step: isize, cx: &mut Context<Self>) {
        let count = self.found(cx).len() as isize;
        if count > 0 {
            let from = self.marked.map_or(if step > 0 { -1 } else { 0 }, |index| index as isize);
            let index = (from + step).rem_euclid(count) as usize;
            self.marked = Some(index);
            self.scroll.scroll_to_item(index);
            cx.notify();
        }
        cx.stop_propagation();
    }

    fn popup(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let width = px(POPUP_WIDTH).min((viewport.width - px(16.0)).max(px(1.0)));
        let height = px(POPUP_HEIGHT).min((viewport.height - px(16.0)).max(px(1.0)));
        let inset = px(space::INSET);
        let list_height = (height - px(SEARCH_HEIGHT) - inset * 4.0).max(px(0.0));
        let theme = cx.theme();
        let (fill, chosen, hover, muted) =
            (theme.secondary, theme.primary, theme.list_hover, theme.muted_foreground);
        let pebbles = self.found(cx).into_iter().enumerate().map(|(index, name)| {
            let selector = format!("markdown-language-option-{name}");
            let choice = name.clone();
            let current = name == self.current;
            h_flex()
                .id(("code-language", index))
                .debug_selector(move || selector)
                .h(px(PEBBLE_HEIGHT))
                .max_w_full()
                .px(px(space::XS))
                .items_center()
                .rounded(look::item_radius())
                .bg(if self.marked == Some(index) { fill.blend(hover) } else { fill })
                // Every pebble has the ring's width, so the choice moving does
                // not reflow the lines.
                .border(px(1.5))
                .border_color(if current || self.marked == Some(index) {
                    chosen
                } else {
                    gpui::transparent_black()
                })
                .cursor_pointer()
                .hover(move |pebble| pebble.bg(fill.blend(hover)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.choose(choice.clone(), window, cx);
                }))
                .child(div().min_w_0().truncate().child(name))
        });
        div()
            .id("markdown-language-popup")
            .debug_selector(|| "markdown-language-popup".to_owned())
            .occlude()
            .w(width)
            .max_h(height)
            .flex()
            .flex_col()
            .gap(inset)
            .p(inset)
            .overflow_hidden()
            .bg(theme.popover)
            .text_color(theme.foreground)
            .text_size(px(12.0))
            .line_height(px(18.0))
            .font_family(theme.font_family.clone())
            .border_1()
            .border_color(theme.border)
            .rounded(px(look::MENU_RADIUS))
            .shadow_md()
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                cx.stop_propagation();
                this.close(window, cx);
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.mark(1, cx)))
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.mark(-1, cx)))
            .on_mouse_down_out(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .child(
                h_flex()
                    .debug_selector(|| "markdown-language-search".to_owned())
                    .flex_none()
                    .h(px(SEARCH_HEIGHT))
                    .pl(px(space::XS))
                    .items_center()
                    .rounded(look::item_radius())
                    .border_1()
                    .border_color(theme.border)
                    .child(look::row_icon(IconName::Search).text_color(muted))
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.query)
                                .small()
                                .appearance(false)
                                .bordered(false)
                                .focus_bordered(false),
                        ),
                    ),
            )
            .child(
                h_flex()
                    .id("code-language-pebbles")
                    .w_full()
                    .max_h(list_height)
                    .flex_wrap()
                    .items_center()
                    .gap(inset)
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(pebbles),
            )
    }
}

impl Render for LanguagePicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (hover, ring) = (theme.list_hover, theme.ring);
        let shown = self.current.clone();
        let trigger = h_flex()
            .id("markdown-language-trigger")
            .h_full()
            .track_focus(&self.focus)
            .px(px(space::S))
            .gap(px(space::XXS))
            .items_center()
            .rounded(look::item_radius())
            .border_1()
            .border_color(theme.border)
            .text_size(px(11.0))
            .font_family(theme.font_family.clone())
            .text_color(theme.muted_foreground)
            .cursor_pointer()
            // A mouse press leaves no outline; keyboard focus shows one.
            .focus_visible(move |trigger| trigger.border_color(ring))
            .hover(move |trigger| trigger.bg(hover))
            .when(self.open, |trigger| trigger.bg(hover))
            .child(
                div()
                    .debug_selector(move || format!("markdown-language-current-{shown}"))
                    .flex_none()
                    .child(self.current.clone()),
            )
            .child(super::switch_motion::turn("language-arrow", self.open, |icon| {
                icon.size(px(12.0))
            }))
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.pressed_open = this.open))
            .on_click(cx.listener(Self::toggle));
        div()
            .debug_selector(|| "markdown-language-picker".to_owned())
            .relative()
            .h(self.height)
            .child(trigger)
            .when(self.open, |picker| {
                picker.child(
                    deferred(
                        anchored()
                            .offset(gpui::point(px(0.0), self.height + px(space::XXS)))
                            .snap_to_window_with_margin(px(8.0))
                            .child(super::switch_motion::arrive(
                                "language-popup",
                                div().child(self.popup(window, cx)),
                                0.0,
                                -crate::gpui_shell::motion::DRIFT,
                                cx,
                            )),
                    )
                    .with_priority(1),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_puts_exact_names_and_aliases_before_partial_matches() {
        let all: Vec<SharedString> =
            ["Plain text", "bash", "c", "cpp", "javascript", "json", "typescript"]
                .map(Into::into)
                .to_vec();
        let find = |query: &str| {
            matches(&all, query).iter().map(ToString::to_string).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(find("C"), "c cpp javascript typescript");
        assert_eq!(find("js"), "javascript json");
        assert_eq!(find("sh"), "bash");
        assert_eq!(find("text"), "Plain text");
        assert_eq!(find(" ").split(' ').count(), 8, "no query keeps every language");
        assert_eq!(find("cobol"), "");
    }
}
