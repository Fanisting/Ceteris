//! The Ceteris file viewer: files open beside the terminal pane they belong
//! to, not as separate tabs (Electron `PdfOverlay`, ADR-016, ADR-017,
//! ADR-059). One viewer per terminal pane; its header lists the files opened
//! there as pills.
//!
//! Key design:
//! - Viewers live in a process global keyed by pane id. Pane ids are unique
//!   per process, so a tab dragged to another window keeps its viewer, and no
//!   field is added to `NebulaWorkspace`.
//! - The body reuses Pebrel's views: `TextFileView` (Markdown, rendered
//!   first), `CodeTabView` (text, code and data files) and `ImageTabView`.
//!   PDFs go to [`PDF_VIEW`], the MuPDF view of `gpui_shell/ceteris/pdf`.
//! - Placement (`ceteris::file_viewer::Placement`): beside a lone terminal the
//!   viewer takes the left half, until the line between them is dragged
//!   (`viewer/divider.rs`); in split panes it covers its own pane. The
//!   workspace side of that lives in `workspace/ceteris_viewer.rs`.
//! - Opening and closing slide on the Silk curve ([`Slides`]). The terminal
//!   takes its final width at once and only moves, so it resizes once.
//! - Live refresh polls size and mtime every 1.5 s and reloads after two
//!   equal stamps (`RefreshWatch`). A file with unsaved edits is never
//!   reloaded under the user.
//!
//! Do not add keyboard shortcuts here (mouse first, red line 13.2): switching
//! files, zoom and close are buttons, Ctrl+wheel only for zoom.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AnyView, App, AppContext as _, ClipboardItem, Context, Entity, Global,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Render, SharedString,
    Styled as _, Subscription, Task, Window, div, relative,
};

use crate::ceteris::file_viewer::{
    FileKind, FileList, FileStamp, Placement, RefreshWatch, Removal,
};
use crate::gpui_shell::ceteris::shape_loader::{ShapeLoader, centered_overlay};
use crate::gpui_shell::code_tab::{CodeTabView, CodeTabViewEvent};
use crate::gpui_shell::copy_feedback::CopyFeedback;
use crate::gpui_shell::doc_tabs::{DocTabView, DocTabViewEvent, ImageTabView};
use crate::gpui_shell::motion::{FOLD, Glide, next_frame, still};
use crate::gpui_shell::prelude::*;
use crate::i18n::Message;

mod divider;
mod header;
mod lint;
pub(crate) mod page;
mod pdf_mode;
mod remote;
#[cfg(debug_assertions)]
pub(crate) mod remote_dev;
mod stata;

/// Poll interval of the live refresh for local files.
const REFRESH_POLL: Duration = Duration::from_millis(1500);

/// A PDF view handed to the viewer by the PDF feature.
pub(crate) struct PdfViewHandle {
    pub view: AnyView,
    /// Reread the file after it changed on disk, keeping page and zoom.
    pub reload: Box<dyn Fn(&mut Window, &mut App)>,
}

/// Builds the PDF view for one file.
pub(crate) type PdfViewFactory = fn(PathBuf, &mut Window, &mut App) -> PdfViewHandle;

/// Slot for the PDF view (MuPDF, `ceteris::pdf`). With `None`, PDFs would open in
/// the system viewer like in Pebrel and never join the pills.
pub(crate) static PDF_VIEW: Option<PdfViewFactory> =
    Some(crate::gpui_shell::ceteris::pdf::pdf_view);

/// Whether the viewer can show `path` in the app. PDFs count only once a PDF
/// view is registered.
pub(crate) fn shows_in_app(path: &Path) -> bool {
    match crate::ceteris::file_viewer::file_kind(path) {
        Some(FileKind::Pdf) => PDF_VIEW.is_some(),
        Some(_) => true,
        None => false,
    }
}

/// All file viewers of the process, by terminal pane id.
#[derive(Default)]
struct Viewers(HashMap<u64, Entity<FileViewer>>);

impl Global for Viewers {}

/// How far each pane's viewer is open, while and after it slides. A closed
/// viewer stays here until it is out of sight; for everyone else it is gone
/// (`viewer_for` is `None`).
#[derive(Default)]
struct Slides(HashMap<u64, Slide>);

struct Slide {
    glide: Glide,
    leaving: Option<Entity<FileViewer>>,
}

impl Global for Slides {}

