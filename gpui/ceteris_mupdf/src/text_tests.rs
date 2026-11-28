//! Unit tests of the engine free text logic. The layout cases are ported from
//! HayroLayoutTests in the Reactor build's NativeViewerTests.cs; the rest pin the
//! behaviour of hit testing, highlight rectangles, word and line ranges and search on
//! hand made characters, so they run without MuPDF.

use super::*;

/// A 10 point character at (x, y), 6 points wide, running right.
fn c(ch: char, x: f64, y: f64) -> Char {
    Char { ch, rect: Rect::new(x, y, 6.0, 10.0), dir: Direction::Right }
}

/// A word laid out left to right from (x, y), 6 points per character, no gaps.
fn word(text: &str, x: f64, y: f64) -> Vec<Char> {
    text.chars().enumerate().map(|(i, ch)| c(ch, x + 6.0 * i as f64, y)).collect()
}

fn indexed(t: &PageText) -> String {
    t.chars().iter().collect()
}

#[test]
fn wide_gap_becomes_a_space_with_the_gap_as_its_box() {
    let t = layout(&[c('a', 0.0, 0.0), c('b', 20.0, 0.0)]);
    assert_eq!(indexed(&t), "a b");
    assert_eq!(t.rect(1), Some(Rect::new(6.0, 0.0, 14.0, 10.0)));
}

#[test]
fn tight_gap_or_real_space_adds_no_space() {
    assert_eq!(indexed(&layout(&[c('a', 0.0, 0.0), c('b', 7.0, 0.0)])), "ab");
    assert_eq!(indexed(&layout(&[c('a', 0.0, 0.0), c(' ', 6.0, 0.0), c('b', 30.0, 0.0)])), "a b");
}

#[test]
fn next_line_or_jump_back_left_breaks_the_line() {
    let down = layout(&[c('a', 0.0, 0.0), c('b', 0.0, 14.0)]);
    assert_eq!(indexed(&down), "a\r\nb");
    assert_eq!(down.line(3), Some(down.line(0).unwrap() + 1));
    assert_eq!(down.rect(1), None, "inferred line breaks have no box");
    assert_eq!(indexed(&layout(&[c('a', 50.0, 0.0), c('b', 0.0, 2.0)])), "a\r\nb");
}

#[test]
fn outside_the_bmp_one_index_real_text_when_copied() {
    let t = layout(&[Char {
        ch: '\u{1F600}',
        rect: Rect::new(0.0, 0.0, 10.0, 10.0),
        dir: Direction::Right,
    }]);
    assert_eq!(t.len(), 1);
    assert_eq!(t.text_of(0..1), "\u{1F600}");
}

#[test]
fn direction_change_breaks_the_line_and_down_runs_join() {
    let down = |ch, y| Char { ch, rect: Rect::new(0.0, y, 10.0, 6.0), dir: Direction::Down };
    assert_eq!(indexed(&layout(&[down('a', 0.0), down('b', 6.0), down('c', 30.0)])), "ab c");
    let mixed = [c('a', 0.0, 0.0), Char { dir: Direction::Down, ..c('b', 6.0, 0.0) }];
    assert_eq!(indexed(&layout(&mixed)), "a\r\nb");
}

#[test]
fn empty_input_gives_an_empty_page() {
    let t = layout(&[]);
    assert!(t.is_empty());
    assert_eq!(t.text(), "");
    assert_eq!(t.char_at(0.0, 0.0, 4.0), None);
    assert_eq!(t.line_at(5), 0..0);
    assert!(t.rects(0..10).is_empty());
}

#[test]
fn char_at_prefers_inside_then_nearer_centre_and_respects_tolerance() {
    let t = layout(&word("ab", 0.0, 0.0));
    assert_eq!(t.char_at(2.0, 5.0, 4.0), Some(0));
    assert_eq!(t.char_at(8.0, 5.0, 4.0), Some(1));
    assert_eq!(t.char_at(15.0, 5.0, 4.0), Some(1), "3 points right of b is inside the tolerance");
    assert_eq!(t.char_at(17.0, 5.0, 4.0), None, "5 points right of b is outside it");
    // Overlapping boxes: both contain x = 5.5, the nearer centre wins.
    let t = layout(&[c('a', 0.0, 0.0), c('b', 5.0, 0.0)]);
    assert_eq!(t.char_at(5.5, 5.0, 4.0), Some(0));
    assert_eq!(t.char_at(6.5, 5.0, 4.0), Some(1));
}

