//! The hayro engine: the same [`Document`] API as `document.rs`, on hayro, a PDF renderer
//! written in Rust. It is the engine on every system except Windows, and on Windows with the
//! `hayro` feature. No text logic here (`text.rs`), no page cache (`pdf_doc.rs`).
//!
//! Key design:
//! * hayro has no text API, so [`TextDevice`] records every glyph the page draws: Unicode from
//!   the font's ToUnicode map or glyph names, box from the glyph's transform. A ligature
//!   ("fi") becomes several characters that split its box.
//! * hayro has no link API, so [`Document::links`] reads the page's /Annots, and named
//!   destinations (what LaTeX's hyperref writes for citations and contents) through the
//!   catalog's /Dests dictionary and /Names tree.
//! * The caches keep parsed fonts between calls. They borrow from the `Pdf`, so `Document`
//!   owns both and erases that lifetime; see the SAFETY notes.
//! * hayro is young and may panic on odd files. A panic becomes an [`Error`], never a crash.
//! * Chinese, Japanese and Korean fonts a PDF does not embed come from the system
//!   ([`cjk_font`]); the 14 standard fonts come with hayro.
//!
//! Do not: hand out anything that holds the caches (that would break `Send`), or hide a
//! failed call behind a default value.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use hayro::hayro_interpret::font::{FontData, FontQuery, Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::{BfString, CidFamily};
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, interpret_page,
};
use hayro::hayro_syntax::object::{Array, Dict, MaybeRef, Name, Object, Rect as PdfRect};
use hayro::hayro_syntax::page::Page;
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use hayro::kurbo::{Affine, BezPath, Point, Rect as KurboRect};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{RenderCache, RenderSettings, render_into};

use crate::error::{Error, ErrorKind};
use crate::geometry::{MAX_PIXELS, MAX_SIDE, PageGeometry, Size, Transform};
use crate::text::{Char, Direction, Link, LinkTarget, Rect};

/// Deepest /Names tree followed; real ones have 2 or 3 levels, a damaged one may loop.
const MAX_NAME_TREE_DEPTH: usize = 16;

/// One open PDF; see the module header. `Send` but not `Sync`, like the MuPDF engine.
pub struct Document {
    // Field order matters: the caches borrow from `pdf` and must drop first.
    render_cache: RenderCache<'static>,
    text_cache: InterpreterCache<'static>,
    settings: InterpreterSettings,
    pdf: Box<Pdf>,
}

// SAFETY: the caches use Rc, which is only unsafe to move while a clone stays behind on the
// old thread. Every clone lives inside this Document (hayro keeps no thread locals and no
// method returns one), so all of them move together. Use from two threads at once is still
// ruled out, because the Rc fields keep Document !Sync.
unsafe impl Send for Document {}

impl Document {
    /// Opens a PDF from its bytes (copied).
    ///
    /// Errors: [`ErrorKind::Damaged`] for bytes hayro cannot read as a PDF or a PDF without
    /// pages, [`ErrorKind::Encrypted`] for a password protected file.
    pub fn open(bytes: &[u8]) -> Result<Self, Error> {
        const OP: &str = "Document::open";
        let size = bytes.len();
        let pdf = guard(OP, ErrorKind::Damaged, "opening the file", || {
            let pdf = Pdf::new(bytes.to_vec());
            // Pages are read lazily; reading them here keeps a panic inside this guard.
            pdf.map(|pdf| (pdf.pages().len(), pdf))
        })?;
        match pdf {
            Ok((0, _)) => {
                Err(Error::new(OP, ErrorKind::Damaged, format!("{size} bytes: no pages found")))
            },
            Ok((_, pdf)) => Ok(Self {
                render_cache: RenderCache::new(),
                text_cache: InterpreterCache::new(),
                settings: settings(),
                pdf: Box::new(pdf),
            }),
            Err(e @ LoadPdfError::Decryption(_)) => {
                Err(Error::new(OP, ErrorKind::Encrypted, format!("{size} bytes: {e}")))
            },
            Err(e) => Err(Error::new(OP, ErrorKind::Damaged, format!("{size} bytes: {e}"))),
        }
    }