/// Slide the viewer of `pane_id` open, or closed when it is `leaving`. A
/// change of mind on the way turns back from where it is.
fn slide(pane_id: u64, leaving: Option<Entity<FileViewer>>, cx: &mut App) {
    if still(cx) {
        cx.default_global::<Slides>().0.remove(&pane_id);
        return;
    }
    let now = cx.background_executor().now();
    let share = if leaving.is_some() { 0.0 } else { 1.0 };
    let closing = leaving.is_some();
    let slides = &mut cx.default_global::<Slides>().0;
    let slide =
        slides.entry(pane_id).or_insert(Slide { glide: Glide::at(1.0 - share, now), leaving: None });
    slide.glide.aim(share, FOLD, now);
    slide.leaving = leaving;
    if closing {
        cx.spawn(async move |cx| {
            // A little longer, so the last frame is out of sight for sure.
            cx.background_executor().timer(FOLD + Duration::from_millis(20)).await;
            cx.update(|cx| {
                let now = cx.background_executor().now();
                let slides = &mut cx.global_mut::<Slides>().0;
                // Reopened meanwhile, or closed again: not this timer's.
                if slides.get(&pane_id).is_some_and(|x| x.leaving.is_some() && x.glide.settled(now)) {
                    slides.remove(&pane_id);
                    cx.refresh_windows();
                }
            })
        })
        .detach();
    }
}

/// The viewer of `pane_id`, if a file is open beside it.
pub(crate) fn viewer_for(pane_id: u64, cx: &App) -> Option<Entity<FileViewer>> {
    cx.try_global::<Viewers>().and_then(|viewers| viewers.0.get(&pane_id).cloned())
}

/// Show `paths[0]` beside the terminal pane `pane_id` and list the rest as
/// pills. Every path must satisfy [`shows_in_app`]; the caller routes the
/// others.
///
/// # Panics
/// When `paths` is empty: there is nothing to show.
pub(crate) fn open_beside(pane_id: u64, paths: Vec<PathBuf>, window: &mut Window, cx: &mut App) {
    assert!(!paths.is_empty(), "open_beside(pane {pane_id}) needs at least one file");
    log::info!(
        "ceteris viewer open pane_id={pane_id} path={} more={}",
        paths[0].display(),
        paths.len() - 1
    );
    if let Some(viewer) = viewer_for(pane_id, cx) {
        viewer.update(cx, |viewer, cx| viewer.open(paths, window, cx));
        return;
    }
    let viewer = cx.new(|cx| FileViewer::new(pane_id, paths, window, cx));
    cx.default_global::<Viewers>().0.insert(pane_id, viewer);
    slide(pane_id, None, cx);
}

/// Follow a rename made in the file tree in every viewer. A renamed file on
/// screen reopens under its new name, unless it has unsaved edits: then its
/// editor keeps the old path and the pill shows the new name.
pub(crate) fn follow_rename(from: &Path, to: &Path, window: &mut Window, cx: &mut App) {
    let Some(viewers) = cx.try_global::<Viewers>() else { return };
    let viewers: Vec<_> = viewers.0.values().cloned().collect();
    for viewer in viewers {
        viewer.update(cx, |viewer, cx| {
            let before = viewer.list.shown().to_path_buf();
            viewer.list.rename(from, to);
            if before != viewer.list.shown() && !viewer.body.has_unsaved_edits(cx) {
                viewer.show_current(window, cx);
            }
            cx.notify();
        });
    }
}

/// Write the unsaved edits of every viewer as drafts now (window close).
pub(crate) fn flush_drafts(cx: &mut App) {
    let Some(viewers) = cx.try_global::<Viewers>() else { return };
    let viewers: Vec<_> = viewers.0.values().cloned().collect();
    for viewer in viewers {
        let editor = viewer.read(cx).body.file_editor(cx);
        if let Some(editor) = editor {
            editor.update(cx, |editor, cx| editor.ceteris_flush_draft(cx));
        }
    }
}

pub(crate) use remote::{open_remote_beside, set_remote_state};

