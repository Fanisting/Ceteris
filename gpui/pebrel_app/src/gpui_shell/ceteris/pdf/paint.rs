//! Painting of the PDF viewer: the page area and the thumbnail strip, each a `canvas`
//! fed by a plan computed in render (which pages, where, with which bitmap and highlight
//! rectangles). The plan is plain data so the paint closure needs no view access.
//!
//! Key design: rectangles in the plan are relative to the canvas; paint adds the canvas
//! origin. A page without its bitmap yet is drawn as a blank sheet; a bitmap of an older
//! size is stretched until the new one lands. Prepaint records the canvas bounds (input
//! maps window positions through them) and asks for a new frame when the size changed, so
//! renders follow a pane resize.
//!
//! Do not: decide what to render here (that is `pages.rs`); no engine calls.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Bounds, BorderStyle, ContentMask, Corners, DispatchPhase, Hsla, MouseMoveEvent,
    MouseUpEvent, Pixels, RenderImage, WeakEntity, Window, fill, outline, point, px, size,
};

use super::PdfView;
use crate::ceteris::pdf::layout::Area;

/// One page (or thumbnail) to paint.
pub(super) struct PagePaint {
    pub area: Area,
    pub image: Option<Arc<RenderImage>>,
    /// Highlight rectangles (canvas relative) and their colours.
    pub highlights: Vec<(Area, Hsla)>,
    /// Outline drawn around the page (the current thumbnail), or the hairline border.
    pub outline: Option<(Hsla, f32)>,
}

pub(super) struct Plan {
    pub background: Option<Hsla>,
    pub sheet: Hsla,
    pub border: Hsla,
    pub pages: Vec<PagePaint>,
    pub scrollbars: Vec<(Area, Hsla)>,
}

fn bounds_of(origin: gpui::Point<Pixels>, area: Area) -> Bounds<Pixels> {
    Bounds::new(
        point(origin.x + px(area.x), origin.y + px(area.y)),
        size(px(area.width.max(1.0)), px(area.height.max(1.0))),
    )
}

/// Records the canvas bounds; a size change notifies the view so it lays out again.
pub(super) fn record_bounds(
    store: &Rc<Cell<Bounds<Pixels>>>,
    bounds: Bounds<Pixels>,
    view: &WeakEntity<PdfView>,
    cx: &mut App,
) {
    let old = store.replace(bounds);
    if old.size != bounds.size {
        let view = view.clone();
        cx.defer(move |cx| {
            // Err: the view closed before the deferred call ran.
            let _ = view.update(cx, |view, cx| {
                view.clamp_scroll();
                cx.notify();
            });
        });
    }
}

/// Paints a plan inside `bounds`.
pub(super) fn paint(plan: Plan, bounds: Bounds<Pixels>, window: &mut Window) {
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        if let Some(background) = plan.background {
            window.paint_quad(fill(bounds, background));
        }
        for page in plan.pages {
            let page_bounds = bounds_of(bounds.origin, page.area);
            window.paint_quad(fill(page_bounds, plan.sheet));
            if let Some(image) = page.image
                && let Err(error) = window.paint_image(
                    page_bounds,
                    page_bounds,
                    Corners::all(px(0.0)),
                    image,
                    0,
                    false,
                )
            {
                log::warn!("pdf view: painting a page bitmap failed: {error}");
            }
            for (area, color) in page.highlights {
                window.paint_quad(fill(bounds_of(bounds.origin, area), color));
            }
            let (color, width) = page.outline.unwrap_or((plan.border, 1.0));
            let mut frame = outline(page_bounds, color, BorderStyle::Solid);
            frame.border_widths = px(width).into();
            window.paint_quad(frame);
        }
        for (area, color) in plan.scrollbars {
            let mut thumb = fill(bounds_of(bounds.origin, area), color);
            thumb.corner_radii = Corners::all(px(area.width.min(area.height) / 2.0));
            window.paint_quad(thumb);
        }
    });
}

/// Routes mouse moves and releases anywhere in the window to the view while it drags
/// (selection or scroll bar), so a drag outside the page area keeps working.
pub(super) fn listen_for_drag(view: WeakEntity<PdfView>, window: &mut Window) {
    let moves = view.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase == DispatchPhase::Bubble {
            let _ = moves.update(cx, |view, cx| view.on_window_move(event, cx));
        }
    });
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Bubble {
            let _ = view.update(cx, |view, cx| view.on_window_up(event, cx));
        }
    });
}
