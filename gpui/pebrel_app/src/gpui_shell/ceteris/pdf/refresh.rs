//! Opening and live refresh of the PDF viewer: the numbered open request, the swap that
//! keeps page, spot and zoom, and the poller that watches the file (feature pdf-viewer).
//!
//! Key design: the poller stats the file every [`POLL_INTERVAL`] on the background
//! executor and feeds `RefreshWatch` (pure rule in `crate::ceteris::pdf::refresh`): a
//! reload starts after two equal stamps that differ from the shown one. A read during
//! which the file changed is abandoned; a read that does not parse keeps the old document
//! and shows "Cannot refresh" until the file changes again or the user clicks it.
//!
//! Do not: parse or render here (that is `document.rs` on the background executor).

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui::Context;

use super::document::{self, Loaded, OpenOutcome};
use super::{OPENING_NOTICE_DELAY, PdfView, PdfViewEvent, PdfViewMode};
use crate::ceteris::pdf::layout::Anchor;
use crate::ceteris::pdf::refresh::{FileStamp, RefreshStep};

/// Poll period for a local file (the Electron viewer uses the same).
pub(super) const POLL_INTERVAL: Duration = Duration::from_millis(1500);

/// Where the reader was, to put them back after a reload.
enum Position {
    Scroll { anchor: Anchor, scroll_x: f32 },
    Slide(usize),
}

impl PdfView {
    /// Starts reading the file; a newer call wins over an older one still running.
    pub(super) fn open(&mut self, cx: &mut Context<Self>) {
        self.request += 1;
        let request = self.request;
        let path = self.path.clone();
        if self.doc.is_none() {
            self.opening_since = Some(Instant::now());
        }
        let job = cx.background_executor().spawn(async move { document::open_file(&path) });
        self.open_task = Some(cx.spawn(async move |this, cx| {
            if this.read_with(cx, |view, _| view.doc.is_none()).unwrap_or(false) {
                // Repaint once the "Opening…" delay passes, in case the open is slow.
                let notice = cx.background_executor().timer(OPENING_NOTICE_DELAY);
                let outcome = futures::future::select(Box::pin(job), Box::pin(notice)).await;
                let outcome = match outcome {
                    futures::future::Either::Left((outcome, _)) => outcome,
                    futures::future::Either::Right(((), job)) => {
                        let _ = this.update(cx, |_, cx| cx.notify());
                        job.await
                    },
                };
                let _ = this.update(cx, |view, cx| view.finish_open(request, outcome, cx));
            } else {
                let outcome = job.await;
                let _ = this.update(cx, |view, cx| view.finish_open(request, outcome, cx));
            }
        }));
    }

    fn finish_open(&mut self, request: u64, outcome: OpenOutcome, cx: &mut Context<Self>) {
        if request != self.request {
            // A newer open was asked for meanwhile; its result decides.
            return;
        }
        self.open_task = None;
        let OpenOutcome { stamp, changed, result } = outcome;
        if changed && self.doc.is_some() {
            log::info!(
                "pdf view: file changed while reading, waiting path={}",
                self.path.display()
            );
            self.watch.abandoned();
            return;
        }
        match result {
            Ok(opened) => {
                log::info!(
                    "pdf view: opened pages={} bytes={} ms={:.1} path={}",
                    opened.sizes.len(),
                    opened.bytes,
                    opened.elapsed.as_secs_f64() * 1000.0,
                    self.path.display()
                );
                let position = self.position();
                self.log_timing();
                let id = self.doc.as_ref().map_or(1, |doc| doc.id + 1);
                let count = opened.sizes.len();
                self.doc = Some(Loaded {
                    id,
                    doc: Arc::new(Mutex::new(opened.doc)),
                    sizes: opened.sizes,
                    broken: opened.broken,
                });
                self.reset_pages(count);
                self.selection.clear();
                self.opening_since = None;
                self.open_error = None;
                self.refresh_error = None;
                match stamp {
                    Some(stamp) if !changed => self.watch.loaded(stamp),
                    // First open of a file still being written: show it, but let the
                    // poller read it again once it settles.
                    _ => self.watch.abandoned(),
                }
                self.restore(position, count);
                self.find.document_changed();
                self.rerun_find(cx);
            },
            Err(error) => {
                log::warn!("pdf view: open failed path={}: {error}", self.path.display());
                match stamp {
                    Some(stamp) if !changed => self.watch.failed(stamp),
                    _ => self.watch.abandoned(),
                }
                self.opening_since = None;
                if self.doc.is_some() {
                    self.refresh_error = Some(error);
                } else {
                    self.open_error = Some(error);
                }
            },
        }
        self.emit_page(cx);
        cx.notify();
    }

    fn position(&mut self) -> Option<Position> {
        self.doc.as_ref()?;
        match self.mode {
            PdfViewMode::Slides => Some(Position::Slide(self.slide)),
            PdfViewMode::Scroll => {
                let (_, height) = self.body_size();
                let layout = self.scroll_layout()?;
                (layout.page_count() > 0).then(|| Position::Scroll {
                    anchor: layout.anchor(self.scroll_y, height),
                    scroll_x: self.scroll_x,
                })
            },
        }
    }

    fn restore(&mut self, position: Option<Position>, count: usize) {
        let last = count.saturating_sub(1);
        match position {
            None => {
                self.scroll_y = 0.0;
                self.scroll_x = 0.0;
                self.slide = 0;
            },
            Some(Position::Slide(slide)) => self.slide = slide.min(last),
            Some(Position::Scroll { anchor, scroll_x }) => {
                let (_, height) = self.body_size();
                let anchor = Anchor { page: anchor.page.min(last), ..anchor };
                if let Some(layout) = self.scroll_layout() {
                    self.scroll_y = layout.scroll_for(anchor, height);
                }
                self.scroll_x = scroll_x;
                self.clamp_scroll();
            },
        }
    }

    /// Starts (or restarts) the poller; it ends when the view is dropped or hidden.
    pub(super) fn start_polling(&mut self, cx: &mut Context<Self>) {
        self.poll_task = Some(cx.spawn(async move |this, cx| {
            let mut first = true;
            loop {
                if !first {
                    cx.background_executor().timer(POLL_INTERVAL).await;
                }
                first = false;
                let Ok((path, active)) =
                    this.read_with(cx, |view, _| (view.path.clone(), view.active))
                else {
                    return;
                };
                if !active {
                    return;
                }
                let stamp =
                    cx.background_executor()
                        .spawn(async move {
                            std::fs::metadata(&path).ok().map(|meta| FileStamp::of(&meta))
                        })
                        .await;
                if this.update(cx, |view, cx| view.on_poll(stamp, cx)).is_err() {
                    return;
                }
            }
        }));
    }

    fn on_poll(&mut self, stamp: Option<FileStamp>, cx: &mut Context<Self>) {
        if self.open_task.is_some() {
            return;
        }
        if let RefreshStep::Reload(stamp) = self.watch.observe(stamp) {
            log::info!(
                "pdf view: file changed, reloading len={} path={}",
                stamp.len,
                self.path.display()
            );
            self.open(cx);
        }
    }

    /// Tells the host about a page or page count change (once per change).
    pub(super) fn emit_page(&mut self, cx: &mut Context<Self>) {
        let (page, total) = self.page();
        if self.last_page_event != Some((page, total)) {
            self.last_page_event = Some((page, total));
            cx.emit(PdfViewEvent::PageChanged { page, total });
        }
    }
}
