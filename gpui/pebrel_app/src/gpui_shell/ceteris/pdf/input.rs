//! Mouse, wheel and key handling of the PDF viewer: text selection by drag and multi
//! click, scroll bars, wheel scrolling and Ctrl+wheel zoom, page turning in Slides, the
//! thumbnail strip, copy and select all, and the Scroll | Slides switch.
//!
//! Key design: positions arrive in window coordinates and are turned into page points
//! through the same layout the paint used (`body` bounds written at prepaint). Hit testing
//! reads page text already on the UI side; a page whose text is not loaded yet starts
//! loading and the press only clears the selection. Zoom keeps the middle of the view in
//! place (`layout::Anchor`). Slides turn pages with the mouse only: a plain click on the
//! left or right half, one wheel notch, the strip or the toolbar arrows.
//!
//! Links: a plain click on a link opens it (http and https in the browser) or shows the
//! linked page; it wins over the Slides half page turn.
//!
//! Do not: add keys that turn pages (mouse first, features/pdf-slides-view.md).

use std::time::Instant;

use gpui::{
    ClipboardItem, Context, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    ScrollWheelEvent, Window, px,
};

use ceteris_mupdf::LinkTarget;

use super::document;
use super::{Drag, PdfView, PdfViewEvent, PdfViewMode};
use crate::ceteris::pdf::layout::{self, PagePoint};
use crate::ceteris::pdf::selection::{TextPos, drag_focus};
use crate::ceteris::pdf::slides;

/// Wheel lines become this many pixels (about 100 px per notch, as in Chromium).
const WHEEL_LINE: f32 = 33.0;
/// Width of the strip along the right (and bottom) edge that grabs the scroll bar.
pub(super) const SCROLLBAR_HIT: f32 = 14.0;
/// Hit test tolerance in screen pixels: press, then drag (more forgiving).
const PRESS_TOLERANCE: f32 = 6.0;
const DRAG_TOLERANCE: f32 = 12.0;
/// Dragging a selection this close to the top or bottom edge scrolls.
const AUTOSCROLL_EDGE: f32 = 20.0;
const AUTOSCROLL_STEP: f32 = 30.0;

impl PdfView {
    /// A window position relative to the page area.
    pub(super) fn to_body(&self, position: Point<Pixels>) -> (f32, f32) {
        let origin = self.body.get().origin;
        (f32::from(position.x - origin.x), f32::from(position.y - origin.y))
    }

    /// The page point under a body point and the scale (pixels per point) it is drawn at.
    fn page_point(&mut self, x: f32, y: f32) -> Option<(PagePoint, f32)> {
        match self.mode {
            PdfViewMode::Scroll => {
                let layout = self.scroll_layout()?;
                Some((layout.page_at(x + self.scroll_x, y + self.scroll_y)?, layout.scale))
            },
            PdfViewMode::Slides => {
                let page = self.slide;
                let (area, scale) = self.slide_fit(page)?;
                let size = self.doc.as_ref()?.sizes[page];
                Some((layout::point_in_area(page, size, area, scale, x, y), scale))
            },
        }
    }

    /// The character under a body point within `tolerance` screen pixels.
    fn char_at(
        &mut self,
        x: f32,
        y: f32,
        tolerance: f32,
        cx: &mut Context<Self>,
    ) -> Option<TextPos> {
        let (point, scale) = self.page_point(x, y)?;
        let Some(text) = self.page_text(point.page) else {
            self.ensure_text(point.page, cx);
            return None;
        };
        let tolerance = f64::from(tolerance / scale + 2.0);
        text.char_at(point.x, point.y, tolerance).map(|index| TextPos::new(point.page, index))
    }

