use super::*;

fn letter() -> PageSize {
    PageSize { width: 612.0, height: 792.0 }
}

fn pages(n: usize) -> Vec<PageSize> {
    vec![letter(); n]
}

#[test]
fn fit_width_fills_the_view_but_never_past_max_fit() {
    // Wide view: capped at 1.6x the natural size.
    assert_eq!(fit_width_scale(&pages(1), 4000.0), MAX_FIT);
    // Narrow view: the widest page fills the room left of the scroll bar.
    let scale = fit_width_scale(&pages(1), 700.0);
    assert!((scale - (700.0 - 2.0 * PAD - SCROLLBAR_RESERVE) / 612.0).abs() < 1e-5);
    // A tiny view still gets at least 100 px of room.
    assert!((fit_width_scale(&pages(1), 10.0) - 100.0 / 612.0).abs() < 1e-5);
    // Empty documents do not divide by zero.
    assert!(fit_width_scale(&[], 500.0).is_finite());
}

#[test]
fn zoom_is_clamped_and_multiplies_the_fit() {
    assert_eq!(clamp_zoom(0.01), MIN_ZOOM);
    assert_eq!(clamp_zoom(99.0), MAX_ZOOM);
    let base = ScrollLayout::new(&pages(2), 700.0, 1.0).scale;
    let zoomed = ScrollLayout::new(&pages(2), 700.0, 2.0).scale;
    assert!((zoomed - 2.0 * base).abs() < 1e-5);
}

#[test]
fn pages_stack_with_padding_and_gaps() {
    let layout = ScrollLayout::new(&pages(3), 700.0, 1.0);
    let h = 792.0 * layout.scale;
    assert_eq!(layout.page_area(0).y, PAD);
    assert!((layout.page_area(2).y - (PAD + 2.0 * (h + GAP))).abs() < 1e-3);
    assert!((layout.content_height() - (2.0 * PAD + 3.0 * h + 2.0 * GAP)).abs() < 1e-3);
    // Narrow pages are centred in the content.
    let mixed = [letter(), PageSize { width: 306.0, height: 792.0 }];
    let layout = ScrollLayout::new(&mixed, 700.0, 1.0);
    let wide = layout.page_area(0);
    let narrow = layout.page_area(1);
    assert!((narrow.x + narrow.width / 2.0 - (wide.x + wide.width / 2.0)).abs() < 1e-3);
}

#[test]
fn zoomed_content_is_wider_than_the_view_and_scrolls_sideways() {
    let layout = ScrollLayout::new(&pages(1), 700.0, 3.0);
    assert!(layout.content_width() > 700.0);
    assert!(layout.max_scroll_x(700.0) > 0.0);
    assert_eq!(layout.page_area(0).x, PAD);
    assert_eq!(ScrollLayout::new(&pages(1), 700.0, 1.0).max_scroll_x(700.0), 0.0);
}

#[test]
fn visible_pages_cover_exactly_the_band() {
    let layout = ScrollLayout::new(&pages(10), 700.0, 1.0);
    let h = 792.0 * layout.scale;
    assert_eq!(layout.visible(0.0, 10.0), 0..1);
    // A band that starts inside the gap after page 0 begins at page 1.
    let gap_top = PAD + h + 1.0;
    assert_eq!(layout.visible(gap_top, 5.0), 1..2);
    // A band spanning two page boundaries.
    let top = layout.page_area(3).y + h / 2.0;
    assert_eq!(layout.visible(top, h + GAP), 3..5);
    // Past the end stays on the last page.
    assert_eq!(layout.visible(1e9, 100.0), 9..10);
    assert_eq!(ScrollLayout::new(&[], 700.0, 1.0).visible(0.0, 100.0), 0..0);
}

#[test]
fn page_at_maps_content_points_to_page_points() {
    let layout = ScrollLayout::new(&pages(3), 700.0, 1.0);
    let area = layout.page_area(1);
    let hit = layout.page_at(area.x + 10.0 * layout.scale, area.y + 20.0 * layout.scale).unwrap();
    assert_eq!(hit.page, 1);
    assert!((hit.x - 10.0).abs() < 1e-3 && (hit.y - 20.0).abs() < 1e-3);
    // Left of the page clamps to x 0; the gap below a page belongs to it (bottom edge).
    let gap = layout.page_at(0.0, area.y + area.height + GAP / 2.0).unwrap();
    assert_eq!((gap.page, gap.x, gap.y), (1, 0.0, 792.0));
    // Above everything is the first page, below everything the last.
    assert_eq!(layout.page_at(10.0, -50.0).unwrap().page, 0);
    assert_eq!(layout.page_at(10.0, 1e9).unwrap().page, 2);
    assert!(ScrollLayout::new(&[], 700.0, 1.0).page_at(0.0, 0.0).is_none());
}

