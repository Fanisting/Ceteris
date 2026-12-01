//! The safe wrapper over the C shim: one open PDF, its pages' geometry, bitmaps and
//! characters. No text logic here (that is `text.rs`), no caching (that is `pdf_doc.rs`).
//!
//! Key design: one MuPDF context per document. `Document` is `Send` but not `Sync`: MuPDF
//! contexts are not thread safe, so callers that share one keep it behind a lock, while
//! different documents render on different threads at the same time.
//!
//! Do not: call `fz_*` functions directly (longjmp errors), or hide a failed call behind a
//! default value; every engine failure comes back as an [`Error`].

use std::marker::PhantomData;
use std::ptr::{self, NonNull};

use crate::error::{Error, ErrorKind};
use crate::ffi;
use crate::text::{Char, Direction, Link, LinkTarget, Rect};

/// Largest bitmap [`Document::render_bgra`] makes, in pixels (64 MB of BGRA).
pub const MAX_PIXELS: u64 = 16_000_000;
/// Largest bitmap side [`Document::render_bgra`] makes, in pixels.
pub const MAX_SIDE: u32 = 65_535;

/// A page size in display points (crop box and /Rotate applied).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

/// An affine map `(x, y) -> (a x + c y + e, b x + d y + f)`, PDF's matrix order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Transform {
    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (self.a * x + self.c * y + self.e, self.b * x + self.d * y + self.f)
    }
}

/// A page's size and its PDF user space to display points map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageGeometry {
    pub size: Size,
    pub user_to_display: Transform,
}

/// One open PDF; see the module header for threading.
pub struct Document {
    raw: NonNull<ffi::CmDoc>,
    page_count: usize,
    // The raw pointer already makes this !Send and !Sync; Send is granted below, Sync never.
    _not_sync: PhantomData<std::cell::Cell<()>>,
}

// SAFETY: the cm_doc owns its fz_context and nothing else refers to it, so moving it to
// another thread is fine; using it from two threads at once is not, hence no Sync.
unsafe impl Send for Document {}

impl Document {
    /// Opens a PDF from its bytes (MuPDF copies them).
    ///
    /// Errors: [`ErrorKind::Damaged`] for bytes MuPDF cannot read as a PDF,
    /// [`ErrorKind::Encrypted`] for a password protected file, [`ErrorKind::Engine`] when
    /// the page count cannot be read.
    pub fn open(bytes: &[u8]) -> Result<Self, Error> {
        const OP: &str = "Document::open";
        let mut raw = ptr::null_mut();
        let mut err = ffi::CmErr::new();
        // SAFETY: bytes outlive the call (MuPDF copies them); raw and err are valid out pointers.
        let code = unsafe { ffi::cm_open(bytes.as_ptr(), bytes.len(), &mut raw, &mut err) };
        if code != ffi::OK {
            let detail = format!("{} bytes: {}", bytes.len(), err.message());
            return Err(match code {
                ffi::ERR_ENCRYPTED => Error::new(OP, ErrorKind::Encrypted, detail),
                ffi::ERR_PARSE => Error::new(OP, ErrorKind::Damaged, detail),
                _ => Error::new(OP, ErrorKind::Engine, format!("code {code}, {detail}")),
            });
        }
        let raw =
            NonNull::new(raw).expect("cm_open returned OK with a NULL document; shim.c is broken");
        let mut doc = Self { raw, page_count: 0, _not_sync: PhantomData };
        let mut count = 0i32;
        // SAFETY: doc.raw is a live cm_doc; count and err are valid out pointers.
        let code = unsafe { ffi::cm_page_count(doc.raw.as_ptr(), &mut count, &mut err) };
        if code != ffi::OK || count < 0 {
            return Err(Error::new(
                OP,
                ErrorKind::Engine,
                format!("counting pages: code {code}, {}", err.message()),
            ));
        }
        doc.page_count = count as usize;
        Ok(doc)
    }

