//! Page and thumbnail bitmaps of the PDF viewer: the cached Scroll layout, which pages to
//! render at what size, the background jobs and what to drop from the GPU atlas.
//!
//! Key design: a slot remembers the size it asked for (`requested`). A page is asked again
//! only when the wanted size changes (zoom, resize, mode); a result whose size no longer
//! matches is thrown away. The old bitmap stays on screen, stretched, until the new one
//! lands, so zooming never flashes blank pages. Replacing a slot's task drops the old one,
//! which cancels it if it has not started.
//!
//! Do not: block on the engine here; every engine call goes through `document.rs` on the
//! background executor.

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use ceteris_mupdf::PageText;
use gpui::{Context, RenderImage, Task, Window};

use super::document::{self, RenderOutcome};
use super::{LayoutKey, PdfView, PdfViewMode};
use crate::ceteris::pdf::layout::{self, Area, ScrollLayout};
use crate::ceteris::pdf::slides::{THUMB_HEIGHT, ThumbStrip};

/// Space around the page in Slides mode.
pub(super) const SLIDE_PAD: f32 = 16.0;

/// One page's bitmap (or thumbnail) and the job producing it.
#[derive(Default)]
pub(super) struct PageSlot {
    pub image: Option<Arc<RenderImage>>,
    /// Device pixel size shown or in flight.
    pub requested: Option<(u32, u32)>,
    pub task: Option<Task<()>>,
    pub error: Option<String>,
}

/// A page's text on the UI side, for hit testing and highlights without the lock.
pub(super) enum TextSlot {
    /// Loading, by a render job (no task here) or a text job.
    Loading(Option<Task<()>>),
    Ready(Arc<PageText>),
    Failed(String),
}

impl PdfView {
    /// Page area size in logical pixels (zero before the first paint).
    pub(super) fn body_size(&self) -> (f32, f32) {
        let bounds = self.body.get();
        (f32::from(bounds.size.width), f32::from(bounds.size.height))
    }

    pub(super) fn bump_generation(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
    }

    /// The Scroll layout for the current document, width and zoom, cached. A new scale
    /// bumps the render generation. `None` without a document or before the first paint.
    pub(super) fn scroll_layout(&mut self) -> Option<Rc<ScrollLayout>> {
        let doc = self.doc.as_ref()?;
        let (width, _) = self.body_size();
        if width <= 0.0 {
            return None;
        }
        let key = LayoutKey { doc: doc.id, width, zoom: self.zoom };
        if let Some((cached, layout)) = &self.layout
            && *cached == key
        {
            return Some(layout.clone());
        }
        let layout = Rc::new(ScrollLayout::new(&doc.sizes, width, self.zoom));
        let rescaled = self.layout.as_ref().is_none_or(|(_, old)| old.scale != layout.scale);
        if rescaled {
            self.bump_generation();
        }
        self.layout = Some((key, layout.clone()));
        Some(layout)
    }

    /// The page area and scale of `page` fitted into the Slides stage.
    pub(super) fn slide_fit(&self, page: usize) -> Option<(Area, f32)> {
        let doc = self.doc.as_ref()?;
        let (width, height) = self.body_size();
        let size = *doc.sizes.get(page)?;
        (width > 0.0 && height > 0.0).then(|| layout::fit_page(size, width, height, SLIDE_PAD))
    }

    /// The page in the middle of the view (Scroll) or the shown slide.
    pub(super) fn current_page(&self) -> usize {
        match self.mode {
            PdfViewMode::Slides => self.slide,
            PdfViewMode::Scroll => {
                let (_, height) = self.body_size();
                self.layout
                    .as_ref()
                    .map_or(0, |(_, layout)| layout.current_page(self.scroll_y, height))
            },
        }
    }

    /// Keeps the scroll offsets inside the content.
    pub(super) fn clamp_scroll(&mut self) {
        let (width, height) = self.body_size();
        if let Some(layout) = self.scroll_layout() {
            self.scroll_y = self.scroll_y.clamp(0.0, layout.max_scroll_y(height));
            self.scroll_x = self.scroll_x.clamp(0.0, layout.max_scroll_x(width));
        }
    }

    /// Empties every slot (a new document) and queues their bitmaps for removal.
    pub(super) fn reset_pages(&mut self, page_count: usize) {
        for slot in self.pages.drain(..).chain(self.thumbs.drain(..)) {
            self.to_drop.extend(slot.image);
        }
        self.pages.resize_with(page_count, PageSlot::default);
        self.thumbs.resize_with(page_count, PageSlot::default);
        self.texts.clear();
        self.layout = None;
        self.bump_generation();
    }

