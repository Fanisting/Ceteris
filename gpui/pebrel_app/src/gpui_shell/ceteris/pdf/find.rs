//! Find in the PDF viewer: the find bar (Pebrel's search row look), the search on the
//! background executor, stepping through hits and their highlight rectangles.
//!
//! Key design (ported from the Reactor viewer): the search starts 200 ms after the last
//! keystroke, page by page with the document lock taken per page, and a newer query
//! cancels an older one. Hits carry the top of their first box, so stepping to a hit on a
//! page far away scrolls there without loading that page's text. Highlight rectangles are
//! computed only for pages on screen, from the text already on the UI side, and cached per
//! hit, so thousands of hits stay cheap.
//!
//! Do not: search on the UI thread; do not keep hits across documents (a reload reruns
//! the query).

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use ceteris_mupdf::Rect;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Animation, AnimationExt as _, AnyElement, AppContext as _, Context, Entity, Focusable as _,
    InteractiveElement as _, IntoElement as _, ParentElement as _, Styled as _, Subscription, Task,
    Window, div, px,
};

use super::document::{self, Hit};
use super::{PdfView, PdfViewMode};
use crate::gpui_shell::motion::FocusUnderline;
use crate::gpui_shell::prelude::*;
use crate::i18n::Message;

/// Pause after the last keystroke before searching.
const FIND_DEBOUNCE: Duration = Duration::from_millis(200);

pub(super) struct FindState {
    pub open: bool,
    pub input: Entity<InputState>,
    pub focus_line: FocusUnderline,
    _events: Subscription,
    /// Query the hits belong to.
    pub query: String,
    pub hits: Vec<Hit>,
    pub current: Option<usize>,
    pub running: bool,
    pub broken_pages: usize,
    pub error: Option<String>,
    cancel: Arc<AtomicBool>,
    debounce: Option<Task<()>>,
    search: Option<Task<()>>,
    /// Highlight rectangles per hit index, in display points.
    rects: HashMap<usize, Vec<Rect>>,
    /// Bumped each time the bar opens, to replay its entrance.
    pub epoch: u64,
}

impl FindState {
    pub(super) fn new(window: &mut Window, cx: &mut Context<PdfView>) -> Self {
        let language = crate::gpui_shell::config::ui_language(cx);
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(language.text(Message::CeterisPdfFindPlaceholder))
        });
        let events =
            cx.subscribe_in(&input, window, |view, _, event: &InputEvent, _, cx| match event {
                InputEvent::Change => view.schedule_find(cx),
                InputEvent::PressEnter { shift, .. } => view.find_enter(*shift, cx),
                InputEvent::Focus | InputEvent::Blur => {
                    view.find.focus_line.set_focused(matches!(event, InputEvent::Focus));
                    cx.notify();
                },
            });
        Self {
            open: false,
            input,
            focus_line: FocusUnderline::default(),
            _events: events,
            query: String::new(),
            hits: Vec::new(),
            current: None,
            running: false,
            broken_pages: 0,
            error: None,
            cancel: Arc::new(AtomicBool::new(false)),
            debounce: None,
            search: None,
            rects: HashMap::new(),
            epoch: 0,
        }
    }

    /// Drops hits of the replaced document (they index its text).
    pub(super) fn document_changed(&mut self) {
        self.cancel.store(true, Ordering::Release);
        self.search = None;
        self.running = false;
        self.hits.clear();
        self.rects.clear();
        self.current = None;
    }

    /// Hits on `page`: a slice range into `hits` (they are in page order).
    fn hits_on(&self, page: usize) -> std::ops::Range<usize> {
        let start = self.hits.partition_point(|hit| hit.page < page);
        let end = self.hits.partition_point(|hit| hit.page <= page);
        start..end
    }
}

