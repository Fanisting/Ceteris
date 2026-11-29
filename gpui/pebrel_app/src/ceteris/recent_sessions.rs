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
//!
//! Do not persist this list; it lives in the window's memory only. Do not
//! open or focus tabs here; the sidebar does that on click.

pub(crate) const RECENT_MAX: usize = 8;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RecentTabs(Vec<u64>);

impl RecentTabs {
    /// Moves (or adds) `tab` to the front. Returns whether the list changed.
    pub(crate) fn remember(&mut self, tab: u64) -> bool {
        if self.0.first() == Some(&tab) {
            return false;
        }
        self.0.retain(|id| *id != tab);
        self.0.insert(0, tab);
        self.0.truncate(RECENT_MAX);
        true
    }

    pub(crate) fn forget(&mut self, tab: u64) {
        self.0.retain(|id| *id != tab);
    }

    /// The tab the back chip goes to.
    pub(crate) fn back_target(
        &self,
        current: Option<u64>,
        exists: impl Fn(u64) -> bool,
    ) -> Option<u64> {
        self.0.iter().copied().find(|id| Some(*id) != current && exists(*id))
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
        recent.forget(3);
        assert_eq!(recent.back_target(None, |_| true), Some(2));
        assert_eq!(RecentTabs::default().back_target(None, |_| true), None);
    }

    #[test]
    fn the_list_is_capped() {
        let mut recent = RecentTabs::default();
        for id in 0..20 {
            recent.remember(id);
        }
        assert_eq!(recent.0.len(), RECENT_MAX);
        assert_eq!(recent.0[0], 19);
    }
}
