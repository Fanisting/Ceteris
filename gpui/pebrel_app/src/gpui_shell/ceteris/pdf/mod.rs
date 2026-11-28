//! The PDF viewer of the Ceteris GPUI build (features pdf-viewer and pdf-slides): pages drawn
//! by MuPDF (`ceteris_mupdf`), text selection (drag, double click a word, triple click a
//! line), copy and select all, find with highlights, zoom, a Scroll | Slides switch with a
//! thumbnail strip in Slides, and live refresh when the file changes on disk.
//!
//! Entry point: `cx.new(|cx| PdfView::new(path, window, cx))`. The view is self contained:
//! it reads and watches the file itself, draws its own toolbar, and only needs a box to
//! live in. Hosts (doc tabs today, the viewer shell beside the terminal) may call
//! [`PdfView::set_active`] while hidden and [`PdfView::set_mode`] to restore a window's
//! Scroll | Slides choice; [`PdfViewEvent`] reports mode and page changes.
//!
//! Key design:
//! * One `PdfDoc` per open file behind a `Mutex` (it is `Send`, not `Sync`). Opening,
//!   rendering, text extraction and search run on GPUI's background executor; the UI
//!   thread never waits on the engine. Page text is copied to the UI side once loaded, so
//!   hit testing while dragging does not take the lock.
//! * Pages render lazily: only those on screen and one either side, at screen pixels
//!   capped by `layout::MAX_RENDER_PIXELS` (scaled up past the cap). Every layout change
//!   bumps a generation; a queued render of an older generation returns before touching
//!   the engine. Bitmaps two pages away are dropped from the GPU atlas.
//! * A document swap (live refresh) keeps the page, the spot inside it and the zoom.
//!   Each open is numbered; a result older than the newest request is thrown away.
//! * Math (layout, selection, wheel gate, refresh rule) is pure and tested in
//!   `crate::ceteris::pdf`.
//!
//! Do not: edit or annotate PDFs (product rule 13.2); add page turning shortcuts (mouse
//! first, see features/pdf-slides-view.md); read the file anywhere but `document.rs`.

#[cfg(debug_assertions)]
mod dev;
mod document;
mod find;
mod input;
mod pages;
mod paint;
mod refresh;
mod view;

use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext as _, Bounds, Context, EventEmitter, FocusHandle, Focusable, KeyBinding, Pixels, RenderImage,
    Task, Window, actions,
};

use crate::ceteris::pdf::layout::ScrollLayout;
use crate::ceteris::pdf::refresh::RefreshWatch;
use crate::ceteris::pdf::selection::Selection;
use crate::ceteris::pdf::slides::WheelPager;

use document::Loaded;
use find::FindState;
use pages::{PageSlot, TextSlot};

/// Key context of the viewer; its bindings win over the workspace's (ctrl-0 and friends).
pub(crate) const KEY_CONTEXT: &str = "CeterisPdf";

actions!(
    ceteris_pdf,
    [CopySelection, SelectAllText, OpenFind, CloseFind, ZoomIn, ZoomOut, ZoomReset]
);

/// Registers the viewer's key bindings. Called once from `gpui_shell::init`.
pub(crate) fn init(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("ctrl-c", CopySelection, context),
        KeyBinding::new("ctrl-insert", CopySelection, context),
        KeyBinding::new("ctrl-a", SelectAllText, context),
        KeyBinding::new("ctrl-f", OpenFind, context),
        KeyBinding::new("escape", CloseFind, context),
        KeyBinding::new("ctrl-=", ZoomIn, context),
        KeyBinding::new("ctrl-+", ZoomIn, context),
        KeyBinding::new("ctrl-shift-=", ZoomIn, context),
        KeyBinding::new("ctrl--", ZoomOut, context),
        KeyBinding::new("ctrl-0", ZoomReset, context),
    ]);
}

/// The viewer shell's factory (`viewer::PDF_VIEW`). The view watches its file itself,
/// so the shell's reload is a no-op.
pub(crate) fn pdf_view(
    path: PathBuf,
    window: &mut Window,
    cx: &mut App,
) -> super::viewer::PdfViewHandle {
    let view = cx.new(|cx| PdfView::new(path, window, cx));
    super::viewer::PdfViewHandle { view: view.into(), reload: Box::new(|_, _| {}) }
}

/// True for files this viewer opens (by extension; the bytes are checked at open).
pub fn viewable_file(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
}

/// Scroll shows the pages one under another; Slides one page fitted to the pane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PdfViewMode {
    #[default]
    Scroll,
    Slides,
}

/// What a host may want to follow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PdfViewEvent {
    /// The user switched Scroll | Slides (hosts keep it per window).
    ModeChanged(PdfViewMode),
    /// The current page (0 based) or the page count changed.
    PageChanged { page: usize, total: usize },
}

/// How long the open waits before showing "Opening…" (fast opens show nothing).
const OPENING_NOTICE_DELAY: Duration = Duration::from_millis(300);

/// Where a press started a drag.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    /// Selecting text. In Slides a plain click (`turn`, single click) that never `moved`
    /// turns the page on release.
    Select { moved: bool, turn: bool },
    /// Dragging the vertical scroll bar; `grab` is the pointer offset inside the thumb.
    ScrollbarY { grab: f32 },
    /// Dragging the horizontal scroll bar.
    ScrollbarX { grab: f32 },
}

