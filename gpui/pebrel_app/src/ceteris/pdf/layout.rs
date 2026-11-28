//! Page layout of the PDF viewer: where every page sits in Scroll mode, which pages are on
//! screen, which page and point lie under the mouse, how big a page bitmap should be, and
//! where to scroll so a zoom keeps the middle of the view in place. Slides mode fits one
//! page into the stage ([`fit_page`]).
//!
//! Key design (ported from the Reactor viewer, PdfView.cs):
//! * Zoom 1 fits the widest page to the view width, but never past [`MAX_FIT`] times the
//!   page's natural size, so a narrow PDF in a wide pane is not blown up.
//! * A zoom keeps "the spot in the middle of the view" as a page and a fraction of its
//!   height ([`Anchor`]), not as a pixel offset, so the fixed padding and gaps do not drift
//!   as the pages grow.
//! * Bitmaps are rendered at screen pixels but capped at [`MAX_RENDER_PIXELS`]; past the cap
//!   the bitmap is drawn scaled up, which keeps memory and render time bounded at high zoom.
//!
//! Do not: keep view state here (scroll offsets live in the view); no GPUI types.

use std::ops::Range;

/// Space around the pages in Scroll mode, in logical pixels.
pub(crate) const PAD: f32 = 16.0;
/// Space between pages in Scroll mode.
pub(crate) const GAP: f32 = 12.0;
/// Width kept free for the vertical scroll bar when fitting the page width.
pub(crate) const SCROLLBAR_RESERVE: f32 = 16.0;
/// Fit width never scales a page past this factor of its natural size.
pub(crate) const MAX_FIT: f32 = 1.6;
pub(crate) const MIN_ZOOM: f32 = 0.3;
pub(crate) const MAX_ZOOM: f32 = 5.0;
/// Zoom factor of one Ctrl+wheel notch.
pub(crate) const WHEEL_ZOOM_STEP: f32 = 1.1;
/// Zoom factor of the buttons and Ctrl+plus / minus.
pub(crate) const BUTTON_ZOOM_STEP: f32 = 1.25;
/// Pixel cap of one page bitmap (32 MB of BGRA). Lower than the engine's own limit
/// (`ceteris_mupdf::MAX_PIXELS`) because every page on screen holds one in the GPU atlas.
pub(crate) const MAX_RENDER_PIXELS: f64 = 8_000_000.0;
/// Longest bitmap side; the Direct3D 11 texture limit used by GPUI's atlas.
pub(crate) const MAX_RENDER_SIDE: f64 = 16_384.0;

/// A page size in display points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PageSize {
    pub width: f32,
    pub height: f32,
}

/// A rectangle in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Area {
    pub(crate) fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.width && y >= self.y && y <= self.y + self.height
    }
}

/// A point on a page: the page index and the point in that page's display points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PagePoint {
    pub page: usize,
    pub x: f64,
    pub y: f64,
}

/// The spot in the middle of the view: a page and a fraction of its height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Anchor {
    pub page: usize,
    pub fraction: f32,
}

/// Pages stacked top to bottom (Scroll mode) for one view width and zoom.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ScrollLayout {
    /// Logical pixels per display point.
    pub scale: f32,
    /// Top of each page in content coordinates.
    tops: Vec<f32>,
    sizes: Vec<PageSize>,
    content_width: f32,
    content_height: f32,
}

/// Clamps a zoom factor to the supported range.
pub(crate) fn clamp_zoom(zoom: f32) -> f32 {
    zoom.clamp(MIN_ZOOM, MAX_ZOOM)
}

/// The scale at zoom 1: the widest page fits the view width, at most [`MAX_FIT`].
pub(crate) fn fit_width_scale(pages: &[PageSize], view_width: f32) -> f32 {
    let widest = pages.iter().map(|page| page.width).fold(0.0_f32, f32::max).max(1.0);
    let room = (view_width - 2.0 * PAD - SCROLLBAR_RESERVE).max(100.0);
    (room / widest).min(MAX_FIT)
}

