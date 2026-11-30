//! Scroll | Slides memory of the viewer (features/pdf-slides-view.md): the choice
//! made for a PDF is kept for that file beside this pane for the life of the
//! app, so switching pills or tabs and coming back keeps it, while another
//! file starts in Scroll.
//!
//! Do not draw anything here; the PDF view owns its toolbar.

use std::path::PathBuf;

use gpui::{Context, Entity, Subscription};

use super::{Body, FileViewer};
use crate::gpui_shell::ceteris::pdf::{PdfView, PdfViewEvent, PdfViewMode};

/// Modes chosen per file in this viewer.
#[derive(Default)]
pub(super) struct PdfModes {
    chosen: std::collections::HashMap<PathBuf, PdfViewMode>,
    _events: Option<Subscription>,
}

impl FileViewer {
    /// The typed PDF view of the body, when it shows a PDF.
    fn pdf_view(&self) -> Option<Entity<PdfView>> {
        match &self.body {
            Body::Pdf { handle } => handle.view.clone().downcast::<PdfView>().ok(),
            _ => None,
        }
    }

    /// Restore the mode chosen for the shown PDF and follow later choices.
    pub(super) fn attach_pdf_mode(&mut self, cx: &mut Context<Self>) {
        self.pdf_modes._events = None;
        let Some(view) = self.pdf_view() else { return };
        let path = self.list.shown().to_path_buf();
        if let Some(mode) = self.pdf_modes.chosen.get(&path).copied() {
            view.update(cx, |view, cx| view.set_mode(mode, cx));
        }
        self.pdf_modes._events = Some(cx.subscribe(&view, move |this, _, event, _| {
            if let PdfViewEvent::ModeChanged(mode) = event {
                this.pdf_modes.chosen.insert(path.clone(), *mode);
            }
        }));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn modes_start_empty() {
        assert!(super::PdfModes::default().chosen.is_empty());
    }
}
