//! Domain logic of the PDF viewer (feature ids pdf-viewer and pdf-slides): page layout and
//! zoom math, selection over page text, the slides wheel gate, and the live refresh rule.
//! All of it is pure and testable without a window; the GPUI view lives in
//! `gpui_shell/ceteris/pdf/` and the engine in the `ceteris_mupdf` crate.
//!
//! Units: page sizes and text boxes are display points (as `ceteris_mupdf` reports them);
//! layout positions are logical pixels of the view; `scale` converts points to pixels.
//!
//! Do not: touch GPUI, the engine or the file system here (the refresh poller reads file
//! stamps in the view and hands them to [`refresh::RefreshWatch`]).

pub(crate) mod layout;
pub(crate) mod refresh;
pub(crate) mod selection;
pub(crate) mod slides;

#[cfg(all(test, feature = "gpui-shell"))]
#[path = "pdf/mapping_tests.rs"]
mod mapping_tests;