impl ScrollLayout {
    pub(crate) fn new(pages: &[PageSize], view_width: f32, zoom: f32) -> Self {
        let scale = fit_width_scale(pages, view_width) * clamp_zoom(zoom);
        let mut tops = Vec::with_capacity(pages.len());
        let mut y = PAD;
        let mut widest = 0.0_f32;
        for page in pages {
            tops.push(y);
            y += page.height * scale + GAP;
            widest = widest.max(page.width * scale);
        }
        let content_height = if pages.is_empty() { 2.0 * PAD } else { y - GAP + PAD };
        Self {
            scale,
            tops,
            sizes: pages.to_vec(),
            content_width: (widest + 2.0 * PAD).max(view_width),
            content_height,
        }
    }

    pub(crate) fn page_count(&self) -> usize {
        self.sizes.len()
    }

    pub(crate) fn content_width(&self) -> f32 {
        self.content_width
    }

    pub(crate) fn content_height(&self) -> f32 {
        self.content_height
    }

    /// Largest vertical scroll offset for a view this tall.
    pub(crate) fn max_scroll_y(&self, view_height: f32) -> f32 {
        (self.content_height - view_height).max(0.0)
    }

    /// Largest horizontal scroll offset for a view this wide.
    pub(crate) fn max_scroll_x(&self, view_width: f32) -> f32 {
        (self.content_width - view_width).max(0.0)
    }

    /// A page's rectangle in content coordinates (centred horizontally). Panics on a page
    /// index out of range (a caller bug).
    pub(crate) fn page_area(&self, page: usize) -> Area {
        let size = self.sizes[page];
        let width = size.width * self.scale;
        Area {
            x: (self.content_width - width) / 2.0,
            y: self.tops[page],
            width,
            height: size.height * self.scale,
        }
    }

    /// Pages that intersect the content band `top..top + height`; empty without pages.
    pub(crate) fn visible(&self, top: f32, height: f32) -> Range<usize> {
        if self.sizes.is_empty() {
            return 0..0;
        }
        let bottom = top + height.max(1.0);
        // The last page starting above the band; when the band starts in the gap below it,
        // the next page is the first one on screen.
        let mut first = self.tops.partition_point(|page_top| *page_top <= top).saturating_sub(1);
        if first + 1 < self.sizes.len()
            && self.tops[first] + self.sizes[first].height * self.scale < top
        {
            first += 1;
        }
        let end = self.tops.partition_point(|page_top| *page_top <= bottom).max(first + 1);
        first..end
    }

    /// The page and page point under a content point. Above the first page counts as the
    /// first page, below the last as the last, and a point in a gap as the page above it;
    /// the point is clamped into the page. `None` without pages.
    pub(crate) fn page_at(&self, x: f32, y: f32) -> Option<PagePoint> {
        if self.sizes.is_empty() {
            return None;
        }
        let page = self.tops.partition_point(|page_top| *page_top <= y).saturating_sub(1);
        let area = self.page_area(page);
        let size = self.sizes[page];
        Some(PagePoint {
            page,
            x: f64::from(((x - area.x) / self.scale).clamp(0.0, size.width)),
            y: f64::from(((y - area.y) / self.scale).clamp(0.0, size.height)),
        })
    }

    /// The spot in the middle of a view scrolled to `scroll_y`. Panics without pages.
    pub(crate) fn anchor(&self, scroll_y: f32, view_height: f32) -> Anchor {
        let middle = scroll_y + view_height / 2.0;
        let page = self.tops.partition_point(|page_top| *page_top <= middle).saturating_sub(1);
        let height = (self.sizes[page].height * self.scale).max(1.0);
        Anchor { page, fraction: (middle - self.tops[page]) / height }
    }

    /// The scroll offset that puts `anchor` back in the middle of the view, clamped.
    pub(crate) fn scroll_for(&self, anchor: Anchor, view_height: f32) -> f32 {
        let page = anchor.page.min(self.sizes.len().saturating_sub(1));
        if self.sizes.is_empty() {
            return 0.0;
        }
        let target = self.tops[page] + anchor.fraction * self.sizes[page].height * self.scale
            - view_height / 2.0;
        target.clamp(0.0, self.max_scroll_y(view_height))
    }

