//! Text selection of the PDF viewer: an anchor and a focus in (page, character) space,
//! the drag rule and the
//! text a copy produces.
//!
//! Key design (ported from the Reactor viewer, PdfView.cs): character indices are those of
//! `ceteris_mupdf::PageText` (one per char, inferred line breaks are "\r\n"). A selection
//! may span pages; the end is exclusive. Dragging forward includes the character under the
//! pointer, dragging backward starts at it, so the highlight always covers what the pointer
//! touched.
//!
//! Do not: hit test or read page text here; the view does that with `PageText`.

use std::ops::Range;

/// A character position: page and index in that page's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct TextPos {
    pub page: usize,
    pub index: usize,
}

impl TextPos {
    pub(crate) fn new(page: usize, index: usize) -> Self {
        Self { page, index }
    }
}

/// Anchor (where the press started) and focus (where the pointer is now).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Selection {
    anchor: Option<TextPos>,
    focus: Option<TextPos>,
}

impl Selection {
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Selects `anchor..focus` (either order).
    pub(crate) fn set(&mut self, anchor: TextPos, focus: TextPos) {
        self.anchor = Some(anchor);
        self.focus = Some(focus);
    }

    pub(crate) fn anchor(&self) -> Option<TextPos> {
        self.anchor
    }

    /// Moves the focus; returns whether anything changed. Without an anchor nothing happens.
    pub(crate) fn extend_to(&mut self, focus: TextPos) -> bool {
        if self.anchor.is_none() || self.focus == Some(focus) {
            return false;
        }
        self.focus = Some(focus);
        true
    }

    /// Start and end in document order, or `None` when nothing is selected.
    pub(crate) fn ordered(&self) -> Option<(TextPos, TextPos)> {
        let (a, f) = (self.anchor?, self.focus?);
        Some(if a <= f { (a, f) } else { (f, a) })
    }

    /// True when no character is selected (no anchor, or a bare caret).
    pub(crate) fn is_empty(&self) -> bool {
        self.ordered().is_none_or(|(start, end)| start == end)
    }

    /// The selected range on `page` whose text has `page_len` characters; `None` when the
    /// selection does not cover any character there.
    pub(crate) fn page_range(&self, page: usize, page_len: usize) -> Option<Range<usize>> {
        let (start, end) = self.ordered()?;
        if page < start.page || page > end.page {
            return None;
        }
        let from = if page == start.page { start.index.min(page_len) } else { 0 };
        let to = if page == end.page { end.index.min(page_len) } else { page_len };
        (to > from).then_some(from..to)
    }

    /// Selects every character of a document whose last page has `last_page_len`
    /// characters. Does nothing without pages.
    pub(crate) fn select_all(&mut self, page_count: usize, last_page_len: usize) {
        if page_count == 0 {
            return;
        }
        self.set(TextPos::new(0, 0), TextPos::new(page_count - 1, last_page_len));
    }
}

/// The focus while dragging from `anchor` over character `hit` of `page`.
pub(crate) fn drag_focus(anchor: TextPos, page: usize, hit: usize) -> TextPos {
    let forward = page > anchor.page || (page == anchor.page && hit >= anchor.index);
    TextPos::new(page, if forward { hit + 1 } else { hit })
}

/// The text of the selection `start..end`. `page_text(page, from, to)` returns that page's
/// text from `from` to `to` (`None` = to the end of the page). Pages are joined by a line
/// break and the inferred "\r\n" breaks become "\n".
///
/// Errors: the first error `page_text` returns.
pub(crate) fn selected_text<E>(
    start: TextPos,
    end: TextPos,
    mut page_text: impl FnMut(usize, usize, Option<usize>) -> Result<String, E>,
) -> Result<String, E> {
    let mut parts = Vec::with_capacity(end.page - start.page + 1);
    for page in start.page..=end.page {
        let from = if page == start.page { start.index } else { 0 };
        let to = (page == end.page).then_some(end.index);
        parts.push(page_text(page, from, to)?);
    }
    Ok(parts.join("\n").replace("\r\n", "\n"))
}

#[cfg(test)]
#[path = "selection_tests.rs"]
mod tests;
