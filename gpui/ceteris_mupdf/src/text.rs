//! The PDF viewer's text logic, pure and engine free: turns the characters an engine reports
//! (each with a box and a direction) into page text with inferred lines and spaces, and
//! answers the viewer's questions about it: which character is under the mouse, the
//! highlight rectangles of a range, the word or line around a character, and search.
//!
//! Key design (ported from the Reactor build's CharBoxPdfDoc.cs and PdfDoc.cs, ADR-046):
//! * Characters come in the engine's order with the direction their text runs on screen
//!   (rotated pages run down or up). A new line starts when the direction changes, the next
//!   character's middle leaves the previous one's band, or it jumps back against the
//!   direction. A gap wider than a quarter of the em becomes a space.
//! * Inferred line breaks are "\r\n" (two indices with no box), as PDFium reports them, so
//!   index arithmetic ported from the C# viewer stays the same. Inferred spaces get the gap
//!   as their box, so a selection highlight has no holes.
//! * Index space: one index per Unicode scalar (a Rust `char`). C# needed U+FFFD stand ins
//!   for characters outside the BMP; here every index holds the real character, so copying a
//!   range never splits a surrogate pair.
//! * Everything is in display points: origin top left, y down.
//!
//! Do not: call the engine or cache pages here (that is `pdf_doc.rs`); no UI types.

use std::ops::Range;

/// A rectangle in display points: the page as rendered, origin top left, y down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }

    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    /// False for a box with neither width nor height; such glyphs cannot be hit or highlighted.
    fn has_area(&self) -> bool {
        !(self.width <= 0.0 && self.height <= 0.0)
    }
}

/// The direction a line of text runs on screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Right,
    Down,
    Left,
    Up,
}

/// One character as an engine reports it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Char {
    pub ch: char,
    pub rect: Rect,
    pub dir: Direction,
}

/// A page's text with inferred lines and spaces; see the module header for the index space.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageText {
    chars: Vec<char>,
    /// `None` for inferred line breaks.
    boxes: Vec<Option<Rect>>,
    lines: Vec<u32>,
    /// The page's links (set by `PdfDoc::text`; empty from [`layout`] alone).
    links: Vec<Link>,
}

/// Where a link goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkTarget {
    /// A page of this document, 0 based.
    Page(usize),
    /// Anything else, as written in the PDF (usually an http or https URL).
    Uri(String),
}

/// A clickable area of a page, in display points.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub rect: Rect,
    pub target: LinkTarget,
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\u{a0}' | '\u{3000}')
}

/// A box seen along a reading direction: start and end along it, middle across it, em size.
fn axis(r: &Rect, dir: Direction) -> (f64, f64, f64, f64) {
    match dir {
        Direction::Right => (r.x, r.right(), r.y + r.height / 2.0, r.height),
        Direction::Left => (-r.right(), -r.x, r.y + r.height / 2.0, r.height),
        Direction::Down => (r.y, r.bottom(), r.x + r.width / 2.0, r.width),
        Direction::Up => (-r.bottom(), -r.y, r.x + r.width / 2.0, r.width),
    }
}

/// The box of the space inferred between `p` and `c` on a line running `p.dir`.
fn gap_box(p: &Char, c: &Char, gap: f64) -> Rect {
    let (pr, cr) = (&p.rect, &c.rect);
    match p.dir {
        Direction::Right => Rect::new(pr.right(), pr.y.min(cr.y), gap, pr.height.max(cr.height)),
        Direction::Left => Rect::new(cr.right(), pr.y.min(cr.y), gap, pr.height.max(cr.height)),
        Direction::Down => Rect::new(pr.x.min(cr.x), pr.bottom(), pr.width.max(cr.width), gap),
        Direction::Up => Rect::new(pr.x.min(cr.x), cr.bottom(), pr.width.max(cr.width), gap),
    }
}

