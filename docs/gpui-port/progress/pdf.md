# PDF viewer (agent pdf, branch gpui/pdf)

Feature ids: pdf-viewer, pdf-slides (and the PDF part of viewer-shell).

## Layout

| Where | What |
|---|---|
| `gpui/pebrel_app/src/ceteris/pdf/` | Pure logic with tests: `layout.rs` (scroll layout, fit width, zoom anchor, raster cap, scroll bars), `selection.rs`, `slides.rs` (wheel gate, click turn, thumbnail strip), `refresh.rs` (live refresh rule) |
| `gpui/pebrel_app/src/gpui_shell/ceteris/pdf/` | The GPUI view: `mod.rs` (PdfView, actions, entry point), `document.rs` (engine jobs), `pages.rs` (bitmaps), `input.rs`, `find.rs`, `paint.rs`, `refresh.rs`, `view.rs` |
| `workspace.rs` and friends | `WorkspaceTab::Pdf`, routing in `documents.rs`, `doc_tabs::openable_in_app` |

Entry point for hosts: `cx.new(|cx| PdfView::new(path, window, cx))`; optional
`set_active(bool)`, `set_mode(PdfViewMode)`, events `PdfViewEvent::{ModeChanged, PageChanged}`.

## Status

In progress. See the final report in the coordinator thread for timings and screenshots.