    /// Removes queued bitmaps from the atlas; called from render, which has the window.
    pub(super) fn flush_drops(&mut self, window: &mut Window) {
        for image in self.to_drop.drain(..) {
            if let Err(error) = window.drop_image(image) {
                log::warn!("pdf view: dropping a page bitmap from the atlas failed: {error}");
            }
        }
    }

    /// Asks for the bitmaps the current view needs and drops those far away.
    pub(super) fn request_pages(&mut self, cx: &mut Context<Self>) {
        let Some(count) = self.doc.as_ref().map(|doc| doc.sizes.len()) else { return };
        if count == 0 {
            return;
        }
        let (near, keep) = match self.mode {
            PdfViewMode::Scroll => {
                let Some(layout) = self.scroll_layout() else { return };
                let (_, height) = self.body_size();
                let visible = layout.visible(self.scroll_y, height);
                let near = visible.start.saturating_sub(1)..(visible.end + 1).min(count);
                let keep = visible.start.saturating_sub(2)..(visible.end + 2).min(count);
                for page in near.clone() {
                    let area = layout.page_area(page);
                    self.want_page(page, area.width, area.height, cx);
                }
                (near, keep)
            },
            PdfViewMode::Slides => {
                let slide = self.slide.min(count - 1);
                let near = slide.saturating_sub(1)..(slide + 2).min(count);
                // The shown slide first, so it wins the lock over its neighbours.
                for page in std::iter::once(slide).chain(near.clone().filter(|p| *p != slide)) {
                    if let Some((area, _)) = self.slide_fit(page) {
                        self.want_page(page, area.width, area.height, cx);
                    }
                }
                let keep = slide.saturating_sub(2)..(slide + 3).min(count);
                (near, keep)
            },
        };
        debug_assert!(near.start >= keep.start && near.end <= keep.end);
        self.drop_pages_outside(keep);
    }

    fn want_page(&mut self, page: usize, width: f32, height: f32, cx: &mut Context<Self>) {
        let size = layout::raster_size(width, height, self.device_scale);
        let slot = &self.pages[page];
        if slot.requested == Some(size) {
            return;
        }
        if self.doc.as_ref().is_some_and(|doc| doc.broken[page].is_some()) {
            return;
        }
        self.spawn_page_render(page, size, cx);
    }

    fn drop_pages_outside(&mut self, keep: Range<usize>) {
        for (page, slot) in self.pages.iter_mut().enumerate() {
            if keep.contains(&page) {
                continue;
            }
            slot.task = None;
            slot.requested = None;
            slot.error = None;
            self.to_drop.extend(slot.image.take());
        }
    }

    fn spawn_page_render(&mut self, page: usize, size: (u32, u32), cx: &mut Context<Self>) {
        let Some(doc) = self.doc.as_ref() else { return };
        let (shared, id) = (doc.doc.clone(), doc.id);
        let generation = self.generation.clone();
        let wanted = generation.load(Ordering::Acquire);
        let want_text = !self.texts.contains_key(&page);
        if want_text {
            self.texts.insert(page, TextSlot::Loading(None));
        }
        let job = cx.background_executor().spawn(async move {
            document::render_page(
                &shared,
                Some((&*generation, wanted)),
                page,
                size.0,
                size.1,
                want_text,
            )
        });
        let slot = &mut self.pages[page];
        slot.requested = Some(size);
        slot.task = Some(cx.spawn(async move |this, cx| {
            let outcome = job.await;
            // Err: the view was closed meanwhile; nothing to deliver.
            let _ = this.update(cx, |view, cx| {
                view.finish_page_render(id, page, size, want_text, outcome, cx)
            });
        }));
    }

    fn finish_page_render(
        &mut self,
        id: u64,
        page: usize,
        size: (u32, u32),
        want_text: bool,
        outcome: RenderOutcome,
        cx: &mut Context<Self>,
    ) {
        if self.doc.as_ref().is_none_or(|doc| doc.id != id) {
            return;
        }
        let current = self.pages[page].requested == Some(size);
        match outcome {
            RenderOutcome::Stale => {
                if want_text && matches!(self.texts.get(&page), Some(TextSlot::Loading(None))) {
                    self.texts.remove(&page);
                }
                if current {
                    self.pages[page].requested = None;
                    self.pages[page].task = None;
                }
            },
            RenderOutcome::Done { image, elapsed, text } => {
                if let Some(text) = text {
                    self.store_text(page, text);
                }
                if current {
                    let slot = &mut self.pages[page];
                    slot.task = None;
                    match image {
                        Ok(image) => {
                            self.timing.count += 1;
                            self.timing.total += elapsed;
                            slot.error = None;
                            self.to_drop.extend(slot.image.replace(image));
                        },
                        Err(error) => {
                            log::warn!(
                                "pdf view: render failed page={page} size={}x{}: {error}",
                                size.0,
                                size.1
                            );
                            slot.error = Some(error);
                        },
                    }
                }
            },
        }
        cx.notify();
    }