#[test]
fn char_at_skips_boxes_without_area() {
    let zero = Char { ch: 'z', rect: Rect::new(0.0, 0.0, 0.0, 0.0), dir: Direction::Right };
    assert_eq!(layout(&[zero]).char_at(0.0, 0.0, 4.0), None);
}

#[test]
fn rects_one_per_line_union_of_boxes_and_clamped() {
    let mut chars = word("ab", 0.0, 0.0);
    chars.extend(word("cd", 0.0, 20.0));
    let t = layout(&chars);
    assert_eq!(indexed(&t), "ab\r\ncd");
    assert_eq!(
        t.rects(0..t.len()),
        vec![Rect::new(0.0, 0.0, 12.0, 10.0), Rect::new(0.0, 20.0, 12.0, 10.0)]
    );
    assert_eq!(
        t.rects(1..5),
        vec![Rect::new(6.0, 0.0, 6.0, 10.0), Rect::new(0.0, 20.0, 6.0, 10.0)]
    );
    assert_eq!(
        t.rects(4..100),
        vec![Rect::new(0.0, 20.0, 12.0, 10.0)],
        "end past the page is clamped"
    );
    assert!(t.rects(100..200).is_empty());
    assert!(t.rects(2..4).is_empty(), "a line break alone has no rectangle");
}

#[test]
fn text_of_clamps_the_range() {
    let t = layout(&word("hello", 0.0, 0.0));
    assert_eq!(t.text_of(1..3), "el");
    assert_eq!(t.text_of(3..99), "lo");
    assert_eq!(t.text_of(99..100), "");
    #[allow(clippy::reversed_empty_ranges)]
    let backwards = 4..2;
    assert_eq!(t.text_of(backwards), "");
}

#[test]
fn word_at_letters_digits_underscore_cjk_and_punctuation() {
    let t = layout(&word("ab_1,c 中文", 0.0, 0.0));
    let text = indexed(&t);
    assert_eq!(text, "ab_1,c 中文");
    assert_eq!(t.word_at(1), 0..4);
    assert_eq!(t.word_at(4), 4..5, "punctuation is a word of one");
    assert_eq!(t.word_at(7), 7..8, "each CJK character is a word of one");
    assert_eq!(t.word_at(50), 50..50, "past the end gives an empty range there");
}

#[test]
fn line_at_stops_at_inferred_breaks_and_clamps() {
    let mut chars = word("alpha", 0.0, 0.0);
    chars.extend(word("beta", 0.0, 20.0));
    let t = layout(&chars);
    assert_eq!(t.line_at(2), 0..5);
    assert_eq!(t.text_of(t.line_at(8)), "beta");
    assert_eq!(t.text_of(t.line_at(999)), "beta");
}

#[test]
fn find_case_rules_and_non_overlapping() {
    let t = layout(&word("cat Cat CAT", 0.0, 0.0));
    assert_eq!(t.find("cat", false), vec![0..3, 4..7, 8..11]);
    assert_eq!(t.find("Cat", true), vec![4..7]);
    assert!(t.find("", false).is_empty());
    assert!(t.find("a longer query than the page", false).is_empty());
    assert_eq!(layout(&word("aaaa", 0.0, 0.0)).find("aa", true), vec![0..2, 2..4]);
}

#[test]
fn find_indices_stay_aligned_after_characters_outside_the_bmp() {
    let mut chars =
        vec![Char { ch: '\u{1D465}', rect: Rect::new(0.0, 0.0, 6.0, 10.0), dir: Direction::Right }];
    chars.extend(word("x", 6.0, 0.0));
    let t = layout(&chars);
    let hits = t.find("x", true);
    assert_eq!(hits, vec![1..2]);
    assert_eq!(t.text_of(hits[0].clone()), "x");
}