/// Close the viewer of `pane_id`. Drafts of unsaved edits stay with the
/// editor views' own guards; closing never asks.
pub(crate) fn close(pane_id: u64, cx: &mut App) {
    let closed =
        cx.has_global::<Viewers>().then(|| cx.global_mut::<Viewers>().0.remove(&pane_id)).flatten();
    if let Some(viewer) = closed {
        log::info!("ceteris viewer close pane_id={pane_id}");
        divider::release(pane_id, cx);
        // The view lives on until it is out of sight, so its unsaved edits are
        // kept as a draft now: the file may be opened again before that.
        // Deferred: the viewer itself calls this when its last pill goes.
        let view = viewer.clone();
        cx.defer(move |cx| {
            if let Some(editor) = view.read(cx).body.file_editor(cx) {
                editor.update(cx, |editor, cx| editor.ceteris_flush_draft(cx));
            }
        });
        slide(pane_id, Some(viewer), cx);
    }
    // Every pane close passes here, so the pane's last answer page goes too.
    crate::ceteris::last_answer::forget(&std::env::temp_dir(), pane_id);
}

/// Move the viewer of `from` to pane `to`, which has none (a file over the
/// new tab page staying on screen beside the terminal that opened there).
///
/// # Panics
/// When `from` has no viewer or `to` already has one: the caller checks both.
pub(crate) fn rekey(from: u64, to: u64, cx: &mut App) {
    let viewer = cx.global_mut::<Viewers>().0.remove(&from).unwrap_or_else(|| {
        panic!("ceteris viewer rekey: no viewer under {from}; check viewer_for first")
    });
    viewer.update(cx, |viewer, cx| {
        viewer.pane_id = to;
        cx.notify();
    });
    let replaced = cx.global_mut::<Viewers>().0.insert(to, viewer);
    let slides = &mut cx.default_global::<Slides>().0;
    if let Some(slide) = slides.remove(&from) {
        slides.insert(to, slide);
    }
    assert!(replaced.is_none(), "ceteris viewer rekey: pane {to} already had a viewer");
}

/// Lay out a pane's terminal element with its viewer, if it has one.
pub(crate) fn place(
    pane_id: u64,
    placement: Placement,
    terminal: AnyElement,
    cx: &App,
) -> AnyElement {
    let now = cx.background_executor().now();
    let slide = cx.try_global::<Slides>().and_then(|slides| slides.0.get(&pane_id));
    let open = viewer_for(pane_id, cx);
    let leaving = open.is_none();
    let moving = slide.is_some_and(|slide| !slide.glide.settled(now));
    let Some(viewer) = open
        .or_else(|| slide.filter(|_| moving).and_then(|slide| slide.leaving.clone()))
    else {
        return terminal;
    };
    let share = slide.map_or(1.0, |slide| slide.glide.value(now));
    let viewer = div()
        .size_full()
        .relative()
        .child(viewer)
        // Closed already: no clicks on the way out.
        .when(leaving, |viewer| viewer.child(div().absolute().inset_0().occlude()));
    let area = div().size_full().relative().overflow_hidden();
    let area = match placement {
        // The viewer pushes the terminal aside. Both keep their final width.
        Placement::Half => {
            let file = divider::share(pane_id, cx);
            area.child(
                div()
                    .absolute()
                    .top_0()
                    .h_full()
                    .w(relative(if leaving { 1.0 } else { 1.0 - file }))
                    .left(relative(file * share))
                    .child(terminal),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .h_full()
                    .w(relative(file))
                    .left(relative(file * (share - 1.0)))
                    .border_r_1()
                    .border_color(cx.theme().border)
                    .child(viewer),
            )
            .when(!moving && !leaving, |area| area.child(divider::render(pane_id, cx)))
        },
        Placement::Card | Placement::Full => area.child(terminal).child(
            div()
                .absolute()
                .inset_0()
                .opacity(share)
                .left(gpui::px(-10.0 * (1.0 - share)))
                .child(viewer),
        ),
    };
    area.when(moving, |area| area.child(next_frame())).into_any_element()
}

/// The view that shows the current file.
enum Body {
    Markdown {
        view: Entity<DocTabView>,
        _subscription: Subscription,
    },
    Text {
        view: Entity<CodeTabView>,
        _subscription: Subscription,
    },
    Image {
        view: Entity<ImageTabView>,
    },
    /// Text over `LARGE_TEXT_BYTES`: read only pages.
    LargeText {
        view: Entity<super::large_text::LargeTextView>,
    },
    Pdf {
        handle: PdfViewHandle,
    },
}

