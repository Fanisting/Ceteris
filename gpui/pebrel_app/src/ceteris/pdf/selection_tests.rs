use super::*;

#[test]
fn an_empty_selection_covers_nothing() {
    let mut selection = Selection::default();
    assert!(selection.is_empty());
    assert_eq!(selection.ordered(), None);
    assert_eq!(selection.page_range(0, 10), None);
    // Extending without an anchor does nothing.
    assert!(!selection.extend_to(TextPos::new(0, 3)));
    selection.set(TextPos::new(1, 4), TextPos::new(1, 4));
    assert!(selection.is_empty());
    assert_eq!(selection.page_range(1, 10), None);
}

#[test]
fn a_backward_selection_is_ordered_for_reading() {
    let mut selection = Selection::default();
    selection.set(TextPos::new(2, 5), TextPos::new(0, 7));
    assert_eq!(selection.ordered(), Some((TextPos::new(0, 7), TextPos::new(2, 5))));
    assert!(!selection.is_empty());
}

#[test]
fn page_ranges_split_a_selection_over_pages() {
    let mut selection = Selection::default();
    selection.set(TextPos::new(0, 7), TextPos::new(2, 5));
    assert_eq!(selection.page_range(0, 20), Some(7..20));
    assert_eq!(selection.page_range(1, 30), Some(0..30));
    assert_eq!(selection.page_range(2, 30), Some(0..5));
    assert_eq!(selection.page_range(3, 30), None);
    // Indices past a page's end clamp to it.
    assert_eq!(selection.page_range(0, 5), None);
    // An empty page in the middle yields nothing rather than an empty range.
    assert_eq!(selection.page_range(1, 0), None);
}

#[test]
fn extend_reports_whether_the_focus_moved() {
    let mut selection = Selection::default();
    selection.set(TextPos::new(0, 1), TextPos::new(0, 1));
    assert!(selection.extend_to(TextPos::new(0, 4)));
    assert!(!selection.extend_to(TextPos::new(0, 4)));
    assert_eq!(selection.anchor(), Some(TextPos::new(0, 1)));
}

#[test]
fn select_all_spans_the_document() {
    let mut selection = Selection::default();
    selection.select_all(0, 0);
    assert!(selection.is_empty());
    selection.select_all(3, 12);
    assert_eq!(selection.ordered(), Some((TextPos::new(0, 0), TextPos::new(2, 12))));
}

#[test]
fn dragging_forward_includes_the_character_under_the_pointer() {
    let anchor = TextPos::new(1, 10);
    assert_eq!(drag_focus(anchor, 1, 10), TextPos::new(1, 11));
    assert_eq!(drag_focus(anchor, 1, 14), TextPos::new(1, 15));
    assert_eq!(drag_focus(anchor, 2, 0), TextPos::new(2, 1));
    // Backward starts at the character under the pointer.
    assert_eq!(drag_focus(anchor, 1, 3), TextPos::new(1, 3));
    assert_eq!(drag_focus(anchor, 0, 99), TextPos::new(0, 99));
}

#[test]
fn selected_text_joins_pages_and_normalises_breaks() {
    let pages = ["Hello\r\nworld", "second page", "third"];
    let text = selected_text(TextPos::new(0, 6), TextPos::new(2, 3), |page, from, to| {
        let chars: Vec<char> = pages[page].chars().collect();
        let to = to.unwrap_or(chars.len());
        Ok::<_, ()>(chars[from..to].iter().collect())
    })
    .unwrap();
    assert_eq!(text, "\nworld\nsecond page\nthi");
}

#[test]
fn selected_text_stops_at_the_first_error() {
    let mut asked = Vec::new();
    let result = selected_text(TextPos::new(0, 0), TextPos::new(3, 1), |page, _, _| {
        asked.push(page);
        if page == 1 { Err("page 1 broken") } else { Ok(String::new()) }
    });
    assert_eq!(result, Err("page 1 broken"));
    assert_eq!(asked, vec![0, 1]);
}
