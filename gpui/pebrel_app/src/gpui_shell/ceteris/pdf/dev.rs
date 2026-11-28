//! Debug builds only: an acceptance hook that drives the viewer without input, for
//! screenshots and timing runs (the Reactor build had the same `CETERIS_DEV_PDF`).
//!
//! `CETERIS_DEV_PDF` holds comma separated steps, applied once after the first document
//! opens: `slides`, `page=N` (1 based), `zoom=F`, `select` (first line of the current
//! page), `find=TEXT`, `report` (logs the render timing four seconds later).
//!
//! Do not: compile this into release builds or read other variables here.

use std::time::Duration;

use gpui::{Context, Window};

use super::{PdfView, PdfViewMode};
use crate::ceteris::pdf::selection::TextPos;

const VARIABLE: &str = "CETERIS_DEV_PDF";

/// Steps from the environment, or `None` when the variable is unset.
pub(super) fn steps() -> Option<String> {
    std::env::var(VARIABLE).ok().filter(|steps| !steps.trim().is_empty())
}

impl PdfView {
    /// Applies the steps; called from render once the document and its size are known.
    pub(super) fn apply_dev_steps(
        &mut self,
        steps: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for step in steps.split(',').map(str::trim) {
            let (name, value) = step.split_once('=').unwrap_or((step, ""));
            match name {
                "slides" => self.switch_mode(PdfViewMode::Slides, cx),
                "page" => {
                    let page: usize = value.parse().unwrap_or_else(|_| {
                        panic!("{VARIABLE}: page={value} is not a page number")
                    });
                    match self.mode {
                        PdfViewMode::Slides => self.go_to_slide(page.saturating_sub(1), cx),
                        PdfViewMode::Scroll => {
                            let (_, height) = self.body_size();
                            if let Some(layout) = self.scroll_layout() {
                                self.scroll_y =
                                    layout.scroll_to_page(page.saturating_sub(1), height);
                            }
                        },
                    }
                },
                "zoom" => {
                    let zoom: f32 = value
                        .parse()
                        .unwrap_or_else(|_| panic!("{VARIABLE}: zoom={value} is not a number"));
                    self.set_zoom(zoom, cx);
                },
                "select" => self.dev_select_first_line(),
                "find" => {
                    self.open_find(window, cx);
                    let value = value.to_owned();
                    self.find.input.update(cx, |input, cx| input.set_value(value, window, cx));
                    self.run_find(cx);
                },
                "report" => {
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(Duration::from_secs(4)).await;
                        let _ = this.update(cx, |view, _| view.log_timing());
                    })
                    .detach();
                },
                other => panic!("{VARIABLE}: unknown step {other:?}"),
            }
        }
        log::info!("pdf view: dev steps applied: {steps}");
        cx.notify();
    }

    fn dev_select_first_line(&mut self) {
        let page = self.current_page();
        let Some(doc) = self.doc.as_ref() else { return };
        // Debug hook only: waiting for the lock on the UI thread is acceptable here.
        let text = super::document::load_text(&doc.doc, page)
            .unwrap_or_else(|error| panic!("{VARIABLE}: page {} text failed: {error}", page + 1));
        let first = (0..text.len()).find(|&index| text.rect(index).is_some()).unwrap_or(0);
        let line = text.line_at(first);
        self.selection.set(TextPos::new(page, line.start), TextPos::new(page, line.end));
        self.texts.insert(page, super::pages::TextSlot::Ready(text));
    }
}
