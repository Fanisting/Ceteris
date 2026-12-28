//! ceteris_mupdf: the PDF engine of Ceteris' GPUI build. On Windows, MuPDF 1.28.6 (AGPL-3.0) is compiled
//! from source by build.rs and linked statically through a small C shim; this crate wraps it
//! in a safe API and adds the viewer's text logic (selection, hit testing, search).
//! Other systems use hayro, written in Rust, behind the same API (`document_hayro.rs`).
//!
//! Layers, lowest first:
//! * [`Document`]: one open PDF; page geometry, BGRA bitmaps and raw characters.
//! * [`text`]: pure text logic over characters with boxes ([`layout`], [`PageText`]).
//! * [`PdfDoc`]: what a viewer holds; geometry read once, an LRU of page text, search.
//!
//! All coordinates are display points: the page as rendered (crop box and /Rotate applied),
//! origin top left, y down. `Document` and `PdfDoc` are `Send` but not `Sync`; keep a shared
//! one behind a lock. See README.md for build notes.
//!
//! ```compile_fail
//! fn needs_sync<T: Sync>() {}
//! needs_sync::<ceteris_mupdf::Document>();
//! ```
//!
//! Do not: add UI types here; the viewer lives in the app crate.

// One engine per build, both with the same `Document` API: MuPDF on Windows, hayro on every
// other system and on Windows with the `hayro` feature. build.rs makes the same choice.
#[cfg(all(windows, not(feature = "hayro")))]
mod document;
#[cfg(any(not(windows), feature = "hayro"))]
#[path = "document_hayro.rs"]
mod document;
mod error;
#[cfg(all(windows, not(feature = "hayro")))]
mod ffi;
mod geometry;
mod pdf_doc;
pub mod text;

pub use document::Document;
pub use error::{Error, ErrorKind};
pub use geometry::{MAX_PIXELS, MAX_SIDE, PageGeometry, Size, Transform};
pub use pdf_doc::{Match, PAGE_CACHE_SIZE, PdfDoc};
pub use text::{Char, Direction, Link, LinkTarget, PageText, Rect, layout};