    pub fn page_count(&self) -> usize {
        self.page_count
    }

    /// The page's size in display points and its user space map, in one engine call.
    pub fn page_geometry(&self, page: usize) -> Result<PageGeometry, Error> {
        const OP: &str = "Document::page_geometry";
        let index = self.check_page(OP, page)?;
        let (mut w, mut h, mut m) = (0f64, 0f64, [0f64; 6]);
        let mut err = ffi::CmErr::new();
        // SAFETY: live cm_doc, index checked, out pointers valid (m has the 6 slots the shim writes).
        let code = unsafe {
            ffi::cm_page_geometry(
                self.raw.as_ptr(),
                index,
                &mut w,
                &mut h,
                m.as_mut_ptr(),
                &mut err,
            )
        };
        if code != ffi::OK {
            return Err(Error::new(
                OP,
                ErrorKind::Page,
                format!("page {} geometry: {}", page + 1, err.message()),
            ));
        }
        if !(w > 0.0 && h > 0.0) {
            return Err(Error::new(
                OP,
                ErrorKind::Page,
                format!("page {} has an empty box ({w} x {h} points)", page + 1),
            ));
        }
        let [a, b, c, d, e, f] = m;
        Ok(PageGeometry {
            size: Size { width: w, height: h },
            user_to_display: Transform { a, b, c, d, e, f },
        })
    }

    /// Page size in display points: the page as rendered, crop box and /Rotate applied.
    pub fn page_size(&self, page: usize) -> Result<Size, Error> {
        self.page_geometry(page).map(|g| g.size)
    }

    /// Maps PDF user space (origin bottom left of the media box, y up) to display points.
    pub fn user_to_display(&self, page: usize) -> Result<Transform, Error> {
        self.page_geometry(page).map(|g| g.user_to_display)
    }

    /// Renders a page stretched to `width` x `height` pixels as premultiplied BGRA on white
    /// paper, stride `width * 4`.
    ///
    /// Errors: [`ErrorKind::TooLarge`] above [`MAX_PIXELS`] or [`MAX_SIDE`],
    /// [`ErrorKind::InvalidArgument`] for a zero size or a page out of range,
    /// [`ErrorKind::Engine`] when MuPDF fails while drawing.
    pub fn render_bgra(&self, page: usize, width: u32, height: u32) -> Result<Vec<u8>, Error> {
        const OP: &str = "Document::render_bgra";
        let index = self.check_page(OP, page)?;
        if width == 0 || height == 0 {
            return Err(Error::new(
                OP,
                ErrorKind::InvalidArgument,
                format!("page {} at {width}x{height} pixels", page + 1),
            ));
        }
        if u64::from(width) * u64::from(height) > MAX_PIXELS
            || width > MAX_SIDE
            || height > MAX_SIDE
        {
            return Err(Error::new(
                OP,
                ErrorKind::TooLarge,
                format!(
                    "page {} at {width}x{height} exceeds {MAX_PIXELS} pixels or {MAX_SIDE} per side",
                    page + 1
                ),
            ));
        }
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        let mut err = ffi::CmErr::new();
        // SAFETY: live cm_doc; the buffer is exactly width * height * 4 bytes, both sides fit i32 (<= 65535).
        let code = unsafe {
            ffi::cm_render(
                self.raw.as_ptr(),
                index,
                width as i32,
                height as i32,
                pixels.as_mut_ptr(),
                pixels.len(),
                &mut err,
            )
        };
        if code != ffi::OK {
            return Err(Error::new(
                OP,
                ErrorKind::Engine,
                format!("page {} at {width}x{height}: code {code}, {}", page + 1, err.message()),
            ));
        }
        Ok(pixels)
    }

