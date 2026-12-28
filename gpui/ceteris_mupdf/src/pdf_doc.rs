//! `PdfDoc`: what the viewer holds for one open PDF. It reads every page's geometry once at
//! open and keeps the inferred text of recently used pages in a small LRU, so hit testing on
//! every mouse move does not ask the engine again.
//!
//! Key design: `&mut self` for anything that touches the cache; the type is `Send` but not
//! `Sync` (it owns a [`Document`]), so a viewer shares it behind a `Mutex`. For long searches
//! the viewer loops over pages with [`PdfDoc::text`] and [`PageText::find`], releasing the
//! lock between pages so clicks and renders get in; [`PdfDoc::find`] is the one call version.
//!
//! Do not: hide a broken page behind a made up size or empty text. A page whose geometry or
//! text fails keeps its error, and the viewer decides how to show it.

use std::collections::{HashMap, VecDeque};
use std::ops::Range;

use crate::document::Document;
use crate::error::Error;
use crate::geometry::{PageGeometry, Size};
use crate::text::{PageText, layout};

/// Pages whose text is kept at once.
pub const PAGE_CACHE_SIZE: usize = 24;

/// One search hit: page and character range in that page's [`PageText`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub page: usize,
    pub range: Range<usize>,
}

/// An open PDF with per page geometry and a text cache; see the module header.
pub struct PdfDoc {
    doc: Document,
    geometry: Vec<Result<PageGeometry, Error>>,
    texts: HashMap<usize, Result<PageText, Error>>,
    /// Most recently used page first.
    recent: VecDeque<usize>,
}

impl PdfDoc {
    /// Opens a PDF from its bytes and reads every page's geometry.
    ///
    /// Errors: those of [`Document::open`]. A single broken page does not fail the open; its
    /// [`PdfDoc::page_size`] returns the error instead.
    pub fn open(bytes: &[u8]) -> Result<Self, Error> {
        let doc = Document::open(bytes)?;
        let geometry = (0..doc.page_count()).map(|page| doc.page_geometry(page)).collect();
        Ok(Self { doc, geometry, texts: HashMap::new(), recent: VecDeque::new() })
    }

    pub fn page_count(&self) -> usize {
        self.doc.page_count()
    }

    /// The engine level document, for calls this type does not wrap.
    pub fn document(&self) -> &Document {
        &self.doc
    }

    /// Page size in display points. Panics on a page index out of range (a caller bug).
    pub fn page_size(&self, page: usize) -> Result<Size, Error> {
        self.geometry[page].clone().map(|g| g.size)
    }

    /// A PDF user space point in display points. Panics on a page index out of range.
    pub fn to_display(&self, page: usize, x: f64, y: f64) -> Result<(f64, f64), Error> {
        self.geometry[page].clone().map(|g| g.user_to_display.apply(x, y))
    }

    /// See [`Document::render_bgra`].
    pub fn render_bgra(&self, page: usize, width: u32, height: u32) -> Result<Vec<u8>, Error> {
        self.doc.render_bgra(page, width, height)
    }

    /// The page's inferred text, from the cache or the engine. A page whose text failed keeps
    /// failing with the same error until it leaves the cache. Panics on a page index out of
    /// range (a caller bug).
    pub fn text(&mut self, page: usize) -> Result<&PageText, Error> {
        assert!(
            page < self.page_count(),
            "PdfDoc::text: page index {page} with {} pages",
            self.page_count()
        );
        if self.texts.contains_key(&page) {
            self.recent.retain(|p| *p != page);
        } else {
            let text = self.doc.chars(page).and_then(|chars| {
                let mut text = layout(&chars);
                text.set_links(self.doc.links(page)?);
                Ok(text)
            });
            self.texts.insert(page, text);
            while self.recent.len() >= PAGE_CACHE_SIZE {
                let oldest = self.recent.pop_back().expect("recent is not empty here");
                self.texts.remove(&oldest);
            }
        }
        self.recent.push_front(page);
        self.texts[&page].as_ref().map_err(Clone::clone)
    }

    /// Every match of `query` in the document in reading order, at most `limit`. Stops at the
    /// first page whose text fails, with that page's error.
    pub fn find(
        &mut self,
        query: &str,
        match_case: bool,
        limit: usize,
    ) -> Result<Vec<Match>, Error> {
        let mut out = Vec::new();
        if query.is_empty() {
            return Ok(out);
        }
        for page in 0..self.page_count() {
            if out.len() >= limit {
                break;
            }
            let hits = self.text(page)?.find(query, match_case);
            out.extend(hits.into_iter().take(limit - out.len()).map(|range| Match { page, range }));
        }
        Ok(out)
    }
}
