//! Paged reading of text files too large to edit (features/large-text-files.md,
//! ADR-016): text and JSON over 2 MB open as read only pages, one page in
//! memory at a time, so a multi GB log opens at once.
//!
//! Key design:
//! - A page is a fixed byte window. A line belongs to the page its first
//!   byte lies in, so no line is cut in two and every line belongs to
//!   exactly one page.
//! - Bytes are decoded lossily: a log with a stray byte still opens.
//!
//! Do not hold more than one page here; the view asks for the next one.

use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::Path;

/// Bytes per page. Big enough that a page scrolls for a while, small enough
/// that the editor shapes it at once.
pub const PAGE_BYTES: u64 = 512 * 1024;

/// How far past a page end the last line may run before it is cut.
pub const LINE_REACH: u64 = 64 * 1024;

/// Number of pages of a file of `len` bytes (at least one).
pub fn page_count(len: u64) -> u64 {
    len.div_ceil(PAGE_BYTES).max(1)
}

/// One page of a large file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub index: u64,
    pub count: u64,
    pub text: String,
}

/// Read page `index` of `path` (clamped to the last page). A line belongs to
/// the page its first byte lies in; the window reaches past the page end to
/// finish the last line, at most [`LINE_REACH`] bytes.
///
/// # Errors
/// When the file cannot be opened or read; the message names the file.
pub fn read_page(path: &Path, index: u64) -> Result<Page, String> {
    let fail = |error: std::io::Error| format!("read page {index} of {}: {error}", path.display());
    let mut file = std::fs::File::open(path).map_err(fail)?;
    let len = file.metadata().map_err(fail)?.len();
    let count = page_count(len);
    let index = index.min(count - 1);
    let start = index * PAGE_BYTES;
    let end = (start + PAGE_BYTES).min(len);
    // One byte early: it tells whether the page starts on a line start.
    let window_start = start.saturating_sub(1);
    let window_end = (end + LINE_REACH).min(len);
    file.seek(SeekFrom::Start(window_start)).map_err(fail)?;
    let mut window = Vec::with_capacity((window_end - window_start) as usize);
    file.take(window_end - window_start).read_to_end(&mut window).map_err(fail)?;
    let begin = if index == 0 {
        0
    } else {
        window.iter().position(|byte| *byte == b'\n').map_or(window.len(), |at| at + 1)
    };
    let page_end = (end - window_start) as usize;
    let finish = if end == len {
        window.len()
    } else {
        // The next line start at or after the page end follows a line break
        // at or after `page_end - 1`.
        window[page_end - 1..]
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(window.len(), |at| page_end + at)
    };
    let text = if begin < page_end && begin < finish {
        String::from_utf8_lossy(&window[begin..finish]).into_owned()
    } else {
        String::new()
    };
    Ok(Page { index, count, text })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_pages() {
        assert_eq!(page_count(0), 1);
        assert_eq!(page_count(PAGE_BYTES), 1);
        assert_eq!(page_count(PAGE_BYTES + 1), 2);
    }

    #[test]
    fn every_line_lands_on_exactly_one_page() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.log");
        let lines: Vec<String> =
            (0..60_000).map(|i| format!("line {i:06} {}", "x".repeat(i % 17))).collect();
        std::fs::write(&path, lines.join("\n")).unwrap();
        let first = read_page(&path, 0).unwrap();
        assert!(first.count > 1);
        let mut seen = Vec::new();
        for index in 0..first.count {
            let page = read_page(&path, index).unwrap();
            assert_eq!(page.count, first.count);
            seen.extend(page.text.lines().map(str::to_owned));
        }
        assert_eq!(seen, lines);
        assert_eq!(read_page(&path, 999).unwrap().index, first.count - 1);
    }
}
