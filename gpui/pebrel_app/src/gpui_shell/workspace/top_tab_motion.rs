//! Ceteris Silk motion of the top tab strip (`gpui_shell/motion.rs`): a new
//! tab grows and fades in, a closed tab fades and shrinks out while its
//! neighbours slide into the gap, and tabs making way during a drag glide both
//! ways.
//!
//! The strip shares its room among the tabs by count (`top_tabs::tab_width`).
//! While a tab enters or leaves it counts as a fraction, so the other tabs
//! resize smoothly instead of jumping.
//!
//! Hooks: `insert_new_tab` stamps `TabMeta::born`; `finish_close_tab` records a
//! [`LeavingTab`]; `render_top_tab_strip` reads both. Restored and moved tabs
//! carry no birth time and appear in place. Reduced motion and the "instant"
//! tab motion setting skip all of it.

use std::time::{Duration, Instant};

use gpui::{App, SharedString, Window};

use crate::gpui_shell::motion::{ENTER, EXIT, Glide, silk, silk_exit};

/// The tab that was just closed, kept only to draw it shrinking away.
#[derive(Debug, Clone)]
pub(super) struct LeavingTab {
    pub(super) ix: usize,
    pub(super) title: SharedString,
    /// Its folder, so it only shrinks away in that folder's strip.
    pub(super) folder: Option<String>,
    since: Instant,
}

impl LeavingTab {
    pub(super) fn new(ix: usize, title: String, folder: Option<String>) -> Self {
        Self { ix, title: title.into(), folder, since: Instant::now() }
    }

    /// How much of the tab is still there: 1 as it closes, 0 once gone.
    pub(super) fn share(&self, now: Instant) -> f32 {
        1.0 - silk_exit(progress(self.since, now, EXIT))
    }

    pub(super) fn gone(&self, now: Instant) -> bool {
        progress(self.since, now, EXIT) >= 1.0
    }
}

/// How far a tab has arrived: 0 the moment it opened, 1 once in place. Tabs
/// without a birth time are always in place.
pub(super) fn arrival(born: Option<Instant>, now: Instant) -> f32 {
    born.map_or(1.0, |born| silk(progress(born, now, ENTER)))
}

/// How far the active tab's marker still is from place `active` in the strip,
/// in tabs, as it slides there from the tab chosen before. When a tab opens or
/// closes, moves or another folder's tabs come in (`keys` changes) the tabs
/// themselves move, so the marker goes along at once.
pub(super) fn marker_slide(
    active: usize,
    keys: &[u64],
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    let now = cx.background_executor().now();
    let instant = cx.reduce_motion() || crate::gpui_shell::config::tab_reveal_instant(cx);
    let target = active as f32;
    let state =
        window.use_keyed_state("top-tab-marker", cx, |_, _| (Glide::at(target, now), keys.to_vec()));
    let (value, moving) = state.update(cx, |(glide, tabs), _| {
        if instant || tabs != keys {
            glide.snap(target);
            *tabs = keys.to_vec();
        } else {
            glide.aim(target, ENTER, now);
        }
        (glide.value(now), !glide.settled(now))
    });
    if moving {
        window.request_animation_frame();
    }
    value - target
}

fn progress(since: Instant, now: Instant, duration: Duration) -> f32 {
    (now.saturating_duration_since(since).as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_tab_arrives_over_the_enter_time_and_old_tabs_are_in_place() {
        let born = Instant::now();
        assert_eq!(arrival(Some(born), born), 0.0);
        let mid = arrival(Some(born), born + ENTER / 2);
        assert!(mid > 0.5 && mid < 1.0, "Silk is past half way at half time: {mid}");
        assert_eq!(arrival(Some(born), born + ENTER), 1.0);
        assert_eq!(arrival(None, born), 1.0);
    }

    #[test]
    fn a_closed_tab_shrinks_away_over_the_exit_time() {
        let leaving = LeavingTab::new(2, "pwsh".into(), None);
        let start = leaving.since;
        assert_eq!(leaving.share(start), 1.0);
        let mid = leaving.share(start + EXIT / 2);
        assert!(mid > 0.0 && mid < 1.0);
        assert!(!leaving.gone(start + EXIT / 2));
        assert_eq!(leaving.share(start + EXIT), 0.0);
        assert!(leaving.gone(start + EXIT));
    }
}