    fn store_text(&mut self, page: usize, text: Result<Arc<PageText>, String>) {
        let slot = match text {
            Ok(text) => TextSlot::Ready(text),
            Err(error) => {
                log::warn!("pdf view: page text failed page={page}: {error}");
                TextSlot::Failed(error)
            },
        };
        self.texts.insert(page, slot);
    }

    /// The page's text when it is loaded.
    pub(super) fn page_text(&self, page: usize) -> Option<&Arc<PageText>> {
        match self.texts.get(&page) {
            Some(TextSlot::Ready(text)) => Some(text),
            _ => None,
        }
    }

    /// Starts loading a page's text unless it is loaded or loading.
    pub(super) fn ensure_text(&mut self, page: usize, cx: &mut Context<Self>) {
        if self.texts.contains_key(&page) {
            return;
        }
        let Some(doc) = self.doc.as_ref() else { return };
        let (shared, id) = (doc.doc.clone(), doc.id);
        let job = cx.background_executor().spawn(async move { document::load_text(&shared, page) });
        let task = cx.spawn(async move |this, cx| {
            let text = job.await;
            let _ = this.update(cx, |view, cx| {
                if view.doc.as_ref().is_some_and(|doc| doc.id == id) {
                    view.store_text(page, text);
                    cx.notify();
                }
            });
        });
        self.texts.insert(page, TextSlot::Loading(Some(task)));
    }

    /// The thumbnail strip geometry of the current document.
    pub(super) fn thumb_strip(&self) -> Option<ThumbStrip> {
        let doc = self.doc.as_ref()?;
        let pages: Vec<(f32, f32)> =
            doc.sizes.iter().map(|size| (size.width, size.height)).collect();
        Some(ThumbStrip::new(&pages))
    }

    /// Strip width in logical pixels (zero before the first paint).
    pub(super) fn strip_width(&self) -> f32 {
        f32::from(self.strip.get().size.width)
    }

    /// Asks for the thumbnails near the strip's view (Slides mode only).
    pub(super) fn request_thumbs(&mut self, cx: &mut Context<Self>) {
        if self.mode != PdfViewMode::Slides {
            return;
        }
        let Some(strip) = self.thumb_strip() else { return };
        let width = self.strip_width();
        if width <= 0.0 {
            return;
        }
        for page in strip.wanted(self.strip_scroll, width) {
            let slot = &self.thumbs[page];
            if slot.requested.is_some() || slot.error.is_some() {
                continue;
            }
            if self.doc.as_ref().is_some_and(|doc| doc.broken[page].is_some()) {
                continue;
            }
            let (_, thumb_width) = strip.thumb(page);
            let size = layout::raster_size(thumb_width, THUMB_HEIGHT, self.device_scale);
            self.spawn_thumb_render(page, size, cx);
        }
    }

    fn spawn_thumb_render(&mut self, page: usize, size: (u32, u32), cx: &mut Context<Self>) {
        let Some(doc) = self.doc.as_ref() else { return };
        let (shared, id) = (doc.doc.clone(), doc.id);
        let job = cx.background_executor().spawn(async move {
            document::render_page(&shared, None, page, size.0, size.1, false)
        });
        let slot = &mut self.thumbs[page];
        slot.requested = Some(size);
        slot.task = Some(cx.spawn(async move |this, cx| {
            let outcome = job.await;
            let _ = this.update(cx, |view, cx| {
                if view.doc.as_ref().is_none_or(|doc| doc.id != id) {
                    return;
                }
                let slot = &mut view.thumbs[page];
                slot.task = None;
                match outcome {
                    RenderOutcome::Done { image: Ok(image), .. } => {
                        view.to_drop.extend(slot.image.replace(image));
                    },
                    RenderOutcome::Done { image: Err(error), .. } => {
                        log::warn!("pdf view: thumbnail failed page={page}: {error}");
                        slot.error = Some(error);
                    },
                    RenderOutcome::Stale => slot.requested = None,
                }
                cx.notify();
            });
        }));
    }

    /// Logs the average page render time of the document being replaced or closed.
    pub(super) fn log_timing(&mut self) {
        let timing = std::mem::take(&mut self.timing);
        if timing.count > 0 {
            log::info!(
                "pdf view: renders={} avg_ms={:.1} path={}",
                timing.count,
                timing.total.as_secs_f64() * 1000.0 / f64::from(timing.count),
                self.path.display()
            );
        }
    }
}
