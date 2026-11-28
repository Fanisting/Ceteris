use super::*;
use std::time::{Duration, UNIX_EPOCH};

fn stamp(len: u64, secs: u64) -> FileStamp {
    FileStamp { len, modified: Some(UNIX_EPOCH + Duration::from_secs(secs)) }
}

fn loaded_at(at: FileStamp) -> RefreshWatch {
    let mut watch = RefreshWatch::default();
    watch.loaded(at);
    watch
}

#[test]
fn an_unchanged_file_never_reloads() {
    let mut watch = loaded_at(stamp(100, 1));
    for _ in 0..5 {
        assert_eq!(watch.observe(Some(stamp(100, 1))), RefreshStep::Wait);
    }
}

#[test]
fn a_change_reloads_after_two_equal_polls() {
    let mut watch = loaded_at(stamp(100, 1));
    assert_eq!(watch.observe(Some(stamp(200, 2))), RefreshStep::Wait);
    assert_eq!(watch.observe(Some(stamp(200, 2))), RefreshStep::Reload(stamp(200, 2)));
    assert!(watch.is_loading());
    // Polls wait while the reload runs.
    assert_eq!(watch.observe(Some(stamp(300, 3))), RefreshStep::Wait);
    watch.loaded(stamp(200, 2));
    assert!(!watch.is_loading());
    assert_eq!(watch.observe(Some(stamp(200, 2))), RefreshStep::Wait);
}

#[test]
fn a_file_still_being_written_waits_until_it_settles() {
    let mut watch = loaded_at(stamp(100, 1));
    // The size keeps growing: every poll sees a new stamp.
    for len in [150, 180, 220, 260] {
        assert_eq!(watch.observe(Some(stamp(len, 2))), RefreshStep::Wait);
    }
    assert_eq!(watch.observe(Some(stamp(260, 2))), RefreshStep::Reload(stamp(260, 2)));
}

#[test]
fn a_missing_file_resets_the_candidate() {
    let mut watch = loaded_at(stamp(100, 1));
    assert_eq!(watch.observe(Some(stamp(200, 2))), RefreshStep::Wait);
    assert_eq!(watch.observe(None), RefreshStep::Wait);
    // The candidate was dropped, so one more poll is needed.
    assert_eq!(watch.observe(Some(stamp(200, 2))), RefreshStep::Wait);
    assert_eq!(watch.observe(Some(stamp(200, 2))), RefreshStep::Reload(stamp(200, 2)));
}

#[test]
fn a_failed_parse_is_not_retried_until_the_file_changes() {
    let mut watch = loaded_at(stamp(100, 1));
    watch.observe(Some(stamp(50, 2)));
    assert_eq!(watch.observe(Some(stamp(50, 2))), RefreshStep::Reload(stamp(50, 2)));
    watch.failed(stamp(50, 2));
    assert!(watch.has_failed());
    for _ in 0..3 {
        assert_eq!(watch.observe(Some(stamp(50, 2))), RefreshStep::Wait);
    }
    // The writer finishes: a new stamp reloads and success clears the failure.
    watch.observe(Some(stamp(400, 3)));
    assert_eq!(watch.observe(Some(stamp(400, 3))), RefreshStep::Reload(stamp(400, 3)));
    watch.loaded(stamp(400, 3));
    assert!(!watch.has_failed());
}

#[test]
fn a_file_back_at_the_baseline_does_not_reload() {
    let mut watch = loaded_at(stamp(100, 1));
    watch.observe(Some(stamp(50, 2)));
    watch.observe(Some(stamp(100, 1)));
    assert_eq!(watch.observe(Some(stamp(100, 1))), RefreshStep::Wait);
}

#[test]
fn an_abandoned_read_lets_the_next_polls_decide() {
    let mut watch = loaded_at(stamp(100, 1));
    watch.observe(Some(stamp(200, 2)));
    watch.observe(Some(stamp(200, 2)));
    watch.abandoned();
    assert!(!watch.is_loading());
    assert_eq!(watch.observe(Some(stamp(300, 3))), RefreshStep::Wait);
    assert_eq!(watch.observe(Some(stamp(300, 3))), RefreshStep::Reload(stamp(300, 3)));
}

#[test]
fn a_forced_reload_blocks_polls_until_it_ends() {
    let mut watch = loaded_at(stamp(100, 1));
    watch.forced();
    assert_eq!(watch.observe(Some(stamp(200, 2))), RefreshStep::Wait);
    assert_eq!(watch.observe(Some(stamp(200, 2))), RefreshStep::Wait);
    watch.loaded(stamp(200, 2));
    assert_eq!(watch.observe(Some(stamp(200, 2))), RefreshStep::Wait);
}