    pub fn page_count(&self) -> usize {
        self.pdf.pages().len()
    }

    /// The page's size in display points and its user space map.
    pub fn page_geometry(&self, page: usize) -> Result<PageGeometry, Error> {
        const OP: &str = "Document::page_geometry";
        let p = self.page(OP, page)?;
        let (w, h) = p.render_dimensions();
        if !(w > 0.0 && h > 0.0) {
            return Err(Error::new(
                OP,
                ErrorKind::Page,
                format!("page {} has an empty box ({w} x {h} points)", page + 1),
            ));
        }
        let [a, b, c, d, e, f] = p.initial_transform(true).to_kurbo().as_coeffs();
        Ok(PageGeometry {
            size: Size { width: f64::from(w), height: f64::from(h) },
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
    /// [`ErrorKind::Engine`] when hayro fails while drawing.
    pub fn render_bgra(&self, page: usize, width: u32, height: u32) -> Result<Vec<u8>, Error> {
        const OP: &str = "Document::render_bgra";
        let p = self.page(OP, page)?;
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
        let size = self.page_size(page)?;
        let transform = Affine::scale_non_uniform(
            f64::from(width) / size.width,
            f64::from(height) / size.height,
        ) * p.initial_transform(true).to_kurbo();
        let what = format!("page {} at {width}x{height}", page + 1);
        guard(OP, ErrorKind::Engine, &what, || {
            // SAFETY: gives the erased lifetime back as the borrow of self.pdf that `p` has.
            let cache = unsafe {
                std::mem::transmute::<&RenderCache<'static>, &RenderCache<'_>>(&self.render_cache)
            };
            // Both sides are at most MAX_SIDE = u16::MAX, checked above.
            let mut ctx = RenderContext::new(width as u16, height as u16);
            render_into(p, cache, &self.settings, &RenderSettings::default(), &mut ctx, transform);
            ctx.flush();
            let mut pixmap = Pixmap::new(ctx.width(), ctx.height());
            ctx.render_with(
                &mut pixmap,
                &mut Resources::default(),
                RasterizerSettings { target_init: TargetInit::Clear(WHITE), ..Default::default() },
            );
            pixmap.data().iter().flat_map(|px| [px.b, px.g, px.r, px.a]).collect()
        })
    }

    /// The page's characters in the order the page draws them, boxes in display points.
    /// Glyphs without a known character are U+FFFD.
    pub fn chars(&self, page: usize) -> Result<Vec<Char>, Error> {
        const OP: &str = "Document::chars";
        let p = self.page(OP, page)?;
        let (w, h) = p.render_dimensions();
        let visible = KurboRect::new(0.0, 0.0, f64::from(w), f64::from(h));
        guard(OP, ErrorKind::Page, &format!("page {} text", page + 1), || {
            // SAFETY: as in render_bgra.
            let cache = unsafe {
                std::mem::transmute::<&InterpreterCache<'static>, &InterpreterCache<'_>>(
                    &self.text_cache,
                )
            };
            let mut context = Context::new(
                p.initial_transform(true).to_kurbo(),
                visible,
                cache,
                p.xref(),
                self.settings.clone(),
            );
            let mut device = TextDevice { chars: Vec::new(), visible };
            interpret_page(p, &mut context, &mut device);
            device.chars
        })
    }

    /// The page's links, boxes in display points. An internal link whose target cannot be
    /// resolved is kept as a URI (`#name`), as the MuPDF engine does.
    pub fn links(&self, page: usize) -> Result<Vec<Link>, Error> {
        const OP: &str = "Document::links";
        let p = self.page(OP, page)?;
        let to_display = self.user_to_display(page)?;
        guard(OP, ErrorKind::Page, &format!("page {} links", page + 1), || {
            let Some(annots) = p.raw().get::<Array<'_>>("Annots") else {
                return Vec::new();
            };
            annots
                .filter_iter::<Dict<'_>>()
                .filter(|a| a.get::<Name<'_>>("Subtype").is_some_and(|s| s.as_ref() == b"Link"))
                .filter_map(|a| {
                    let r = a.get::<PdfRect>("Rect")?;
                    let (ax, ay) = to_display.apply(r.x0, r.y0);
                    let (bx, by) = to_display.apply(r.x1, r.y1);
                    let rect = Rect::new(ax.min(bx), ay.min(by), (ax - bx).abs(), (ay - by).abs());
                    Some(Link { rect, target: self.link_target(&a)? })
                })
                .collect()
        })
    }

    /// Where a link annotation goes: /Dest, or an /A action of type GoTo or URI. Other
    /// actions (launch a program, JavaScript, another file) are not links here.
    fn link_target(&self, annot: &Dict<'_>) -> Option<LinkTarget> {
        if let Some(dest) = annot.get::<Object<'_>>("Dest") {
            return self.destination(dest);
        }
        let action = annot.get::<Dict<'_>>("A")?;
        match action.get::<Name<'_>>("S")?.as_ref() {
            b"GoTo" => self.destination(action.get::<Object<'_>>("D")?),
            b"URI" => {
                let uri = action.get::<Object<'_>>("URI")?.into_string()?;
                Some(LinkTarget::Uri(String::from_utf8_lossy(uri.as_bytes()).into_owned()))
            },
            _ => None,
        }
    }

    /// An explicit destination (`[page /XYZ ...]`) or a named one.
    fn destination(&self, dest: Object<'_>) -> Option<LinkTarget> {
        let name = match dest {
            Object::Array(a) => return self.destination_page(&a).map(LinkTarget::Page),
            Object::String(s) => s.as_bytes().to_vec(),
            Object::Name(n) => n.as_ref().to_vec(),
            _ => return None,
        };
        Some(match self.named_page(&name) {
            Some(page) => LinkTarget::Page(page),
            None => LinkTarget::Uri(format!("#{}", String::from_utf8_lossy(&name))),
        })
    }

    /// The page an explicit destination names, by reference or (written by some tools) index.
    fn destination_page(&self, dest: &Array<'_>) -> Option<usize> {
        match dest.raw_iter().next()? {
            MaybeRef::Ref(r) => {
                let id = r.into();
                self.pdf.pages().iter().position(|p| p.raw().obj_id() == Some(id))
            },
            MaybeRef::NotRef(o) => {
                let index = usize::try_from(o.into_i32()?).ok()?;
                (index < self.page_count()).then_some(index)
            },
        }
    }

    fn named_page(&self, name: &[u8]) -> Option<usize> {
        let xref = self.pdf.xref();
        let catalog = xref.get::<Dict<'_>>(xref.root_id())?;
        // PDF 1.1 keeps names in a dictionary, later versions in a tree.
        let dest = catalog
            .get::<Dict<'_>>("Dests")
            .and_then(|d| d.get::<Object<'_>>(name))
            .or_else(|| {
                let tree = catalog.get::<Dict<'_>>("Names")?.get::<Dict<'_>>("Dests")?;
                find_name(&tree, name, MAX_NAME_TREE_DEPTH)
            })?;
        match dest {
            Object::Array(a) => self.destination_page(&a),
            Object::Dict(d) => self.destination_page(&d.get::<Array<'_>>("D")?),
            _ => None,
        }
    }

    fn page(&self, op: &'static str, page: usize) -> Result<&Page<'_>, Error> {
        self.pdf.pages().get(page).ok_or_else(|| {
            Error::new(
                op,
                ErrorKind::InvalidArgument,
                format!("page index {page} with {} pages", self.page_count()),
            )
        })
    }
}

/// Looks a name up in a PDF name tree. /Limits (first and last name of a branch) prunes, so
/// a book with thousands of destinations reads only one path.
fn find_name<'a>(node: &Dict<'a>, name: &[u8], depth: usize) -> Option<Object<'a>> {
    if let Some(limits) = node.get::<Array<'_>>("Limits") {
        let mut ends = limits.iter::<Object<'_>>().filter_map(Object::into_string);
        if let (Some(first), Some(last)) = (ends.next(), ends.next())
            && (name < first.as_bytes() || name > last.as_bytes())
        {
            return None;
        }
    }
    if let Some(names) = node.get::<Array<'a>>("Names") {
        let mut items = names.iter::<Object<'a>>();
        while let (Some(key), Some(value)) = (items.next(), items.next()) {
            if key.into_string().is_some_and(|k| k.as_bytes() == name) {
                return Some(value);
            }
        }
    }
    let kids = node.get::<Array<'a>>("Kids")?;
    let depth = depth.checked_sub(1)?;
    kids.filter_iter::<Dict<'a>>().find_map(|kid| find_name(&kid, name, depth))
}

/// Runs an engine call and turns a panic inside hayro into an [`Error`].
fn guard<T>(
    op: &'static str,
    kind: ErrorKind,
    what: &str,
    f: impl FnOnce() -> T,
) -> Result<T, Error> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|panic| {
        let reason = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied())
            .unwrap_or("no message");
        Error::new(op, kind, format!("{what}: hayro panicked: {reason}"))
    })
}