impl Body {
    fn new(path: &Path, window: &mut Window, cx: &mut Context<FileViewer>) -> Self {
        let kind = crate::ceteris::file_viewer::file_kind(path);
        if matches!(kind, Some(FileKind::Markdown | FileKind::Text))
            && let Some(len) = std::fs::metadata(path)
                .ok()
                .map(|metadata| metadata.len())
                .filter(|len| *len > crate::ceteris::file_viewer::LARGE_TEXT_BYTES)
        {
            let view = cx.new(|cx| {
                super::large_text::LargeTextView::new(path.to_path_buf(), len, window, cx)
            });
            return Self::LargeText { view };
        }
        match kind {
            Some(FileKind::Markdown) => {
                let view =
                    cx.new(|cx| DocTabView::new(path.to_path_buf(), window, cx).without_outline());
                let subscription = cx.subscribe(&view, |_, _, event: &DocTabViewEvent, cx| {
                    if matches!(event, DocTabViewEvent::Changed) {
                        cx.notify();
                    }
                });
                Self::Markdown { view, _subscription: subscription }
            },
            Some(FileKind::Image) => {
                Self::Image { view: cx.new(|cx| ImageTabView::new(path.to_path_buf(), cx)) }
            },
            Some(FileKind::Pdf) => {
                let factory = PDF_VIEW.unwrap_or_else(|| {
                    panic!(
                        "ceteris viewer: {} routed to the viewer without a PDF view; \
                         check shows_in_app before open_beside",
                        path.display()
                    )
                });
                Self::Pdf { handle: factory(path.to_path_buf(), window, cx) }
            },
            Some(FileKind::Text) => {
                let view = cx.new(|cx| CodeTabView::new(path.to_path_buf(), window, cx));
                let subscription = cx.subscribe(&view, |_, _, event: &CodeTabViewEvent, cx| {
                    if matches!(event, CodeTabViewEvent::Changed) {
                        cx.notify();
                    }
                });
                Self::Text { view, _subscription: subscription }
            },
            None => panic!(
                "ceteris viewer: {} is not a viewable file; check shows_in_app before open_beside",
                path.display()
            ),
        }
    }

    fn element(&self) -> AnyElement {
        match self {
            Self::Markdown { view, .. } => view.clone().into_any_element(),
            Self::Text { view, .. } => view.clone().into_any_element(),
            Self::Image { view } => view.clone().into_any_element(),
            Self::LargeText { view } => view.clone().into_any_element(),
            Self::Pdf { handle } => handle.view.clone().into_any_element(),
        }
    }

    /// The editor behind a Markdown or text body.
    fn file_editor(
        &self,
        cx: &App,
    ) -> Option<Entity<crate::gpui_shell::file_editor::TextFileView>> {
        match self {
            Self::Markdown { view, .. } => Some(view.clone()),
            Self::Text { view, .. } => view.read(cx).file_editor(),
            Self::Image { .. } | Self::LargeText { .. } | Self::Pdf { .. } => None,
        }
    }

    fn has_unsaved_edits(&self, cx: &App) -> bool {
        self.file_editor(cx).is_some_and(|editor| {
            let editor = editor.read(cx);
            editor.is_dirty() || editor.is_saving()
        })
    }

    fn reload(&self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Markdown { view, .. } => view.update(cx, |view, cx| view.reload(window, cx)),
            Self::Text { view, .. } => view.update(cx, |view, cx| view.reload(window, cx)),
            Self::Image { view } => view.update(cx, |view, cx| view.reload(cx)),
            Self::LargeText { view } => view.update(cx, |view, cx| view.reload(window, cx)),
            Self::Pdf { handle } => (handle.reload)(window, cx),
        }
    }
}

/// What the copy contents button can copy right now.
pub(super) enum CopyContents {
    /// The editor text, unsaved edits included.
    Text(SharedString),
    /// The file is shown read only in pages; it is not copied.
    TooLarge,
    /// Images and PDFs have no copy contents button; text still loading has
    /// nothing to copy yet.
    None,
}

