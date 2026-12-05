//! Which host panes deserve a notification on the client (`link-notify-local`,
//! ADR-048): an agent pane that was working and now is finished, or now waits
//! for the user. The client follows its own notification switch; the host's
//! own notifications fire on the host as before.
//!
//! The host's state is the one its hooks and screen rules settled on
//! (`RuntimeTaskState`); the client only compares two tab lists.

use crate::runtime_api::RuntimeTaskState;

use super::message::LinkTab;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoticeKind {
    Done,
    NeedsYou,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Notice {
    pub pane: u64,
    pub kind: NoticeKind,
    pub title: String,
    pub agent: String,
}

fn working(state: RuntimeTaskState) -> bool {
    matches!(state, RuntimeTaskState::Running)
}

/// Notices for the change from `before` to `after`. A pane seen for the first
/// time never notifies: a fresh connection must not replay old finishes.
pub(crate) fn notices(before: &[LinkTab], after: &[LinkTab]) -> Vec<Notice> {
    let old = |id: u64| before.iter().flat_map(|tab| &tab.panes).find(|pane| pane.id == id);
    let mut out = Vec::new();
    for tab in after {
        for pane in &tab.panes {
            let (Some(agent), Some(previous)) = (pane.agent.as_ref(), old(pane.id)) else { continue };
            if previous.state_seq == pane.state_seq || !working(previous.state) {
                continue;
            }
            let kind = match pane.state {
                RuntimeTaskState::Finished | RuntimeTaskState::Idle => NoticeKind::Done,
                RuntimeTaskState::Attention | RuntimeTaskState::WaitingInput => NoticeKind::NeedsYou,
                RuntimeTaskState::Running | RuntimeTaskState::Failed => continue,
            };
            let title = if tab.title.is_empty() { pane.title.clone() } else { tab.title.clone() };
            out.push(Notice { pane: pane.id, kind, title, agent: agent.clone() });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ceteris::link::message::LinkPane;

    fn tab(state: RuntimeTaskState, seq: u64, agent: Option<&str>) -> LinkTab {
        LinkTab {
            id: "w1:t".into(),
            title: "fix tests".into(),
            active: false,
            layout: None,
            panes: vec![LinkPane {
                id: 4,
                title: "claude".into(),
                cwd: String::new(),
                program: None,
                agent: agent.map(str::to_owned),
                state,
                state_seq: seq,
                streamable: true,
            }],
            window: 1,
        }
    }

    #[test]
    fn a_finished_turn_notifies_once() {
        let before = [tab(RuntimeTaskState::Running, 1, Some("claude"))];
        let after = [tab(RuntimeTaskState::Finished, 2, Some("claude"))];
        let found = notices(&before, &after);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, NoticeKind::Done);
        assert_eq!(found[0].title, "fix tests");
        assert!(notices(&after, &after).is_empty());
    }

    #[test]
    fn waiting_for_the_user_is_its_own_kind() {
        let before = [tab(RuntimeTaskState::Running, 1, Some("codex"))];
        let after = [tab(RuntimeTaskState::Attention, 2, Some("codex"))];
        assert_eq!(notices(&before, &after)[0].kind, NoticeKind::NeedsYou);
    }

    #[test]
    fn shells_new_panes_and_idle_starts_stay_quiet() {
        let shell_before = [tab(RuntimeTaskState::Running, 1, None)];
        let shell_after = [tab(RuntimeTaskState::Finished, 2, None)];
        assert!(notices(&shell_before, &shell_after).is_empty());
        assert!(notices(&[], &[tab(RuntimeTaskState::Finished, 2, Some("claude"))]).is_empty());
        let idle = [tab(RuntimeTaskState::Idle, 1, Some("claude"))];
        let finished = [tab(RuntimeTaskState::Finished, 2, Some("claude"))];
        assert!(notices(&idle, &finished).is_empty());
    }
}
