//! The two built-in sidebar filters, Running and Needs you (ADR-023), mapped
//! onto Pebrel's per tab activity, which already folds hooks, screen
//! watching and shell prompt marks into one state.
//!
//! Key design:
//! - Running: an agent working or a shell command in flight (Pebrel's
//!   spinner states). Typing at a prompt does not count; the shell hook marks
//!   decide that upstream.
//! - Needs you: an agent at an approval or question, a program waiting for
//!   input, or a finished round you have not looked at yet. Pebrel shows the
//!   finish mark only on tabs you are not looking at and clears it when you
//!   open the tab, which is the Electron "unseen done" rule.
//! - A failed pane (process gone) belongs to neither filter, like an exited
//!   Electron session.
//!
//! Do not read terminal state here; the caller passes the resting activity.

use crate::gpui_shell::terminal::view::SidebarActivity;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum StatusFilter {
    Running,
    NeedsYou,
}

/// Which filter a tab falls under, from the activity its row shows.
pub(crate) fn status_of(activity: SidebarActivity, active: bool) -> Option<StatusFilter> {
    match activity {
        SidebarActivity::Running | SidebarActivity::Paused => Some(StatusFilter::Running),
        SidebarActivity::Attention | SidebarActivity::WaitingInput => Some(StatusFilter::NeedsYou),
        SidebarActivity::Done | SidebarActivity::Completed => Some(StatusFilter::NeedsYou),
        SidebarActivity::CommandFailed if !active => Some(StatusFilter::NeedsYou),
        SidebarActivity::CommandFailed | SidebarActivity::Failed | SidebarActivity::Idle => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn working_tabs_are_running() {
        assert_eq!(status_of(SidebarActivity::Running, false), Some(StatusFilter::Running));
        assert_eq!(status_of(SidebarActivity::Paused, true), Some(StatusFilter::Running));
    }

    #[test]
    fn blocked_and_unseen_finishes_need_you() {
        for activity in [
            SidebarActivity::Attention,
            SidebarActivity::WaitingInput,
            SidebarActivity::Done,
            SidebarActivity::Completed,
        ] {
            assert_eq!(status_of(activity, false), Some(StatusFilter::NeedsYou), "{activity:?}");
        }
        assert_eq!(status_of(SidebarActivity::CommandFailed, false), Some(StatusFilter::NeedsYou));
        assert_eq!(status_of(SidebarActivity::CommandFailed, true), None, "you are looking at it");
    }

    #[test]
    fn idle_and_dead_tabs_match_no_filter() {
        assert_eq!(status_of(SidebarActivity::Idle, false), None);
        assert_eq!(status_of(SidebarActivity::Failed, false), None);
    }
}
