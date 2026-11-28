//! Engine work of the PDF viewer, run on GPUI's background executor: reading and opening
//! the file, rendering a page, loading page text, searching and copying. Every function
//! here may block on the document lock or the disk; none may be called from render.
//!
//! Key design: the `PdfDoc` sits behind a `Mutex` and each job takes the lock for one page
//! at a time, so a long search or copy lets renders in between pages. A render first
//! checks the view's layout generation and returns `Stale` without locking when the layout
//! moved on (zooming queues many renders). A poisoned lock (a panic inside MuPDF) is
//! reported as an error the user sees, not hidden.
//!
//! Do not: touch view state or GPUI entities here; results go back through `cx.spawn`.

use std::ops::Range;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use ceteris_mupdf::{PageText, PdfDoc};
use gpui::RenderImage;

use crate::ceteris::pdf::layout::PageSize;
use crate::ceteris::pdf::refresh::FileStamp;
use crate::ceteris::pdf::selection::{TextPos, selected_text};

/// Size given to a page whose geometry MuPDF cannot read (US Letter), so the page still
/// gets a slot that shows its error.
const BROKEN_PAGE: PageSize = PageSize { width: 612.0, height: 792.0 };

/// Most find hits kept; more would only slow the highlight pass.
pub(super) const FIND_LIMIT: usize = 10_000;

/// A document on screen.
pub(super) struct Loaded {
    /// Distinguishes documents across reloads; results for an older id are dropped.
    pub id: u64,
    pub doc: Arc<Mutex<PdfDoc>>,
    pub sizes: Vec<PageSize>,
    /// Per page geometry error (the page shows it instead of a bitmap).
    pub broken: Vec<Option<String>>,
}

/// A freshly parsed document, not yet on screen.
pub(super) struct Opened {
    pub doc: PdfDoc,
    pub sizes: Vec<PageSize>,
    pub broken: Vec<Option<String>>,
    pub elapsed: Duration,
    pub bytes: usize,
}

/// Result of one open request.
pub(super) struct OpenOutcome {
    /// Stamp before reading; `None` when the file could not be stat'ed.
    pub stamp: Option<FileStamp>,
    /// The file changed while it was read: the bytes may be half old, half new.
    pub changed: bool,
    pub result: Result<Opened, String>,
}

/// Reads and parses the file. Measures read plus parse time.
pub(super) fn open_file(path: &Path) -> OpenOutcome {
    let started = Instant::now();
    let stamp = std::fs::metadata(path).ok().map(|meta| FileStamp::of(&meta));
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => return OpenOutcome { stamp, changed: false, result: Err(error.to_string()) },
    };
    let after = std::fs::metadata(path).ok().map(|meta| FileStamp::of(&meta));
    let changed = stamp.is_none() || after != stamp;
    let result = PdfDoc::open(&bytes).map(|doc| {
        let mut sizes = Vec::with_capacity(doc.page_count());
        let mut broken = Vec::with_capacity(doc.page_count());
        for page in 0..doc.page_count() {
            match doc.page_size(page) {
                Ok(size) => {
                    sizes.push(PageSize { width: size.width as f32, height: size.height as f32 });
                    broken.push(None);
                },
                Err(error) => {
                    sizes.push(sizes.last().copied().unwrap_or(BROKEN_PAGE));
                    broken.push(Some(error.to_string()));
                },
            }
        }
        Opened { doc, sizes, broken, elapsed: started.elapsed(), bytes: bytes.len() }
    });
    OpenOutcome { stamp, changed, result: result.map_err(|error| error.to_string()) }
}

/// Takes the document lock; a poisoned lock becomes an error with a next step.
pub(super) fn lock(doc: &Mutex<PdfDoc>) -> Result<MutexGuard<'_, PdfDoc>, String> {
    doc.lock().map_err(|_| {
        "PDF engine state is broken after an earlier failure inside MuPDF. Close the file and \
         open it again; if it keeps happening, the file triggers an engine bug."
            .to_owned()
    })
}

/// What a render job produced.
pub(super) enum RenderOutcome {
    /// The layout moved on before the job started; nothing was rendered.
    Stale,
    Done {
        image: Result<Arc<RenderImage>, String>,
        elapsed: Duration,
        /// The page's text, when the job was asked to load it too.
        text: Option<Result<Arc<PageText>, String>>,
    },
}