    /// The scroll offset that shows the top of `page` (with the padding above it).
    pub(crate) fn scroll_to_page(&self, page: usize, view_height: f32) -> f32 {
        if self.sizes.is_empty() {
            return 0.0;
        }
        let page = page.min(self.sizes.len() - 1);
        (self.tops[page] - PAD).clamp(0.0, self.max_scroll_y(view_height))
    }

    /// The page holding the middle of the view; the "current page" of Scroll mode.
    pub(crate) fn current_page(&self, scroll_y: f32, view_height: f32) -> usize {
        if self.sizes.is_empty() {
            return 0;
        }
        self.anchor(scroll_y, view_height).page
    }
}

/// Bitmap size in device pixels for a page drawn `width x height` logical pixels on a
/// screen with `device_scale`, capped by [`MAX_RENDER_PIXELS`] and [`MAX_RENDER_SIDE`]
/// with the aspect ratio kept. Never below one pixel.
pub(crate) fn raster_size(width: f32, height: f32, device_scale: f32) -> (u32, u32) {
    let pw = f64::from(width * device_scale).max(1.0);
    let ph = f64::from(height * device_scale).max(1.0);
    let by_pixels = (MAX_RENDER_PIXELS / (pw * ph)).sqrt();
    let by_side = MAX_RENDER_SIDE / pw.max(ph);
    let shrink = by_pixels.min(by_side).min(1.0);
    ((pw * shrink).floor().max(1.0) as u32, (ph * shrink).floor().max(1.0) as u32)
}

/// One page fitted into a stage `width x height` with `pad` free on every side, centred.
/// Returns the page area and its scale.
pub(crate) fn fit_page(page: PageSize, width: f32, height: f32, pad: f32) -> (Area, f32) {
    let room_w = (width - 2.0 * pad).max(1.0);
    let room_h = (height - 2.0 * pad).max(1.0);
    let scale = (room_w / page.width.max(1.0)).min(room_h / page.height.max(1.0));
    let (w, h) = (page.width * scale, page.height * scale);
    (Area { x: (width - w) / 2.0, y: (height - h) / 2.0, width: w, height: h }, scale)
}

/// The page point under a stage point for a page drawn at `area` with `scale`, clamped
/// into the page.
pub(crate) fn point_in_area(
    page: usize,
    size: PageSize,
    area: Area,
    scale: f32,
    x: f32,
    y: f32,
) -> PagePoint {
    PagePoint {
        page,
        x: f64::from(((x - area.x) / scale).clamp(0.0, size.width)),
        y: f64::from(((y - area.y) / scale).clamp(0.0, size.height)),
    }
}

/// The scroll offset that keeps the horizontal middle of the view in place when the
/// content width changes from `old_width` to `new_width`.
pub(crate) fn rescale_scroll_x(
    scroll_x: f32,
    view_width: f32,
    old_width: f32,
    new_width: f32,
) -> f32 {
    let middle = (scroll_x + view_width / 2.0) / old_width.max(1.0);
    (middle * new_width - view_width / 2.0).clamp(0.0, (new_width - view_width).max(0.0))
}

/// Shortest scroll bar thumb, in logical pixels.
pub(crate) const MIN_THUMB: f32 = 24.0;

/// Scroll bar thumb along one axis: `(start, length)` in a track `view` long, for content
/// `content` long scrolled to `offset`. `None` when everything fits.
pub(crate) fn scrollbar_thumb(view: f32, content: f32, offset: f32) -> Option<(f32, f32)> {
    if content <= view || view <= 0.0 {
        return None;
    }
    let length = (view * view / content).clamp(MIN_THUMB.min(view), view);
    let max_offset = content - view;
    let start = offset.clamp(0.0, max_offset) / max_offset * (view - length);
    Some((start, length))
}

/// The scroll offset that puts the thumb's start at `thumb_start` (the inverse of
/// [`scrollbar_thumb`]), clamped.
pub(crate) fn offset_for_thumb(view: f32, content: f32, thumb_start: f32) -> f32 {
    let Some((_, length)) = scrollbar_thumb(view, content, 0.0) else { return 0.0 };
    let travel = (view - length).max(1.0);
    (thumb_start / travel * (content - view)).clamp(0.0, content - view)
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;