pub(crate) struct FileViewer {
    pane_id: u64,
    list: FileList,
    body: Body,
    watch: RefreshWatch,
    /// Header width of the last frame, for fitting the pills.
    header_width: std::rc::Rc<std::cell::Cell<f32>>,
    name_copied: Entity<CopyFeedback>,
    contents_copied: Entity<CopyFeedback>,
    lint: lint::LintState,
    stata: stata::StataColours,
    pdf_modes: pdf_mode::PdfModes,
    /// Local copies of remote files, by copy path (read only, see `remote.rs`).
    remote: HashMap<PathBuf, crate::ceteris::remote_entry::RemoteEntry>,
    /// A server file is being saved to this computer.
    downloading: bool,
    /// The shown file changed on disk while it has unsaved edits.
    changed_on_disk: bool,
    /// When the shown file was opened; the loader shows after 300 ms.
    opened_at: std::time::Instant,
    _loader: Task<()>,
    /// Watches the editor of the shown file (drafts, finished saves, lint).
    _editor: Option<Subscription>,
    _poll: Task<()>,
}

/// The "Opening" loader waits this long, so quick opens never flash it.
const LOADER_DELAY: Duration = Duration::from_millis(300);

impl FileViewer {
    fn new(pane_id: u64, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let list = FileList::new(paths).expect("open_beside checked that paths is not empty");
        let body = Body::new(list.shown(), window, cx);
        let editor = Self::observe_editor(&body, window, cx);
        let mut watch = RefreshWatch::default();
        watch.loaded(stamp(list.shown()));
        let mut viewer = Self {
            pane_id,
            list,
            body,
            watch,
            header_width: Default::default(),
            name_copied: cx.new(|_| CopyFeedback::new()),
            contents_copied: cx.new(|_| CopyFeedback::new()),
            lint: Default::default(),
            stata: Default::default(),
            pdf_modes: Default::default(),
            remote: HashMap::new(),
            downloading: false,
            changed_on_disk: false,
            opened_at: std::time::Instant::now(),
            _loader: Self::spawn_loader(cx),
            _editor: editor,
            _poll: Self::spawn_poll(window, cx),
        };
        viewer.attach_pdf_mode(cx);
        viewer
    }

    pub(crate) fn files(&self) -> &[PathBuf] {
        self.list.files()
    }

    pub(crate) fn shown(&self) -> &Path {
        self.list.shown()
    }

    fn open(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if self.list.open(paths) {
            self.show_current(window, cx);
        } else {
            // Opening the shown file again rereads it, like a file tree click.
            if !self.body.has_unsaved_edits(cx) {
                self.body.reload(window, cx);
                self.watch.loaded(stamp(self.list.shown()));
            }
            cx.notify();
        }
    }

    pub(super) fn select(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.list.select(index) {
            self.show_current(window, cx);
        }
    }

    /// Take a file off the pills. The last one closes the viewer.
    pub(super) fn remove(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.remote.remove(path);
        match self.list.remove(path) {
            Removal::Empty => self.close(window, cx),
            Removal::ShowNeighbour(_) => self.show_current(window, cx),
            Removal::Kept => cx.notify(),
            Removal::NotListed => {},
        }
    }