/// Renders one page at `width x height` device pixels, then (optionally) loads its text
/// under the same lock. `generation` is `Some((shared, wanted))` for page renders, so a
/// job queued before a zoom returns `Stale` without locking.
pub(super) fn render_page(
    doc: &Mutex<PdfDoc>,
    generation: Option<(&AtomicU64, u64)>,
    page: usize,
    width: u32,
    height: u32,
    want_text: bool,
) -> RenderOutcome {
    if generation.is_some_and(|(shared, wanted)| shared.load(Ordering::Acquire) != wanted) {
        return RenderOutcome::Stale;
    }
    let mut guard = match lock(doc) {
        Ok(guard) => guard,
        Err(error) => {
            return RenderOutcome::Done { image: Err(error), elapsed: Duration::ZERO, text: None };
        },
    };
    let started = Instant::now();
    let pixels = guard.render_bgra(page, width, height);
    let elapsed = started.elapsed();
    let text = want_text
        .then(|| guard.text(page).map(|text| Arc::new(text.clone())).map_err(|e| e.to_string()));
    drop(guard);
    let image = pixels.map_err(|error| error.to_string()).and_then(|pixels| {
        // MuPDF hands premultiplied BGRA on white, which is what GPUI's atlas takes; the
        // RgbaImage type is only the container.
        image::RgbaImage::from_raw(width, height, pixels)
            .map(|buffer| Arc::new(RenderImage::new([image::Frame::new(buffer)])))
            .ok_or_else(|| {
                format!(
                    "Rendering page {} gave a buffer that does not match {width}x{height}. \
                     Possible causes: an engine bug or a size change during render. Zoom or \
                     reload to render it again.",
                    page + 1
                )
            })
    });
    RenderOutcome::Done { image, elapsed, text }
}

/// Loads one page's text.
pub(super) fn load_text(doc: &Mutex<PdfDoc>, page: usize) -> Result<Arc<PageText>, String> {
    let mut guard = lock(doc)?;
    guard.text(page).map(|text| Arc::new(text.clone())).map_err(|error| error.to_string())
}

/// One find hit: page, character range and the top of its first box (display points),
/// so the view can scroll to it without that page's text.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Hit {
    pub page: usize,
    pub range: Range<usize>,
    pub top: f32,
}

/// Search result: hits in reading order and pages whose text could not be read.
pub(super) struct Found {
    pub hits: Vec<Hit>,
    pub broken_pages: usize,
}

/// Case insensitive search over the whole document, one page per lock. Returns `None`
/// when `cancel` was set (a newer query replaced this one).
pub(super) fn search(
    doc: &Mutex<PdfDoc>,
    page_count: usize,
    query: &str,
    cancel: &AtomicBool,
) -> Option<Result<Found, String>> {
    let mut hits = Vec::new();
    let mut broken_pages = 0;
    for page in 0..page_count {
        if cancel.load(Ordering::Acquire) {
            return None;
        }
        let mut guard = match lock(doc) {
            Ok(guard) => guard,
            Err(error) => return Some(Err(error)),
        };
        let text = match guard.text(page) {
            Ok(text) => text,
            Err(error) => {
                log::warn!("pdf view: find skipped page={page}: {error}");
                broken_pages += 1;
                continue;
            },
        };
        for range in text.find(query, false) {
            let top = text.rects(range.clone()).first().map_or(0.0, |rect| rect.y as f32);
            hits.push(Hit { page, range, top });
            if hits.len() >= FIND_LIMIT {
                return Some(Ok(Found { hits, broken_pages }));
            }
        }
    }
    Some(Ok(Found { hits, broken_pages }))
}

/// The text of the selection `start..end`, one page per lock.
pub(super) fn copy_text(
    doc: &Mutex<PdfDoc>,
    start: TextPos,
    end: TextPos,
) -> Result<String, String> {
    selected_text(start, end, |page, from, to| {
        let mut guard = lock(doc)?;
        let text = guard.text(page).map_err(|error| error.to_string())?;
        let to = to.unwrap_or(text.len());
        Ok(text.text_of(from..to))
    })
}
