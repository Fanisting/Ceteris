use super::*;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn one_mouse_notch_turns_one_page() {
    let mut pager = WheelPager::default();
    let t0 = Instant::now();
    assert_eq!(pager.wheel(100.0, t0), Some(1));
    // A second notch inside the cooldown is ignored, one after it turns again.
    assert_eq!(pager.wheel(100.0, t0 + ms(100)), None);
    assert_eq!(pager.wheel(100.0, t0 + ms(400)), Some(1));
    assert_eq!(pager.wheel(-100.0, t0 + ms(800)), Some(-1));
}

#[test]
fn touchpad_deltas_add_up_before_a_turn() {
    let mut pager = WheelPager::default();
    let t0 = Instant::now();
    assert_eq!(pager.wheel(20.0, t0), None);
    assert_eq!(pager.wheel(20.0, t0 + ms(16)), None);
    assert_eq!(pager.wheel(20.0, t0 + ms(32)), Some(1));
}

#[test]
fn an_inertia_flick_turns_only_one_page() {
    let mut pager = WheelPager::default();
    let t0 = Instant::now();
    assert_eq!(pager.wheel(60.0, t0), Some(1));
    // A second of small deltas keeps extending the cooldown.
    for step in 1..60 {
        assert_eq!(pager.wheel(10.0, t0 + ms(step * 16)), None, "step {step}");
    }
    // After the hand rests longer than the cooldown, turning works again.
    assert_eq!(pager.wheel(100.0, t0 + ms(59 * 16 + 300)), Some(1));
}

#[test]
fn a_resting_wheel_drops_a_partial_sum() {
    let mut pager = WheelPager::default();
    let t0 = Instant::now();
    assert_eq!(pager.wheel(40.0, t0), None);
    assert_eq!(pager.wheel(40.0, t0 + ms(250)), None);
    assert_eq!(pager.wheel(40.0, t0 + ms(260)), Some(1));
}

#[test]
fn clicks_turn_by_half_and_stay_in_the_document() {
    assert_eq!(click_turn(10.0, 100.0), -1);
    assert_eq!(click_turn(50.0, 100.0), 1);
    assert_eq!(turned(0, -1, 5), 0);
    assert_eq!(turned(4, 1, 5), 4);
    assert_eq!(turned(2, 1, 5), 3);
    assert_eq!(turned(0, 1, 0), 0);
}

#[test]
fn thumbnails_keep_the_page_aspect() {
    let strip = ThumbStrip::new(&[(1600.0, 900.0), (612.0, 792.0)]);
    let (left0, width0) = strip.thumb(0);
    let (left1, width1) = strip.thumb(1);
    assert_eq!(left0, THUMB_GAP);
    assert_eq!(width0, (16.0 / 9.0 * THUMB_HEIGHT).round());
    assert_eq!(left1, left0 + width0 + THUMB_GAP);
    assert_eq!(width1, (612.0 / 792.0 * THUMB_HEIGHT).round());
    assert_eq!(strip.total_width(), left1 + width1 + THUMB_GAP);
}

#[test]
fn only_thumbnails_near_the_view_are_wanted() {
    let strip = ThumbStrip::new(&vec![(160.0, 90.0); 200]);
    let wanted = strip.wanted(0.0, 600.0);
    assert_eq!(wanted.start, 0);
    let (left, _) = strip.thumb(wanted.end - 1);
    assert!(left <= 600.0 + THUMB_PRELOAD);
    assert!(wanted.end < 200);
    let later = strip.wanted(5000.0, 600.0);
    assert!(later.start > 0);
    let (left, width) = strip.thumb(later.start);
    assert!(left + width >= 5000.0 - THUMB_PRELOAD);
}

#[test]
fn hit_finds_the_thumbnail_under_the_pointer() {
    let strip = ThumbStrip::new(&vec![(160.0, 90.0); 3]);
    let (left, width) = strip.thumb(1);
    assert_eq!(strip.hit(left + width / 2.0), Some(1));
    assert_eq!(strip.hit(left - THUMB_GAP / 2.0), None);
    assert_eq!(strip.hit(0.0), None);
}

#[test]
fn keep_visible_scrolls_as_little_as_needed() {
    let strip = ThumbStrip::new(&vec![(160.0, 90.0); 50]);
    // Already visible: unchanged.
    assert_eq!(strip.keep_visible(0.0, 600.0, 1), 0.0);
    // Off to the right: its right edge lands at the view's edge plus the margin.
    let (left, width) = strip.thumb(20);
    assert_eq!(strip.keep_visible(0.0, 600.0, 20), left + width - 600.0 + THUMB_KEEP_PAD);
    // Off to the left: its left edge minus the margin.
    let (left, _) = strip.thumb(3);
    assert_eq!(strip.keep_visible(2000.0, 600.0, 3), left - THUMB_KEEP_PAD);
    // Clamped at both ends.
    assert_eq!(strip.keep_visible(500.0, 600.0, 0), 0.0);
    assert!(strip.keep_visible(0.0, 600.0, 49) <= strip.total_width() - 600.0);
}