fn settings() -> InterpreterSettings {
    InterpreterSettings {
        font_resolver: Arc::new(|query| match query {
            FontQuery::Standard(s) => Some(s.get_font_data()),
            FontQuery::Fallback(f) => f
                .character_collection
                .as_ref()
                .and_then(|cc| cjk_font(&cc.family, f.is_serif))
                .or_else(|| Some(f.pick_standard_font().get_font_data())),
        }),
        ..Default::default()
    }
}

/// The system font for a Chinese, Japanese or Korean character collection, as (file, face
/// index in it). `None` for other collections.
#[cfg(windows)]
fn cjk_file(family: &CidFamily, serif: bool) -> Option<(&'static str, u32)> {
    Some(match (family, serif) {
        (CidFamily::AdobeGB1, true) => ("simsun.ttc", 0),
        (CidFamily::AdobeGB1, false) => ("msyh.ttc", 0),
        (CidFamily::AdobeCNS1, true) => ("mingliub.ttc", 0),
        (CidFamily::AdobeCNS1, false) => ("msjh.ttc", 0),
        (CidFamily::AdobeJapan1, true) => ("msmincho.ttc", 0),
        (CidFamily::AdobeJapan1, false) => ("msgothic.ttc", 0),
        (CidFamily::AdobeKorea1, _) => ("malgun.ttf", 0),
        _ => return None,
    })
}

