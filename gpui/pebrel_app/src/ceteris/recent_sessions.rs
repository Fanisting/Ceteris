//! The per window list of tabs the user worked in, newest first, and which
//! one the sidebar's back chip returns to. Port of the Electron
//! `src/shared/recent-sessions.ts` (ADR-049).
//!
//! Key design:
//! - One entry per tab, keyed by its first pane id (stable while tabs move).
//!   Selecting a tab again moves it to the front instead of adding a copy.
//! - The back target is the newest entry that is not on screen and still
//!   exists, so one click swaps back and a second click swaps again.
//! - With nothing selected (the new tab page) the target is the last tab.
//! - Quick tabs are the ones the user goes back and forth between: a tab joins
//!   when it is selected again while still in the list, so a tab passed
//!   through once never shows. Their order does not follow the clicks, so
//!   each keeps its place; only the least recently used one gives up its place
//!   when a fifth joins.
//!
//! Do not persist this list; it lives in the window's memory only. Do not
//! open or focus tabs here; the sidebar does that on click.

pub(crate) const RECENT_MAX: usize = 8;

/// How many quick tabs show at once.
pub(crate) const QUICK_MAX: usize = 4;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RecentTabs {
    /// Newest first.
    seen: Vec<u64>,
    /// Tabs gone back to, each in its own place.
    quick: Vec<u64>,
}

impl RecentTabs {
    /// Moves (or adds) `tab` to the front. Returns whether the list changed.
    pub(crate) fn remember(&mut self, tab: u64) -> bool {
        if self.seen.first() == Some(&tab) {
            return false;
        }
        let returned = self.seen.contains(&tab);
        self.seen.retain(|id| *id != tab);
        self.seen.insert(0, tab);
        self.seen.truncate(RECENT_MAX);
        // Not used for a whole list length: no longer part of the back and forth.
        self.quick.retain(|id| self.seen.contains(id));
        if returned && !self.quick.contains(&tab) {
            if self.quick.len() < QUICK_MAX {
                self.quick.push(tab);
            } else if let Some(oldest) = self.seen.iter().rev().find(|id| self.quick.contains(id))
                && let Some(place) = self.quick.iter_mut().find(|id| *id == oldest)
            {
                *place = tab;
            }
        }
        true
    }

    /// Drops closed tabs and tabs moved to another window.
    pub(crate) fn keep(&mut self, exists: impl Fn(u64) -> bool) {
        self.seen.retain(|id| exists(*id));
        self.quick.retain(|id| exists(*id));
    }

    /// The tabs for the quick back list, in place order. Empty below two: one
    /// alone has nothing to go back and forth with.
    pub(crate) fn quick_tabs(&self, exists: impl Fn(u64) -> bool) -> Vec<u64> {
        let tabs: Vec<u64> = self.quick.iter().copied().filter(|id| exists(*id)).collect();
        if tabs.len() < 2 { Vec::new() } else { tabs }
    }

    /// The tab the back chip goes to.
    pub(crate) fn back_target(
        &self,
        current: Option<u64>,
        exists: impl Fn(u64) -> bool,
    ) -> Option<u64> {
        self.seen.iter().copied().find(|id| Some(*id) != current && exists(*id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_swaps_between_the_last_two() {
        let mut recent = RecentTabs::default();
        recent.remember(1);
        recent.remember(2);
        assert_eq!(recent.back_target(Some(2), |_| true), Some(1));
        recent.remember(1);
        assert_eq!(recent.back_target(Some(1), |_| true), Some(2));
        assert!(!recent.remember(1), "selecting the front tab again changes nothing");
    }

    #[test]
    fn closed_tabs_are_skipped_and_the_new_tab_page_goes_to_the_last_tab() {
        let mut recent = RecentTabs::default();
        for id in [1, 2, 3] {
            recent.remember(id);
        }
        assert_eq!(recent.back_target(Some(3), |id| id != 2), Some(1));
        assert_eq!(recent.back_target(None, |_| true), Some(3));
        recent.keep(|id| id != 3);
        assert_eq!(recent.back_target(None, |_| true), Some(2));
        assert_eq!(RecentTabs::default().back_target(None, |_| true), None);
    }

    fn visit(tabs: &[u64]) -> RecentTabs {
        let mut recent = RecentTabs::default();
        for tab in tabs {
            recent.remember(*tab);
        }
        recent
    }

    #[test]
    fn quick_tabs_are_the_ones_gone_back_to_and_keep_their_place() {
        assert!(visit(&[1, 2, 3]).quick_tabs(|_| true).is_empty(), "passed through once");
        assert!(visit(&[1, 2, 1]).quick_tabs(|_| true).is_empty(), "one alone");
        // 9 was only passed through.
        assert_eq!(visit(&[1, 2, 3, 1, 9, 2, 3]).quick_tabs(|_| true), [1, 2, 3]);
        assert_eq!(visit(&[1, 2, 3, 1, 2, 3, 2, 1, 3, 1]).quick_tabs(|_| true), [1, 2, 3]);
    }

    #[test]
    fn a_fifth_quick_tab_takes_the_place_of_the_least_recently_used() {
        let recent = visit(&[1, 2, 3, 4, 5, 1, 2, 3, 4, 1, 5]);
        assert_eq!(recent.quick_tabs(|_| true), [1, 5, 3, 4]);
    }

    #[test]
    fn closed_and_long_unused_tabs_leave_the_quick_tabs() {
        let mut recent = visit(&[1, 2, 3, 1, 2, 3]);
        assert_eq!(recent.quick_tabs(|id| id != 2), [1, 3]);
        recent.keep(|id| id != 2);
        assert_eq!(recent.quick_tabs(|_| true), [1, 3]);
        for id in 10..20 {
            recent.remember(id);
        }
        assert!(recent.quick_tabs(|_| true).is_empty());
    }

    #[test]
    fn the_list_is_capped() {
        let mut recent = RecentTabs::default();
        for id in 0..20 {
            recent.remember(id);
        }
        assert_eq!(recent.seen.len(), RECENT_MAX);
        assert_eq!(recent.seen[0], 19);
    }
}
