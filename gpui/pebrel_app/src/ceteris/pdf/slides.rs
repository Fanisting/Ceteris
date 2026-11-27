//! Slides mode rules (feature pdf-slides): the wheel turns one page per notch, a click on
//! the left or right half turns back or forward, and the thumbnail strip at the bottom
//! places its thumbnails and keeps the current one in view.
//!
//! Key design (ported from the Electron viewer, PdfJsViewer.tsx and PdfThumbStrip.tsx):
//! * Wheel: deltas add up until [`WHEEL_PAGE_DELTA`]; after a turn a cooldown blocks more
//!   turns. Small deltas (touchpad inertia) during the cooldown push it further, so one
//!   flick turns one page; a mouse notch is a large delta and does not extend it, so
//!   several notches still turn several pages. A pause of [`WHEEL_IDLE_RESET`] drops a
//!   partial sum.
//! * Pages turn only with the mouse (mouse first design): no page shortcuts.
//!
//! Do not: hold page numbers or document state here; the view owns them.

use std::ops::Range;
use std::time::{Duration, Instant};

/// Accumulated wheel pixels that turn one page (a mouse notch is about 100).
pub(crate) const WHEEL_PAGE_DELTA: f32 = 50.0;
/// After a turn, wheel input is ignored for this long.
pub(crate) const WHEEL_COOLDOWN: Duration = Duration::from_millis(280);
/// A partial sum is dropped after the wheel rests this long.
pub(crate) const WHEEL_IDLE_RESET: Duration = Duration::from_millis(200);

/// Thumbnail height in logical pixels.
pub(crate) const THUMB_HEIGHT: f32 = 44.0;
/// Space between thumbnails and at the strip's ends.
pub(crate) const THUMB_GAP: f32 = 6.0;
/// Thumbnails this far outside the strip's view are rendered ahead of time.
pub(crate) const THUMB_PRELOAD: f32 = 400.0;
/// Margin kept beside the current thumbnail when the strip scrolls to show it.
pub(crate) const THUMB_KEEP_PAD: f32 = 8.0;

/// Turns wheel input into page turns.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WheelPager {
    sum: f32,
    last_event: Option<Instant>,
    last_turn: Option<Instant>,
}

impl WheelPager {
    /// Feeds one wheel event; `delta` is positive for "down" (towards later pages).
    /// Returns `Some(1)` for the next page, `Some(-1)` for the previous one.
    pub(crate) fn wheel(&mut self, delta: f32, now: Instant) -> Option<i32> {
        if self.last_event.is_none_or(|last| now.saturating_duration_since(last) > WHEEL_IDLE_RESET)
        {
            self.sum = 0.0;
        }
        self.last_event = Some(now);
        if self.last_turn.is_some_and(|turn| now.saturating_duration_since(turn) < WHEEL_COOLDOWN)
        {
            if delta.abs() < WHEEL_PAGE_DELTA {
                self.last_turn = Some(now);
            }
            return None;
        }
        self.sum += delta;
        if self.sum.abs() < WHEEL_PAGE_DELTA {
            return None;
        }
        let turn = if self.sum > 0.0 { 1 } else { -1 };
        self.sum = 0.0;
        self.last_turn = Some(now);
        Some(turn)
    }
}

/// The page turn of a click at `x` in a stage `width` wide: left half back, right half on.
pub(crate) fn click_turn(x: f32, width: f32) -> i32 {
    if x < width / 2.0 { -1 } else { 1 }
}

/// The page after a turn, kept inside `0..page_count`.
pub(crate) fn turned(page: usize, turn: i32, page_count: usize) -> usize {
    if page_count == 0 {
        return 0;
    }
    page.saturating_add_signed(turn as isize).min(page_count - 1)
}

/// Thumbnail positions along the strip for pages of the given (width, height) in points.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ThumbStrip {
    lefts: Vec<f32>,
    widths: Vec<f32>,
    total: f32,
}

impl ThumbStrip {
    pub(crate) fn new(pages: &[(f32, f32)]) -> Self {
        let mut lefts = Vec::with_capacity(pages.len());
        let mut widths = Vec::with_capacity(pages.len());
        let mut x = THUMB_GAP;
        for (w, h) in pages {
            let width = (w / h.max(1.0) * THUMB_HEIGHT).round().max(1.0);
            lefts.push(x);
            widths.push(width);
            x += width + THUMB_GAP;
        }
        Self { lefts, widths, total: x }
    }

    /// Strip content width, including the gaps at both ends.
    pub(crate) fn total_width(&self) -> f32 {
        self.total
    }

    /// Left edge and width of a thumbnail. Panics on an index out of range.
    pub(crate) fn thumb(&self, page: usize) -> (f32, f32) {
        (self.lefts[page], self.widths[page])
    }

    /// Thumbnails within [`THUMB_PRELOAD`] of the strip view `scroll..scroll + width`.
    pub(crate) fn wanted(&self, scroll: f32, width: f32) -> Range<usize> {
        let from = scroll - THUMB_PRELOAD;
        let to = scroll + width + THUMB_PRELOAD;
        let start = self
            .lefts
            .iter()
            .zip(&self.widths)
            .position(|(left, w)| left + w >= from)
            .unwrap_or(self.lefts.len());
        let end = self.lefts.partition_point(|left| *left <= to).max(start);
        start..end
    }

    /// The page whose thumbnail is under strip content x, if any.
    pub(crate) fn hit(&self, x: f32) -> Option<usize> {
        let page = self.lefts.partition_point(|left| *left <= x).checked_sub(1)?;
        (x <= self.lefts[page] + self.widths[page]).then_some(page)
    }

    /// The strip scroll that shows `page`'s thumbnail with a margin, moving as little as
    /// possible; unchanged when it is already in view.
    pub(crate) fn keep_visible(&self, scroll: f32, view_width: f32, page: usize) -> f32 {
        let max = (self.total - view_width).max(0.0);
        let Some((&left, &width)) = self.lefts.get(page).zip(self.widths.get(page)) else {
            return scroll.clamp(0.0, max);
        };
        let target = if left < scroll {
            left - THUMB_KEEP_PAD
        } else if left + width > scroll + view_width {
            left + width - view_width + THUMB_KEEP_PAD
        } else {
            scroll
        };
        target.clamp(0.0, max)
    }
}

#[cfg(test)]
#[path = "slides_tests.rs"]
mod tests;