#[test]
fn zoom_keeps_the_middle_of_the_view_on_the_same_spot() {
    let before = ScrollLayout::new(&pages(20), 800.0, 1.0);
    let view_height = 600.0;
    let scroll = before.page_area(7).y + 123.0;
    let anchor = before.anchor(scroll, view_height);
    assert_eq!(anchor.page, 7);
    let after = ScrollLayout::new(&pages(20), 800.0, 2.0);
    let new_scroll = after.scroll_for(anchor, view_height);
    let again = after.anchor(new_scroll, view_height);
    assert_eq!(again.page, 7);
    assert!((again.fraction - anchor.fraction).abs() < 1e-4);
    // The page middle point is the same page point in both layouts.
    let mid_before = before.page_at(400.0, scroll + view_height / 2.0).unwrap();
    let mid_after = after.page_at(after.content_width() / 2.0, new_scroll + view_height / 2.0);
    assert!((mid_before.y - mid_after.unwrap().y).abs() < 0.01);
}

#[test]
fn scroll_targets_are_clamped() {
    let layout = ScrollLayout::new(&pages(2), 700.0, 1.0);
    assert_eq!(layout.scroll_for(Anchor { page: 0, fraction: 0.0 }, 300.0), 0.0);
    assert_eq!(
        layout.scroll_for(Anchor { page: 1, fraction: 1.0 }, 300.0),
        layout.max_scroll_y(300.0)
    );
    assert_eq!(layout.scroll_to_page(1, 300.0), layout.page_area(1).y - PAD);
    assert_eq!(layout.scroll_to_page(99, 1e6), 0.0);
    assert_eq!(layout.current_page(layout.scroll_to_page(1, 300.0), 300.0), 1);
}

#[test]
fn raster_size_follows_the_screen_until_the_cap() {
    assert_eq!(raster_size(612.0, 792.0, 1.0), (612, 792));
    assert_eq!(raster_size(612.0, 792.0, 1.5), (918, 1188));
    let (w, h) = raster_size(6120.0, 7920.0, 2.0);
    assert!(f64::from(w) * f64::from(h) <= MAX_RENDER_PIXELS);
    assert!((f64::from(w) / f64::from(h) - 612.0 / 792.0).abs() < 0.01);
    // A very long thin page is limited by the side cap, not the pixel cap.
    let (w, h) = raster_size(10.0, 40_000.0, 1.0);
    assert!(f64::from(h) <= MAX_RENDER_SIDE && w >= 1);
    assert_eq!(raster_size(0.0, 0.0, 1.0), (1, 1));
}

#[test]
fn fit_page_centres_the_whole_page_in_the_stage() {
    // Landscape slide in a tall stage: limited by width.
    let slide = PageSize { width: 360.0, height: 270.0 };
    let (area, scale) = fit_page(slide, 800.0, 1000.0, 20.0);
    assert!((area.width - 760.0).abs() < 1e-3);
    assert!((scale - 760.0 / 360.0).abs() < 1e-5);
    assert!((area.y - (1000.0 - area.height) / 2.0).abs() < 1e-3);
    // Same slide in a wide stage: limited by height.
    let (area, _) = fit_page(slide, 2000.0, 500.0, 20.0);
    assert!((area.height - 460.0).abs() < 1e-3);
    assert!((area.x - (2000.0 - area.width) / 2.0).abs() < 1e-3);
    let point = point_in_area(4, slide, area, area.width / 360.0, area.x + area.width, area.y);
    assert_eq!(point.page, 4);
    assert!((point.x - 360.0).abs() < 1e-3 && point.y.abs() < 1e-3);
}

#[test]
fn horizontal_scroll_keeps_its_middle_when_the_content_grows() {
    assert_eq!(rescale_scroll_x(0.0, 500.0, 500.0, 1000.0), 250.0);
    assert_eq!(rescale_scroll_x(100.0, 500.0, 1000.0, 500.0), 0.0);
    // Middle at 75% of 1000 is 750; at 75% of 2000 it is 1500, minus half the view.
    assert_eq!(rescale_scroll_x(500.0, 500.0, 1000.0, 2000.0), 1250.0);
}

#[test]
fn scrollbar_thumb_tracks_the_offset_and_inverts() {
    assert_eq!(scrollbar_thumb(500.0, 400.0, 0.0), None);
    let (start, length) = scrollbar_thumb(500.0, 2000.0, 0.0).unwrap();
    assert_eq!((start, length), (0.0, 125.0));
    let (start, _) = scrollbar_thumb(500.0, 2000.0, 1500.0).unwrap();
    assert_eq!(start, 375.0);
    // Past the end clamps.
    assert_eq!(scrollbar_thumb(500.0, 2000.0, 9999.0).unwrap().0, 375.0);
    // A huge document still gets a grabbable thumb.
    assert_eq!(scrollbar_thumb(500.0, 1e7, 0.0).unwrap().1, MIN_THUMB);
    for offset in [0.0, 300.0, 1500.0] {
        let (start, _) = scrollbar_thumb(500.0, 2000.0, offset).unwrap();
        assert!((offset_for_thumb(500.0, 2000.0, start) - offset).abs() < 1e-3);
    }
    assert_eq!(offset_for_thumb(500.0, 2000.0, -50.0), 0.0);
    assert_eq!(offset_for_thumb(500.0, 2000.0, 9999.0), 1500.0);
    assert_eq!(offset_for_thumb(500.0, 400.0, 10.0), 0.0);
}