/// See the Windows version. PingFang is left out: macOS does not keep it at a fixed path.
#[cfg(target_os = "macos")]
fn cjk_file(family: &CidFamily, serif: bool) -> Option<(&'static str, u32)> {
    Some(match (family, serif) {
        // Songti.ttc: face 6 is Songti SC Regular, 7 is Songti TC Regular.
        (CidFamily::AdobeGB1, true) => ("Supplemental/Songti.ttc", 6),
        (CidFamily::AdobeCNS1, true) => ("Supplemental/Songti.ttc", 7),
        (CidFamily::AdobeGB1, false) => ("Hiragino Sans GB.ttc", 0),
        // STHeiti Light.ttc: face 0 is Heiti TC Light.
        (CidFamily::AdobeCNS1, false) => ("STHeiti Light.ttc", 0),
        (CidFamily::AdobeJapan1, true) => ("ヒラギノ明朝 ProN.ttc", 0),
        (CidFamily::AdobeJapan1, false) => ("ヒラギノ角ゴシック W3.ttc", 0),
        (CidFamily::AdobeKorea1, true) => ("Supplemental/AppleMyungjo.ttf", 0),
        (CidFamily::AdobeKorea1, false) => ("AppleSDGothicNeo.ttc", 0),
        _ => return None,
    })
}