    pub(super) fn on_body_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        if self.doc.is_none() {
            return;
        }
        let (x, y) = self.to_body(event.position);
        if self.mode == PdfViewMode::Scroll && self.press_scrollbar(x, y) {
            cx.notify();
            return;
        }
        let hit = self.char_at(x, y, PRESS_TOLERANCE, cx);
        let turn = event.click_count == 1;
        self.drag = Some(Drag::Select { moved: false, turn });
        match (hit, event.click_count) {
            (None, _) => self.selection.clear(),
            (Some(pos), 1) => self.selection.set(pos, pos),
            (Some(pos), clicks) => {
                let text = self.page_text(pos.page).expect("char_at found text on this page");
                let range =
                    if clicks == 2 { text.word_at(pos.index) } else { text.line_at(pos.index) };
                self.selection
                    .set(TextPos::new(pos.page, range.start), TextPos::new(pos.page, range.end));
                // A multi click selected something: releasing it must not turn the slide.
                self.drag = Some(Drag::Select { moved: true, turn: false });
            },
        }
        cx.notify();
    }

    /// Starts a scroll bar drag when the press is on a bar; returns whether it was.
    fn press_scrollbar(&mut self, x: f32, y: f32) -> bool {
        let (width, height) = self.body_size();
        let Some(layout) = self.scroll_layout() else { return false };
        if x >= width - SCROLLBAR_HIT
            && let Some((start, length)) =
                layout::scrollbar_thumb(height, layout.content_height(), self.scroll_y)
        {
            let grab = if (start..start + length).contains(&y) { y - start } else { length / 2.0 };
            self.drag = Some(Drag::ScrollbarY { grab });
            self.scroll_y = layout::offset_for_thumb(height, layout.content_height(), y - grab);
            return true;
        }
        if y >= height - SCROLLBAR_HIT
            && let Some((start, length)) =
                layout::scrollbar_thumb(width, layout.content_width(), self.scroll_x)
        {
            let grab = if (start..start + length).contains(&x) { x - start } else { length / 2.0 };
            self.drag = Some(Drag::ScrollbarX { grab });
            self.scroll_x = layout::offset_for_thumb(width, layout.content_width(), x - grab);
            return true;
        }
        false
    }

    /// Mouse moves anywhere in the window while a drag runs (registered at paint).
    pub(super) fn on_window_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(drag) = self.drag else { return };
        if event.pressed_button.is_none() {
            // The release happened outside the window.
            self.drag = None;
            return;
        }
        let (x, y) = self.to_body(event.position);
        let (width, height) = self.body_size();
        match drag {
            Drag::ScrollbarY { grab } => {
                if let Some(layout) = self.scroll_layout() {
                    self.scroll_y =
                        layout::offset_for_thumb(height, layout.content_height(), y - grab);
                }
                self.emit_page(cx);
            },
            Drag::ScrollbarX { grab } => {
                if let Some(layout) = self.scroll_layout() {
                    self.scroll_x =
                        layout::offset_for_thumb(width, layout.content_width(), x - grab);
                }
            },
            Drag::Select { turn, .. } => {
                let Some(anchor) = self.selection.anchor() else { return };
                if let Some(hit) = self.char_at(x, y, DRAG_TOLERANCE, cx) {
                    let focus = drag_focus(anchor, hit.page, hit.index);
                    if self.selection.extend_to(focus) {
                        self.drag = Some(Drag::Select { moved: true, turn });
                    }
                }
                if self.mode == PdfViewMode::Scroll {
                    if y < AUTOSCROLL_EDGE {
                        self.scroll_y -= AUTOSCROLL_STEP;
                    } else if y > height - AUTOSCROLL_EDGE {
                        self.scroll_y += AUTOSCROLL_STEP;
                    }
                    self.clamp_scroll();
                }
            },
        }
        cx.notify();
    }

    /// Follow the link under a body point, if any. External links open in the browser
    /// (http and https only); internal links show their page. Returns whether one was hit.
    fn follow_link(&mut self, x: f32, y: f32, cx: &mut Context<Self>) -> bool {
        let Some((point, _)) = self.page_point(x, y) else { return false };
        let Some(link) = self.page_text(point.page).and_then(|text| text.link_at(point.x, point.y))
        else {
            return false;
        };
        match link.target.clone() {
            LinkTarget::Page(page) => {
                log::info!("ceteris pdf link to page {}", page + 1);
                match self.mode {
                    PdfViewMode::Slides => self.go_to_slide(page, cx),
                    PdfViewMode::Scroll => {
                        let (_, height) = self.body_size();
                        if let Some(layout) = self.scroll_layout() {
                            self.scroll_y = layout.scroll_to_page(page, height);
                        }
                        self.clamp_scroll();
                        self.emit_page(cx);
                    },
                }
            },
            LinkTarget::Uri(uri) => {
                let lower = uri.to_ascii_lowercase();
                if lower.starts_with("http://") || lower.starts_with("https://") {
                    log::info!("ceteris pdf link opens {uri}");
                    cx.open_url(&uri);
                } else {
                    log::info!("ceteris pdf link ignored (not http or https): {uri}");
                }
            },
        }
        true
    }

    /// Mouse release anywhere in the window (registered at paint).
    pub(super) fn on_window_up(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else { return };
        // A plain click (no drag) on a link follows it, before any page turn.
        if let Drag::Select { moved: false, turn: true } = drag {
            let (x, y) = self.to_body(event.position);
            if self.follow_link(x, y, cx) {
                self.selection.clear();
                cx.notify();
                return;
            }
        }
        if let Drag::Select { moved: false, turn: true } = drag
            && self.mode == PdfViewMode::Slides
        {
            let (x, y) = self.to_body(event.position);
            let (width, height) = self.body_size();
            if (0.0..=width).contains(&x) && (0.0..=height).contains(&y) {
                self.turn_slide(slides::click_turn(x, width), cx);
            }
        }
        cx.notify();
    }

    pub(super) fn on_body_wheel(
        &mut self,
        event: &ScrollWheelEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        let delta = event.delta.pixel_delta(px(WHEEL_LINE));
        let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
        match self.mode {
            PdfViewMode::Slides => {
                // No zoom in Slides: the whole page is always visible.
                if event.modifiers.control {
                    return;
                }
                let down = if dy.abs() >= dx.abs() { -dy } else { -dx };
                if let Some(turn) = self.wheel.wheel(down, Instant::now()) {
                    self.turn_slide(turn, cx);
                }
            },
            PdfViewMode::Scroll if event.modifiers.control => {
                // One notch (three lines, about 100 px) is one zoom step.
                let steps = dy / (3.0 * WHEEL_LINE);
                self.set_zoom(self.zoom * layout::WHEEL_ZOOM_STEP.powf(steps), cx);
            },
            PdfViewMode::Scroll => {
                self.scroll_y -= dy;
                self.scroll_x -= dx;
                self.clamp_scroll();
                self.emit_page(cx);
                cx.notify();
            },
        }
    }

    /// Sets the Scroll mode zoom, keeping the middle of the view on the same spot.
    pub(super) fn set_zoom(&mut self, zoom: f32, cx: &mut Context<Self>) {
        if self.mode != PdfViewMode::Scroll {
            return;
        }
        let zoom = layout::clamp_zoom(zoom);
        if (zoom - self.zoom).abs() < 1e-4 {
            return;
        }
        let (width, height) = self.body_size();
        let Some(old) = self.scroll_layout().filter(|layout| layout.page_count() > 0) else {
            self.zoom = zoom;
            cx.notify();
            return;
        };
        let anchor = old.anchor(self.scroll_y, height);
        self.zoom = zoom;
        if let Some(new) = self.scroll_layout() {
            self.scroll_y = new.scroll_for(anchor, height);
            self.scroll_x = layout::rescale_scroll_x(
                self.scroll_x,
                width,
                old.content_width(),
                new.content_width(),
            );
        }
        self.clamp_scroll();
        cx.notify();
    }

    pub(super) fn switch_mode(&mut self, mode: PdfViewMode, cx: &mut Context<Self>) {
        if self.mode == mode {
            return;
        }
        let page = self.current_page();
        self.mode = mode;
        self.drag = None;
        self.bump_generation();
        match mode {
            PdfViewMode::Slides => {
                self.slide = page;
                self.slide_epoch += 1;
                self.wheel = Default::default();
                self.keep_thumb_visible();
            },
            PdfViewMode::Scroll => {
                let (_, height) = self.body_size();
                if let Some(layout) = self.scroll_layout() {
                    self.scroll_y = layout.scroll_to_page(page, height);
                }
                // Thumbnails are not shown in Scroll; free them.
                for slot in &mut self.thumbs {
                    slot.task = None;
                    slot.requested = None;
                    self.to_drop.extend(slot.image.take());
                }
            },
        }
        cx.emit(PdfViewEvent::ModeChanged(mode));
        self.emit_page(cx);
        cx.notify();
    }

    /// Turns the slide by `turn` pages (Slides mode).
    pub(super) fn turn_slide(&mut self, turn: i32, cx: &mut Context<Self>) {
        let count = self.doc.as_ref().map_or(0, |doc| doc.sizes.len());
        self.go_to_slide(slides::turned(self.slide, turn, count), cx);
    }

    pub(super) fn go_to_slide(&mut self, page: usize, cx: &mut Context<Self>) {
        let count = self.doc.as_ref().map_or(0, |doc| doc.sizes.len());
        let page = page.min(count.saturating_sub(1));
        if page != self.slide {
            self.slide = page;
            self.slide_epoch += 1;
        }
        self.keep_thumb_visible();
        self.emit_page(cx);
        cx.notify();
    }

    fn keep_thumb_visible(&mut self) {
        if let Some(strip) = self.thumb_strip() {
            self.strip_scroll =
                strip.keep_visible(self.strip_scroll, self.strip_width(), self.slide);
        }
    }

    /// Previous or next page from the toolbar, in either mode.
    pub(super) fn step_page(&mut self, step: i32, cx: &mut Context<Self>) {
        match self.mode {
            PdfViewMode::Slides => self.turn_slide(step, cx),
            PdfViewMode::Scroll => {
                let count = self.doc.as_ref().map_or(0, |doc| doc.sizes.len());
                let page = slides::turned(self.current_page(), step, count);
                let (_, height) = self.body_size();
                if let Some(layout) = self.scroll_layout() {
                    self.scroll_y = layout.scroll_to_page(page, height);
                }
                self.emit_page(cx);
                cx.notify();
            },
        }
    }

    pub(super) fn on_strip_down(
        &mut self,
        event: &MouseDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let origin = self.strip.get().origin;
        let x = f32::from(event.position.x - origin.x) + self.strip_scroll;
        if let Some(page) = self.thumb_strip().as_ref().and_then(|strip| strip.hit(x)) {
            self.go_to_slide(page, cx);
        }
    }

    pub(super) fn on_strip_wheel(
        &mut self,
        event: &ScrollWheelEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        let delta = event.delta.pixel_delta(px(WHEEL_LINE));
        // Vertical wheels scroll the strip sideways, so a mouse without a tilt wheel works.
        let shift = if delta.y != px(0.0) { delta.y } else { delta.x };
        let Some(strip) = self.thumb_strip() else { return };
        let max = (strip.total_width() - self.strip_width()).max(0.0);
        self.strip_scroll = (self.strip_scroll - f32::from(shift)).clamp(0.0, max);
        cx.notify();
    }

    pub(super) fn copy_selection(&mut self, cx: &mut Context<Self>) {
        let Some((start, end)) = self.selection.ordered().filter(|(s, e)| s != e) else { return };
        let Some(doc) = self.doc.as_ref() else { return };
        let shared = doc.doc.clone();
        let job =
            cx.background_executor().spawn(async move { document::copy_text(&shared, start, end) });
        cx.spawn(async move |_, cx| match job.await {
            Ok(text) => cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(text))),
            Err(error) => log::warn!("pdf view: copy failed: {error}"),
        })
        .detach();
    }

    pub(super) fn select_all(&mut self, cx: &mut Context<Self>) {
        let count = self.doc.as_ref().map_or(0, |doc| doc.sizes.len());
        // The end index is clamped to the last page's text wherever it is used, so the
        // last page's length is not needed here.
        self.selection.select_all(count, usize::MAX);
        cx.notify();
    }
}
