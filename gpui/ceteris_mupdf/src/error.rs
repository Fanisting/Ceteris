//! Errors of ceteris_mupdf. Each one names the operation, the values involved, the engine's own
//! message when there is one, likely causes and a next step, so a viewer can show it as is.

use std::fmt;

/// The engine this build uses, for messages.
#[cfg(all(windows, not(feature = "hayro")))]
const ENGINE: &str = "MuPDF";
#[cfg(any(not(windows), feature = "hayro"))]
const ENGINE: &str = "hayro";

/// What went wrong, for callers that branch on it (for example a password prompt later).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// The bytes are not a readable PDF (damaged, truncated or another format).
    Damaged,
    /// The PDF needs a password; opening encrypted files is not supported yet.
    Encrypted,
    /// One page could not be loaded or read.
    Page,
    /// The engine failed while drawing or ran out of memory.
    Engine,
    /// The caller passed a page index or size outside what the document allows.
    InvalidArgument,
    /// The requested bitmap is larger than [`crate::MAX_PIXELS`] or 65535 on a side.
    TooLarge,
}

/// An error from the engine or from argument checks; see the module header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    op: &'static str,
    kind: ErrorKind,
    detail: String,
}

impl Error {
    pub(crate) fn new(op: &'static str, kind: ErrorKind, detail: impl Into<String>) -> Self {
        Self { op, kind, detail: detail.into() }
    }

    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// The operation that failed, for example `"Document::render_bgra"`.
    pub fn op(&self) -> &'static str {
        self.op
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { op, detail, .. } = self;
        match self.kind {
            ErrorKind::Damaged => write!(
                f,
                "{op}: {ENGINE} could not read the file as a PDF ({detail}). Possible causes: the file is \
                 damaged or truncated, or it is not a PDF. Next step: open it in another viewer to check, \
                 or get a fresh copy."
            ),
            ErrorKind::Encrypted => write!(
                f,
                "{op}: the PDF is password protected ({detail}). Possible causes: the author set an open \
                 password, or the file uses encryption {ENGINE} cannot open without one. Next step: remove the \
                 password in another tool; password entry is not supported yet."
            ),
            ErrorKind::Page => write!(
                f,
                "{op}: {detail}. Possible causes: a damaged page, or a PDF feature {ENGINE} does not support. \
                 Next step: try the next page; if every page fails, the file is damaged."
            ),
            ErrorKind::Engine => write!(
                f,
                "{op}: {ENGINE} failed ({detail}). Possible causes: out of memory, or a damaged image or font \
                 on the page. Next step: render at a smaller size, or reopen the file."
            ),
            ErrorKind::InvalidArgument => write!(
                f,
                "{op}: {detail}. Possible causes: a stale page index after the document changed, or a zero \
                 sized view. Next step: check the caller's page and size values."
            ),
            ErrorKind::TooLarge => write!(
                f,
                "{op}: {detail}. Possible causes: a very large zoom or a very tall page. Next step: render a \
                 smaller bitmap and scale it on screen, or render tiles."
            ),
        }
    }
}

impl std::error::Error for Error {}