    pub(super) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pane_id = self.pane_id;
        self.flush_draft(cx);
        // The global owns this entity; removing it inside our own update is
        // fine because the entity outlives the borrow until the update ends.
        close(pane_id, cx);
        window.refresh();
    }

    fn observe_editor(
        body: &Body,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Subscription> {
        let editor = body.file_editor(cx)?;
        Some(cx.observe_in(&editor, window, |this, _, window, cx| this.editor_changed(window, cx)))
    }

    fn flush_draft(&self, cx: &mut App) {
        if let Some(editor) = self.body.file_editor(cx) {
            editor.update(cx, |editor, cx| editor.ceteris_flush_draft(cx));
        }
    }

    /// Re-render once the loader delay has passed, so a slow open shows it.
    fn spawn_loader(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LOADER_DELAY).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
    }

    fn loading(&self, cx: &App) -> bool {
        self.body.file_editor(cx).is_some_and(|editor| editor.read(cx).is_loading())
    }

    /// After the editor finished a save: the file on disk is ours again.
    pub(super) fn saved(&mut self) {
        self.watch.loaded(stamp(self.list.shown()));
        self.changed_on_disk = false;
    }

    fn show_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.flush_draft(cx);
        self.body = Body::new(self.list.shown(), window, cx);
        self.changed_on_disk = false;
        self.opened_at = std::time::Instant::now();
        self._loader = Self::spawn_loader(cx);
        self._editor = Self::observe_editor(&self.body, window, cx);
        self.lint.clear();
        self.clear_stata();
        self.attach_pdf_mode(cx);
        self.apply_remote_read_only(cx);
        self.watch.loaded(stamp(self.list.shown()));
        self.contents_copied.update(cx, |feedback, cx| feedback.clear(cx));
        cx.notify();
    }

    pub(super) fn copy_name(&mut self, cx: &mut Context<Self>) {
        let name = file_name(self.list.shown());
        cx.write_to_clipboard(ClipboardItem::new_string(name));
        self.name_copied.update(cx, |feedback, cx| feedback.mark_copied(cx));
    }

    pub(super) fn copy_contents_state(&self, cx: &App) -> CopyContents {
        if matches!(self.body, Body::LargeText { .. }) {
            return CopyContents::TooLarge;
        }
        let Some(editor) = self.body.file_editor(cx) else { return CopyContents::None };
        let editor = editor.read(cx);
        if editor.is_truncated() {
            return CopyContents::TooLarge;
        }
        if editor.is_loading() {
            return CopyContents::None;
        }
        CopyContents::Text(editor.draft(cx))
    }

    pub(super) fn copy_contents(&mut self, cx: &mut Context<Self>) {
        if let CopyContents::Text(text) = self.copy_contents_state(cx) {
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
            self.contents_copied.update(cx, |feedback, cx| feedback.mark_copied(cx));
        }
    }

    pub(super) fn image(&self) -> Option<&Entity<ImageTabView>> {
        match &self.body {
            Body::Image { view } => Some(view),
            _ => None,
        }
    }

    fn spawn_poll(window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(REFRESH_POLL).await;
                let Ok(path) = this.update(cx, |this, _| this.list.shown().to_path_buf()) else {
                    return;
                };
                let fresh = cx.background_executor().spawn(async move { stamp(&path) }).await;
                let updated = this.update_in(cx, |this, window, cx| {
                    if this.body.has_unsaved_edits(cx) {
                        // Never reload under unsaved edits; say the file changed.
                        if !this.changed_on_disk && this.watch.changed_since_load(fresh) {
                            this.changed_on_disk = true;
                            cx.notify();
                        }
                        return;
                    }
                    if !this.watch.poll(fresh) {
                        return;
                    }
                    log::debug!(
                        "ceteris viewer refresh pane_id={} path={}",
                        this.pane_id,
                        this.list.shown().display()
                    );
                    this.body.reload(window, cx);
                    cx.notify();
                });
                if updated.is_err() {
                    return;
                }
            }
        })
    }
}

impl Render for FileViewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = self.render_header(window, cx);
        v_flex()
            .id(SharedString::from(format!("ceteris-viewer-{}", self.pane_id)))
            .debug_selector(|| "ceteris-viewer".to_owned())
            .size_full()
            .min_w_0()
            .bg(crate::gpui_shell::theme::card_content_bg(cx))
            // A click inside the viewer must not reach the terminal under a
            // covering card.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .children(self.render_remote_state(cx))
            .when(self.changed_on_disk, |viewer| {
                viewer.child(
                    div()
                        .px_3()
                        .py_1()
                        .flex_shrink_0()
                        .text_size(gpui::px(12.0))
                        .text_color(cx.theme().warning)
                        .child(message(Message::CeterisFilesChangedOnDisk, cx)),
                )
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .child(self.body.element())
                    .when(self.loading(cx) && self.opened_at.elapsed() >= LOADER_DELAY, |body| {
                        // The viewer keeps its own delay (LOADER_DELAY), so the loader shows at once.
                        body.child(
                            div()
                                .absolute()
                                .inset_0()
                                .bg(crate::gpui_shell::theme::card_content_bg(cx))
                                .child(centered_overlay(
                                    ShapeLoader::new(("ceteris-viewer-opening", self.pane_id), 48.0)
                                        .contained()
                                        .label(message(Message::CeterisFilesOpening, cx))
                                        .delay(std::time::Duration::ZERO),
                                )),
                        )
                    }),
            )
            .children(self.render_lint(cx))
    }
}

/// Size and mtime of `path`, `None` while it does not exist.
fn stamp(path: &Path) -> Option<FileStamp> {
    std::fs::metadata(path).ok().map(|metadata| FileStamp::of(&metadata))
}

pub(super) fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

pub(super) fn message(message: Message, cx: &App) -> &'static str {
    crate::gpui_shell::config::ui_language(cx).text(message)
}

#[cfg(all(test, feature = "gpui-test-support"))]
#[path = "viewer_tests.rs"]
mod tests;