/// Other systems have no fixed font files; hayro's own fonts are used.
#[cfg(not(any(windows, target_os = "macos")))]
fn cjk_file(_: &CidFamily, _: bool) -> Option<(&'static str, u32)> {
    None
}

#[cfg(windows)]
fn font_folder() -> std::path::PathBuf {
    let root = std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into());
    std::path::PathBuf::from(root).join("Fonts")
}

#[cfg(not(windows))]
fn font_folder() -> std::path::PathBuf {
    "/System/Library/Fonts".into()
}

/// The font of [`cjk_file`], read once per process; `None` when it is not installed.
fn cjk_font(family: &CidFamily, serif: bool) -> Option<(FontData, u32)> {
    static FONTS: OnceLock<Mutex<HashMap<&'static str, Option<FontData>>>> = OnceLock::new();
    let (file, face) = cjk_file(family, serif)?;
    // The map only gains whole entries, so it is still good after a panic elsewhere.
    let mut fonts =
        FONTS.get_or_init(Default::default).lock().unwrap_or_else(PoisonError::into_inner);
    let data = fonts.entry(file).or_insert_with(|| {
        std::fs::read(font_folder().join(file)).ok().map(|bytes| Arc::new(bytes) as FontData)
    });
    data.clone().map(|d| (d, face))
}

/// Records glyphs as characters; draws nothing.
struct TextDevice {
    chars: Vec<Char>,
    /// The page. Text outside it (hidden by the crop box) cannot be selected or found.
    visible: KurboRect,
}

impl<'a> Device<'a> for TextDevice {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}

    // Every draw mode counts, invisible text too: the OCR layer of a scan is text to select.
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
            let text: Vec<char> = match glyph.as_unicode() {
                Some(BfString::Char(c)) => vec![c],
                Some(BfString::String(s)) => s.chars().collect(),
                None => vec![char::REPLACEMENT_CHARACTER],
            };
            // Glyph space is 1000 units per em; half an em when the font gives no width.
            let advance = match &**glyph {
                Glyph::Outline(g) => g.advance_width(),
                Glyph::Type3(g) => g.advance_width(),
            }
            .filter(|a| a.is_finite() && *a > 0.0)
            .map_or(500.0, f64::from);
            let full = props.transform * glyph.transform();
            let bbox = full.transform_rect_bbox(KurboRect::new(0.0, -200.0, advance, 800.0));
            if text.is_empty() || !bbox.is_finite() || !bbox.overlaps(self.visible) {
                continue;
            }
            let start = full * Point::new(0.0, 0.0);
            let end = full * Point::new(advance, 0.0);
            let (dx, dy) = (end.x - start.x, end.y - start.y);
            let dir = match (dx.abs() >= dy.abs(), dx >= 0.0, dy >= 0.0) {
                (true, true, _) => Direction::Right,
                (true, false, _) => Direction::Left,
                (false, _, true) => Direction::Down,
                (false, _, false) => Direction::Up,
            };
            let n = text.len() as f64;
            let (w, h) = (bbox.width() / n, bbox.height() / n);
            for (i, ch) in text.into_iter().enumerate() {
                let i = i as f64;
                let rect = match dir {
                    Direction::Right => Rect::new(bbox.x0 + w * i, bbox.y0, w, bbox.height()),
                    Direction::Left => {
                        Rect::new(bbox.x1 - w * (i + 1.0), bbox.y0, w, bbox.height())
                    },
                    Direction::Down => Rect::new(bbox.x0, bbox.y0 + h * i, bbox.width(), h),
                    Direction::Up => Rect::new(bbox.x0, bbox.y1 - h * (i + 1.0), bbox.width(), h),
                };
                self.chars.push(Char { ch, rect, dir });
            }
        }
    }
}