    /// The page's characters in MuPDF's reading order, boxes in display points.
    pub fn chars(&self, page: usize) -> Result<Vec<Char>, Error> {
        const OP: &str = "Document::chars";
        let index = self.check_page(OP, page)?;
        let mut raw = ptr::null_mut();
        let mut count = 0usize;
        let mut err = ffi::CmErr::new();
        // SAFETY: live cm_doc, index checked, out pointers valid.
        let code =
            unsafe { ffi::cm_chars(self.raw.as_ptr(), index, &mut raw, &mut count, &mut err) };
        if code != ffi::OK {
            return Err(Error::new(
                OP,
                ErrorKind::Page,
                format!("page {} text: {}", page + 1, err.message()),
            ));
        }
        if count == 0 {
            return Ok(Vec::new());
        }
        // SAFETY: on OK with count > 0 the shim returns a malloc'ed array of count cm_char.
        let slice = unsafe { std::slice::from_raw_parts(raw, count) };
        let chars = slice
            .iter()
            .map(|c| Char {
                ch: char::from_u32(c.cp).unwrap_or(char::REPLACEMENT_CHARACTER),
                rect: Rect {
                    x: f64::from(c.x),
                    y: f64::from(c.y),
                    width: f64::from(c.w),
                    height: f64::from(c.h),
                },
                dir: match c.dir {
                    0 => Direction::Right,
                    1 => Direction::Down,
                    2 => Direction::Left,
                    3 => Direction::Up,
                    other => {
                        panic!("cm_chars returned direction {other}; shim.c only writes 0 to 3")
                    },
                },
            })
            .collect();
        // SAFETY: raw came from cm_chars and is freed once.
        unsafe { ffi::cm_free_chars(raw) };
        Ok(chars)
    }

    /// The page's links, boxes in display points. An internal link whose target cannot be
    /// resolved is kept as a URI.
    pub fn links(&self, page: usize) -> Result<Vec<Link>, Error> {
        const OP: &str = "Document::links";
        let index = self.check_page(OP, page)?;
        let mut raw = ptr::null_mut();
        let mut count = 0usize;
        let mut err = ffi::CmErr::new();
        // SAFETY: live cm_doc, index checked, out pointers valid.
        let code =
            unsafe { ffi::cm_links(self.raw.as_ptr(), index, &mut raw, &mut count, &mut err) };
        if code != ffi::OK {
            return Err(Error::new(
                OP,
                ErrorKind::Page,
                format!("page {} links: {}", page + 1, err.message()),
            ));
        }
        if count == 0 {
            return Ok(Vec::new());
        }
        // SAFETY: on OK with count > 0 the shim returns a malloc'ed array of count cm_link.
        let slice = unsafe { std::slice::from_raw_parts(raw, count) };
        let links = slice
            .iter()
            .map(|l| {
                let bytes: Vec<u8> =
                    l.uri.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
                let uri = String::from_utf8_lossy(&bytes).into_owned();
                let target = match usize::try_from(l.page) {
                    Ok(page) if page < self.page_count => LinkTarget::Page(page),
                    _ => LinkTarget::Uri(uri),
                };
                Link {
                    rect: Rect {
                        x: f64::from(l.x),
                        y: f64::from(l.y),
                        width: f64::from(l.w),
                        height: f64::from(l.h),
                    },
                    target,
                }
            })
            .collect();
        // SAFETY: raw came from cm_links and is freed once.
        unsafe { ffi::cm_free_links(raw) };
        Ok(links)
    }

    fn check_page(&self, op: &'static str, page: usize) -> Result<i32, Error> {
        if page >= self.page_count {
            return Err(Error::new(
                op,
                ErrorKind::InvalidArgument,
                format!("page index {page} with {} pages", self.page_count),
            ));
        }
        Ok(page as i32)
    }
}

impl Drop for Document {
    fn drop(&mut self) {
        // SAFETY: raw came from cm_open and is closed exactly once.
        unsafe { ffi::cm_close(self.raw.as_ptr()) };
    }
}
