//! Live refresh rule of the PDF viewer (feature pdf-viewer): when the file changes on disk
//! (latexmk rebuilds), read it again, but never a half written file.
//!
//! Key design (from the Electron store, pdf-view-store.ts): the view polls the file's size
//! and modification time. A reload starts only after two polls in a row agree on a stamp
//! that differs from the one the shown document was read at, so a file still being written
//! (its stamp keeps moving) is left alone. A stamp whose read did not parse is remembered and
//! not retried until the file changes again; the old document stays on screen meanwhile. A
//! missing file (a build deletes it first) is treated as "still writing".
//!
//! Do not: read files or keep timers here; the view polls and reports stamps.

use std::time::SystemTime;

/// What a poll saw of the file: size and modification time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FileStamp {
    pub len: u64,
    pub modified: Option<SystemTime>,
}

impl FileStamp {
    pub(crate) fn of(metadata: &std::fs::Metadata) -> Self {
        Self { len: metadata.len(), modified: metadata.modified().ok() }
    }
}

/// The poller's decision for one observation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RefreshStep {
    /// Nothing to do now.
    Wait,
    /// Read the file again; it is expected to have this stamp.
    Reload(FileStamp),
}

/// State of the refresh rule; see the module header.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RefreshWatch {
    /// Stamp the shown document was read at.
    baseline: Option<FileStamp>,
    /// A new stamp seen once; a second equal poll starts the reload.
    candidate: Option<FileStamp>,
    /// Stamp whose read did not parse; not retried until the file changes.
    failed: Option<FileStamp>,
    /// A reload is running; polls wait for it.
    loading: bool,
}

impl RefreshWatch {
    /// The shown document was read at `stamp`.
    pub(crate) fn loaded(&mut self, stamp: FileStamp) {
        *self = Self { baseline: Some(stamp), ..Self::default() };
    }

    /// The read at `stamp` did not parse; keep the old document and wait for a change.
    pub(crate) fn failed(&mut self, stamp: FileStamp) {
        self.failed = Some(stamp);
        self.candidate = None;
        self.loading = false;
    }

    /// The read was dropped without a verdict (the file changed while it was read, or a
    /// newer request replaced it); the next polls decide again.
    pub(crate) fn abandoned(&mut self) {
        self.candidate = None;
        self.loading = false;
    }

    /// A reload asked for by the user ("Cannot refresh" clicked) is starting.
    pub(crate) fn forced(&mut self) {
        self.candidate = None;
        self.loading = true;
    }

    /// True while a reload runs.
    pub(crate) fn is_loading(&self) -> bool {
        self.loading
    }

    /// True when the latest read failed and the old document is shown.
    pub(crate) fn has_failed(&self) -> bool {
        self.failed.is_some()
    }

    /// Feeds one poll; `None` when the file could not be stat'ed (missing or locked).
    pub(crate) fn observe(&mut self, stamp: Option<FileStamp>) -> RefreshStep {
        if self.loading {
            return RefreshStep::Wait;
        }
        let Some(stamp) = stamp else {
            self.candidate = None;
            return RefreshStep::Wait;
        };
        if Some(stamp) == self.baseline || Some(stamp) == self.failed {
            self.candidate = None;
            return RefreshStep::Wait;
        }
        if self.candidate == Some(stamp) {
            self.candidate = None;
            self.loading = true;
            return RefreshStep::Reload(stamp);
        }
        self.candidate = Some(stamp);
        RefreshStep::Wait
    }
}

#[cfg(test)]
#[path = "refresh_tests.rs"]
mod tests;