impl PdfView {
    pub(super) fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.find.open {
            self.find.open = true;
            self.find.epoch += 1;
        }
        let input = self.find.input.clone();
        input.update(cx, |input, cx| input.focus(window, cx));
        cx.on_next_frame(window, move |_, window, cx| {
            if input.read(cx).focus_handle(cx).is_focused(window) {
                window.dispatch_action(Box::new(gpui_component::input::SelectAll), cx);
            }
        });
        cx.notify();
    }

    pub(super) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.find.open {
            return;
        }
        self.find.open = false;
        self.find.document_changed();
        self.find.query.clear();
        self.find.debounce = None;
        self.find.error = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn schedule_find(&mut self, cx: &mut Context<Self>) {
        self.find.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FIND_DEBOUNCE).await;
            let _ = this.update(cx, |view, cx| {
                view.find.debounce = None;
                view.run_find(cx);
            });
        }));
    }

    fn find_enter(&mut self, back: bool, cx: &mut Context<Self>) {
        if self.find.debounce.take().is_some() {
            self.run_find(cx);
        } else {
            self.step_find(if back { -1 } else { 1 }, cx);
        }
    }

    /// Searches for the input's text; a newer call cancels an older search.
    pub(super) fn run_find(&mut self, cx: &mut Context<Self>) {
        let query = self.find.input.read(cx).value().to_string();
        self.find.cancel.store(true, Ordering::Release);
        self.find.hits.clear();
        self.find.rects.clear();
        self.find.current = None;
        self.find.error = None;
        self.find.broken_pages = 0;
        self.find.query = query.clone();
        let Some(doc) = self.doc.as_ref().filter(|_| !query.is_empty()) else {
            self.find.running = false;
            self.find.search = None;
            cx.notify();
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.find.cancel = cancel.clone();
        self.find.running = true;
        let (shared, id, count) = (doc.doc.clone(), doc.id, doc.sizes.len());
        let job = cx
            .background_executor()
            .spawn(async move { document::search(&shared, count, &query, &cancel) });
        self.find.search = Some(cx.spawn(async move |this, cx| {
            let Some(found) = job.await else { return };
            let _ = this.update(cx, |view, cx| {
                if view.doc.as_ref().is_none_or(|doc| doc.id != id) {
                    return;
                }
                view.find.running = false;
                view.find.search = None;
                match found {
                    Ok(found) => {
                        view.find.broken_pages = found.broken_pages;
                        view.find.hits = found.hits;
                        view.find.current = (!view.find.hits.is_empty()).then_some(0);
                        view.show_current_hit(cx);
                    },
                    Err(error) => view.find.error = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Runs the open query again (after a reload).
    pub(super) fn rerun_find(&mut self, cx: &mut Context<Self>) {
        if self.find.open && !self.find.input.read(cx).value().is_empty() {
            self.run_find(cx);
        }
    }

    pub(super) fn step_find(&mut self, step: isize, cx: &mut Context<Self>) {
        let count = self.find.hits.len();
        if count == 0 {
            return;
        }
        let current = self.find.current.unwrap_or(0) as isize;
        self.find.current = Some((current + step).rem_euclid(count as isize) as usize);
        self.show_current_hit(cx);
        cx.notify();
    }

    /// Brings the current hit into view: a third from the top in Scroll, its page in Slides.
    fn show_current_hit(&mut self, cx: &mut Context<Self>) {
        let Some(hit) = self.find.current.and_then(|i| self.find.hits.get(i)).cloned() else {
            return;
        };
        match self.mode {
            PdfViewMode::Slides => self.go_to_slide(hit.page, cx),
            PdfViewMode::Scroll => {
                let (_, height) = self.body_size();
                if let Some(layout) = self.scroll_layout() {
                    let y = layout.page_area(hit.page).y + hit.top * layout.scale;
                    self.scroll_y = (y - height / 3.0).clamp(0.0, layout.max_scroll_y(height));
                }
                self.emit_page(cx);
            },
        }
    }

    /// Highlight rectangles of the hits on `page` (display points) and whether each is
    /// the current hit. Empty until the page's text is on the UI side.
    pub(super) fn find_rects(&mut self, page: usize) -> Vec<(Rect, bool)> {
        let range = self.find.hits_on(page);
        if range.is_empty() {
            return Vec::new();
        }
        let Some(text) = self.page_text(page).cloned() else { return Vec::new() };
        let mut out = Vec::new();
        for index in range {
            let rects = self
                .find
                .rects
                .entry(index)
                .or_insert_with(|| text.rects(self.find.hits[index].range.clone()));
            let current = self.find.current == Some(index);
            out.extend(rects.iter().map(|rect| (*rect, current)));
        }
        out
    }

    /// The find bar, floating at the top right of the page area.
    pub(super) fn render_find_bar(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.find.open {
            return None;
        }
        let language = crate::gpui_shell::config::ui_language(cx);
        let t = |message| language.text(message);
        let count = if self.find.running {
            "…".to_owned()
        } else if self.find.query.is_empty() {
            String::new()
        } else {
            language.format(
                Message::CeterisPdfFindCount,
                &[
                    ("current", &self.find.current.map_or(0, |i| i + 1).to_string()),
                    ("total", &self.find.hits.len().to_string()),
                ],
            )
        };
        let note = self.find.error.clone().or_else(|| {
            (self.find.broken_pages > 0).then(|| {
                language.format(
                    Message::CeterisPdfFindBrokenPages,
                    &[("count", &self.find.broken_pages.to_string())],
                )
            })
        });
        let empty = self.find.hits.is_empty();
        let theme = cx.theme();
        let bar = div()
            .id("ceteris-pdf-find")
            .debug_selector(|| "ceteris-pdf-find".to_owned())
            .absolute()
            .top(px(8.0))
            .right(px(20.0))
            .w(px(340.0))
            .occlude()
            .flex()
            .flex_col()
            .rounded(px(crate::gpui_shell::ceteris::look::MENU_RADIUS))
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.foreground)
            .text_size(px(13.0))
            .shadow_sm()
            .on_action(cx.listener(|view, _: &gpui_component::input::Escape, window, cx| {
                view.close_find(window, cx)
            }))
            .child(
                h_flex()
                    .h(px(40.0))
                    .px(px(5.0))
                    .gap(px(2.0))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .border_b_1()
                            .border_color(theme.border.opacity(0.6))
                            .child(
                                Input::new(&self.find.input)
                                    .appearance(false)
                                    .bordered(false)
                                    .focus_bordered(false)
                                    .text_size(px(13.0)),
                            )
                            .child(self.find.focus_line.underline(theme.ring)),
                    )
                    .child(
                        div()
                            .min_w(px(48.0))
                            .flex_shrink_0()
                            .text_right()
                            .text_size(px(11.0))
                            .text_color(theme.muted_foreground)
                            .child(count),
                    )
                    .child(
                        Button::new("ceteris-pdf-find-previous")
                            .ghost()
                            .size(px(28.0))
                            .icon(IconName::ChevronUp)
                            .tooltip(t(Message::CeterisPdfFindPrevious))
                            .disabled(empty)
                            .on_click(cx.listener(|view, _, _, cx| view.step_find(-1, cx))),
                    )
                    .child(
                        Button::new("ceteris-pdf-find-next")
                            .ghost()
                            .size(px(28.0))
                            .icon(IconName::ChevronDown)
                            .tooltip(t(Message::CeterisPdfFindNext))
                            .disabled(empty)
                            .on_click(cx.listener(|view, _, _, cx| view.step_find(1, cx))),
                    )
                    .child(
                        Button::new("ceteris-pdf-find-close")
                            .ghost()
                            .size(px(28.0))
                            .icon(IconName::Close)
                            .tooltip(t(Message::CeterisPdfFindClose))
                            .on_click(
                                cx.listener(|view, _, window, cx| view.close_find(window, cx)),
                            ),
                    ),
            )
            .when_some(note, |bar, note| {
                bar.child(
                    div()
                        .px(px(10.0))
                        .pb(px(8.0))
                        .text_size(px(11.0))
                        .text_color(theme.muted_foreground)
                        .child(note),
                )
            });
        if cx.reduce_motion() {
            return Some(bar.into_any_element());
        }
        let role = crate::motion::MotionRole::Enter.spec();
        Some(
            bar.with_animation(
                ("ceteris-pdf-find-enter", self.find.epoch),
                Animation::new(role.duration).with_easing(move |t| role.easing.sample(t)),
                |bar, t| bar.opacity(t).top(px(8.0 - 6.0 * (1.0 - t))),
            )
            .into_any_element(),
        )
    }
}