/// Single character case fold for search: keeps one index per character, so a match's
/// range is valid in the page text. Characters whose lower case is longer stay as they are.
fn fold(c: char) -> char {
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

/// A word character: letters and digits below the CJK blocks, and '_'. CJK characters and
/// punctuation are words of one character.
fn is_word(c: char) -> bool {
    (c.is_alphanumeric() && (c as u32) < 0x2E80) || c == '_'
}

/// Infers lines and spaces from characters in engine order (see the module header).
pub fn layout(chars: &[Char]) -> PageText {
    let mut text = PageText {
        chars: Vec::with_capacity(chars.len() + chars.len() / 8),
        boxes: Vec::with_capacity(chars.len() + chars.len() / 8),
        lines: Vec::with_capacity(chars.len() + chars.len() / 8),
        links: Vec::new(),
    };
    let mut line = 0u32;
    let mut prev: Option<&Char> = None;
    for c in chars {
        if let Some(p) = prev {
            let (p_start, p_end, p_mid, p_size) = axis(&p.rect, p.dir);
            let (c_start, _, c_mid, c_size) = axis(&c.rect, p.dir);
            let size = p_size.max(c_size);
            let same_line = c.dir == p.dir
                && (c_mid - p_mid).abs() < size / 2.0
                && c_start > p_start - size / 2.0;
            if !same_line {
                text.push('\r', None, line);
                text.push('\n', None, line);
                line += 1;
            } else {
                let gap = c_start - p_end;
                if !is_space(c.ch) && !is_space(p.ch) && gap > size * 0.25 {
                    text.push(' ', Some(gap_box(p, c, gap)), line);
                }
            }
        }
        text.push(c.ch, Some(c.rect), line);
        prev = Some(c);
    }
    text
}

impl PageText {
    fn push(&mut self, ch: char, rect: Option<Rect>, line: u32) {
        self.chars.push(ch);
        self.boxes.push(rect);
        self.lines.push(line);
    }

    /// Attach the page's links (`PdfDoc::text` does this after layout).
    pub fn set_links(&mut self, links: Vec<Link>) {
        self.links = links;
    }

    pub fn links(&self) -> &[Link] {
        &self.links
    }

    /// The topmost link containing a page point, if any.
    pub fn link_at(&self, x: f64, y: f64) -> Option<&Link> {
        self.links.iter().rev().find(|link| {
            x >= link.rect.x
                && x <= link.rect.right()
                && y >= link.rect.y
                && y <= link.rect.bottom()
        })
    }

    /// Number of indices (characters plus inferred spaces and line breaks).
    pub fn len(&self) -> usize {
        self.chars.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    /// One character per index.
    pub fn chars(&self) -> &[char] {
        &self.chars
    }

    /// The box of one index; `None` for an inferred line break or an index past the end.
    pub fn rect(&self, index: usize) -> Option<Rect> {
        self.boxes.get(index).copied().flatten()
    }

    /// The inferred line of an index (0 based); `None` past the end.
    pub fn line(&self, index: usize) -> Option<u32> {
        self.lines.get(index).copied()
    }

    /// The whole page's text.
    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }

    /// The text of a range (for copying); the range is clamped to the page.
    pub fn text_of(&self, range: Range<usize>) -> String {
        let range = self.clamp(range);
        self.chars[range].iter().collect()
    }

    fn clamp(&self, range: Range<usize>) -> Range<usize> {
        let start = range.start.min(self.len());
        start..range.end.clamp(start, self.len())
    }

    /// The character nearest a display point within `tolerance` points, or `None`. A point
    /// inside a box always wins; between candidates the nearer centre wins (the overlapping
    /// boxes of a tight font).
    pub fn char_at(&self, x: f64, y: f64, tolerance: f64) -> Option<usize> {
        let mut best = None;
        let mut best_distance = f64::MAX;
        for (i, b) in self.boxes.iter().enumerate() {
            let Some(b) = b.filter(Rect::has_area) else { continue };
            let dx = if x < b.x {
                b.x - x
            } else if x > b.right() {
                x - b.right()
            } else {
                0.0
            };
            let dy = if y < b.y {
                b.y - y
            } else if y > b.bottom() {
                y - b.bottom()
            } else {
                0.0
            };
            if dx > tolerance || dy > tolerance {
                continue;
            }
            let cx = b.x + b.width / 2.0 - x;
            let cy = b.y + b.height / 2.0 - y;
            let d = (dx * dx + dy * dy) * 1e6 + cx * cx + cy * cy;
            if d < best_distance {
                best_distance = d;
                best = Some(i);
            }
        }
        best
    }

    /// Highlight rectangles of a range, one per run on a line, in display points.
    pub fn rects(&self, range: Range<usize>) -> Vec<Rect> {
        let mut out = Vec::new();
        let mut current: Option<(u32, Rect)> = None;
        for i in self.clamp(range) {
            let Some(b) = self.boxes[i].filter(Rect::has_area) else { continue };
            let line = self.lines[i];
            current = match current {
                Some((l, r)) if l == line => {
                    let (x, y) = (r.x.min(b.x), r.y.min(b.y));
                    Some((
                        l,
                        Rect::new(
                            x,
                            y,
                            r.right().max(b.right()) - x,
                            r.bottom().max(b.bottom()) - y,
                        ),
                    ))
                },
                Some((_, r)) => {
                    out.push(r);
                    Some((line, b))
                },
                None => Some((line, b)),
            };
        }
        out.extend(current.map(|(_, r)| r));
        out
    }

    /// The word around an index: letters and digits, or one character of CJK or punctuation.
    /// An index past the end gives the empty range at that index.
    pub fn word_at(&self, index: usize) -> Range<usize> {
        if index >= self.len() {
            return index..index;
        }
        if !is_word(self.chars[index]) {
            return index..index + 1;
        }
        let mut start = index;
        while start > 0 && is_word(self.chars[start - 1]) {
            start -= 1;
        }
        let mut end = index + 1;
        while end < self.len() && is_word(self.chars[end]) {
            end += 1;
        }
        start..end
    }

    /// The line around an index, between the inferred line breaks. The index is clamped to
    /// the page; an empty page gives `0..0`.
    pub fn line_at(&self, index: usize) -> Range<usize> {
        if self.is_empty() {
            return 0..0;
        }
        let index = index.min(self.len() - 1);
        let is_break = |c: char| c == '\r' || c == '\n';
        let mut start = index;
        while start > 0 && !is_break(self.chars[start - 1]) {
            start -= 1;
        }
        let mut end = index;
        while end < self.len() && !is_break(self.chars[end]) {
            end += 1;
        }
        start..end
    }

    /// Every non overlapping match of `query` on the page, in order. An empty query finds
    /// nothing. Without `match_case`, characters compare by their single character lower case.
    pub fn find(&self, query: &str, match_case: bool) -> Vec<Range<usize>> {
        let norm = |c: char| if match_case { c } else { fold(c) };
        let needle: Vec<char> = query.chars().map(norm).collect();
        if needle.is_empty() || needle.len() > self.len() {
            return Vec::new();
        }
        let hay: Vec<char> = self.chars.iter().map(|c| norm(*c)).collect();
        let mut out = Vec::new();
        let mut at = 0;
        while at + needle.len() <= hay.len() {
            if hay[at..at + needle.len()] == needle[..] {
                out.push(at..at + needle.len());
                at += needle.len();
            } else {
                at += 1;
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