/// Render time of the current document, reported in the log when it is replaced.
#[derive(Clone, Copy, Debug, Default)]
struct RenderTiming {
    count: u32,
    total: Duration,
}

/// The viewer; see the module header.
pub struct PdfView {
    path: PathBuf,
    focus: FocusHandle,
    mode: PdfViewMode,
    /// Scroll mode zoom (1 = fit width).
    zoom: f32,
    scroll_x: f32,
    scroll_y: f32,
    /// Current page of Slides mode.
    slide: usize,
    /// Bumped on every slide change to restart the page fade.
    slide_epoch: u64,
    /// The shown document; `None` before the first successful open.
    doc: Option<Loaded>,
    /// Open requests issued; results of older ones are dropped.
    request: u64,
    open_task: Option<Task<()>>,
    opening_since: Option<Instant>,
    /// Why the first open failed (nothing to show).
    open_error: Option<String>,
    /// Why the latest refresh failed while an older version stays on screen.
    refresh_error: Option<String>,
    watch: RefreshWatch,
    poll_task: Option<Task<()>>,
    /// False while the host hides the view; polling pauses.
    active: bool,
    /// Layout generation shared with queued renders (see module header).
    generation: Arc<AtomicU64>,
    layout: Option<(LayoutKey, Rc<ScrollLayout>)>,
    pages: Vec<PageSlot>,
    thumbs: Vec<PageSlot>,
    texts: HashMap<usize, TextSlot>,
    selection: Selection,
    drag: Option<Drag>,
    wheel: WheelPager,
    /// Bounds of the page area in window coordinates, written at prepaint.
    body: Rc<Cell<Bounds<Pixels>>>,
    /// Bounds of the thumbnail strip in window coordinates.
    strip: Rc<Cell<Bounds<Pixels>>>,
    strip_scroll: f32,
    device_scale: f32,
    find: FindState,
    /// Bitmaps to remove from the GPU atlas at the next render (needs the window).
    to_drop: Vec<Arc<RenderImage>>,
    timing: RenderTiming,
    last_page_event: Option<(usize, usize)>,
    /// Debug builds: acceptance steps from `CETERIS_DEV_PDF`, applied once.
    #[cfg(debug_assertions)]
    dev_steps: Option<String>,
}

/// What the cached Scroll layout was computed for.
#[derive(Clone, Copy, Debug, PartialEq)]
struct LayoutKey {
    doc: u64,
    width: f32,
    zoom: f32,
}

impl EventEmitter<PdfViewEvent> for PdfView {}

impl Focusable for PdfView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl PdfView {
    /// Opens `path` (read on the background executor) and starts watching it.
    pub fn new(path: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let find = FindState::new(window, cx);
        let mut this = Self {
            path,
            focus: cx.focus_handle(),
            mode: PdfViewMode::Scroll,
            zoom: 1.0,
            scroll_x: 0.0,
            scroll_y: 0.0,
            slide: 0,
            slide_epoch: 0,
            doc: None,
            request: 0,
            open_task: None,
            opening_since: None,
            open_error: None,
            refresh_error: None,
            watch: RefreshWatch::default(),
            poll_task: None,
            active: true,
            generation: Arc::new(AtomicU64::new(0)),
            layout: None,
            pages: Vec::new(),
            thumbs: Vec::new(),
            texts: HashMap::new(),
            selection: Selection::default(),
            drag: None,
            wheel: WheelPager::default(),
            body: Rc::new(Cell::new(Bounds::default())),
            strip: Rc::new(Cell::new(Bounds::default())),
            strip_scroll: 0.0,
            device_scale: window.scale_factor(),
            find,
            to_drop: Vec::new(),
            timing: RenderTiming::default(),
            last_page_event: None,
            #[cfg(debug_assertions)]
            dev_steps: dev::steps(),
        };
        this.open(cx);
        this.start_polling(cx);
        cx.on_release(|this: &mut Self, cx| {
            this.log_timing();
            let images: Vec<_> = this
                .pages
                .drain(..)
                .chain(this.thumbs.drain(..))
                .filter_map(|slot| slot.image)
                .chain(this.to_drop.drain(..))
                .collect();
            for image in images {
                cx.drop_image(image, None);
            }
        })
        .detach();
        this
    }

    /// The file this view shows.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// True when the view shows this local file.
    pub fn is_local_path(&self, path: &Path) -> bool {
        self.path == path
    }

    /// The file name, for tab titles.
    pub fn title(&self) -> String {
        self.path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.display().to_string())
    }

    pub fn mode(&self) -> PdfViewMode {
        self.mode
    }

    /// Current page (0 based) and page count; `(0, 0)` before the document opens.
    pub fn page(&self) -> (usize, usize) {
        let total = self.doc.as_ref().map_or(0, |doc| doc.sizes.len());
        (self.current_page().min(total.saturating_sub(1)), total)
    }

    /// Switches Scroll | Slides, keeping the current page.
    pub fn set_mode(&mut self, mode: PdfViewMode, cx: &mut Context<Self>) {
        self.switch_mode(mode, cx);
    }

    /// Hosts call this with `false` while the view is hidden: polling for changes pauses
    /// and resumes (with an immediate check) when shown again.
    pub fn set_active(&mut self, active: bool, cx: &mut Context<Self>) {
        if self.active != active {
            self.active = active;
            if active {
                self.start_polling(cx);
            }
        }
    }

    /// Reads the file again now (also what "Cannot refresh" does).
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.watch.forced();
        self.open(cx);
    }
}
