//! End to end selection mapping: a screen point goes through the scroll layout to a page
//! point, through `PageText::char_at` to a character, and the selection's rectangles come
//! back to the same place on screen. Uses the engine free text logic of `ceteris_mupdf`.

use ceteris_mupdf::{Char, Direction, Rect, layout as text_layout};

use super::layout::{PageSize, ScrollLayout};
use super::selection::{Selection, TextPos, drag_focus};

/// "Hello world" on one line at y 100, each glyph 10 x 12 points, a gap before "world".
fn page_text() -> ceteris_mupdf::PageText {
    let mut chars = Vec::new();
    for (i, ch) in "Hello".chars().enumerate() {
        chars.push(Char {
            ch,
            rect: Rect::new(50.0 + 10.0 * i as f64, 100.0, 10.0, 12.0),
            dir: Direction::Right,
        });
    }
    for (i, ch) in "world".chars().enumerate() {
        chars.push(Char {
            ch,
            rect: Rect::new(120.0 + 10.0 * i as f64, 100.0, 10.0, 12.0),
            dir: Direction::Right,
        });
    }
    text_layout(&chars)
}

#[test]
fn a_screen_point_selects_the_character_drawn_under_it() {
    let pages = vec![PageSize { width: 612.0, height: 792.0 }; 3];
    let layout = ScrollLayout::new(&pages, 900.0, 1.0);
    let text = page_text();
    assert_eq!(text.text(), "Hello world");
    let area = layout.page_area(1);
    let scroll_y = area.y - 40.0;
    // The middle of 'w' (page point 125, 106) as a body point at this scroll offset.
    let screen = (area.x + 125.0 * layout.scale, area.y + 106.0 * layout.scale - scroll_y);
    let point = layout.page_at(screen.0, screen.1 + scroll_y).unwrap();
    assert_eq!(point.page, 1);
    let hit = text.char_at(point.x, point.y, 2.0).unwrap();
    assert_eq!(text.chars()[hit], 'w');

    // Drag from 'w' back to 'e': backward drags start at the character under the pointer.
    let anchor = TextPos::new(1, hit);
    let e = text.char_at(65.0, 106.0, 2.0).unwrap();
    let mut selection = Selection::default();
    selection.set(anchor, anchor);
    assert!(selection.extend_to(drag_focus(anchor, 1, e)));
    let range = selection.page_range(1, text.len()).unwrap();
    assert_eq!(text.text_of(range.clone()), "ello ");

    // The highlight is one rectangle on the line, from 'e' to the end of the gap.
    let rects = text.rects(range);
    assert_eq!(rects.len(), 1);
    let left_on_screen = area.x + rects[0].x as f32 * layout.scale;
    assert!((left_on_screen - (area.x + 60.0 * layout.scale)).abs() < 1e-3);
}

#[test]
fn a_double_click_word_and_triple_click_line_map_to_the_page_text() {
    let text = page_text();
    let o = text.char_at(95.0, 106.0, 2.0).unwrap();
    assert_eq!(text.text_of(text.word_at(o)), "Hello");
    assert_eq!(text.text_of(text.line_at(o)), "Hello world");
}
