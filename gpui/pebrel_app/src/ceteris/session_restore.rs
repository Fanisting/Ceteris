//! Ceteris rules applied to Pebrel's `session.json` before a cold restore
//! (ADR-039, features/reopen-tabs-at-launch.md).
//!
//! Pebrel already reopens every tab, split and agent conversation at launch.
//! Ceteris differs on two points, both applied here in one pure pass:
//! 1. At most 60 tabs come back, so a runaway snapshot cannot start hundreds
//!    of shells at once.
//! 2. An agent pane without a known conversation id is resumed with
//!    `--continue` (latest conversation of that folder) only when it was the
//!    only pane of that agent in that folder. With two Claude panes in one
//!    folder both would reopen the same conversation, so Ceteris never
//!    guesses: those panes reopen as shells in their folder.
//!
//! 3. Custom command, SSH, serial and Admin Shell tabs do not reopen on their
//!    own: [`take_shelved`] moves them to the shelf (reason `restore`), so a
//!    password prompt or a UAC dialog never appears at launch.
//!
//! Do not touch panes with an id or session file here; their resume is exact.

use std::collections::HashMap;

use crate::session::{LaunchSession, LayoutSession, Session, TabSession};

/// Most tabs a cold restore reopens (Electron `restore.json` cap).
pub(crate) const MAX_RESTORED_TABS: usize = 60;

/// Apply the Ceteris restore rules in place.
pub(crate) fn apply(session: &mut Session) {
    if session.tabs.len() > MAX_RESTORED_TABS {
        log::warn!(
            "ceteris session restore: snapshot has {} tabs, reopening the first {MAX_RESTORED_TABS}",
            session.tabs.len()
        );
        session.tabs.truncate(MAX_RESTORED_TABS);
        session.active_tab = session.active_tab.min(MAX_RESTORED_TABS - 1);
    }

    let mut guesses: HashMap<(String, String), usize> = HashMap::new();
    for tab in &session.tabs {
        if let Some(layout) = &tab.layout {
            for leaf in layout.leaves() {
                if let Some(key) = guess_key(leaf) {
                    *guesses.entry(key).or_default() += 1;
                }
            }
        }
    }
    for tab in &mut session.tabs {
        if let Some(layout) = &mut tab.layout {
            drop_shared_guesses(layout, &guesses);
        }
    }
}

/// Launches that wait in the shelf instead of reopening at launch: a direct
/// command (custom templates, Admin Shell), SSH and serial.
fn waits_in_shelf(launch: Option<&LaunchSession>) -> bool {
    matches!(
        launch,
        Some(LaunchSession::Command { .. } | LaunchSession::Ssh { .. } | LaunchSession::Serial { .. })
    )
}

fn tab_waits_in_shelf(tab: &TabSession) -> bool {
    waits_in_shelf(tab.launch.as_ref())
        || tab.layout.as_ref().is_some_and(|layout| {
            layout.leaves().into_iter().any(|leaf| match leaf {
                LayoutSession::Pane { launch, .. } => waits_in_shelf(launch.as_ref()),
                LayoutSession::Split { .. } => false,
            })
        })
}

/// Remove the tabs that wait in the shelf and return them, keeping the
/// active tab pointing at the same tab when it stays.
pub(crate) fn take_shelved(session: &mut Session) -> Vec<TabSession> {
    let active = session.active_tab;
    let mut kept = Vec::new();
    let mut shelved = Vec::new();
    let mut new_active = 0;
    for (ix, tab) in std::mem::take(&mut session.tabs).into_iter().enumerate() {
        if tab_waits_in_shelf(&tab) {
            shelved.push(tab);
        } else {
            if ix <= active {
                new_active = kept.len();
            }
            kept.push(tab);
        }
    }
    session.tabs = kept;
    session.active_tab = new_active.min(session.tabs.len().saturating_sub(1));
    shelved
}

/// `(agent, folder)` of a pane whose resume would be a `--continue` guess.
fn guess_key(leaf: &LayoutSession) -> Option<(String, String)> {
    let LayoutSession::Pane { cwd, agent: Some(agent), .. } = leaf else { return None };
    if agent.session_id.is_some() || agent.session_file.is_some() {
        return None;
    }
    Some((agent.source.to_ascii_lowercase(), normalize_folder(cwd)))
}

/// Windows folders compare case-insensitively and ignore a trailing slash.
fn normalize_folder(cwd: &str) -> String {
    cwd.trim_end_matches(['\\', '/']).replace('/', "\\").to_lowercase()
}

fn drop_shared_guesses(node: &mut LayoutSession, guesses: &HashMap<(String, String), usize>) {
    match node {
        LayoutSession::Split { first, second, .. } => {
            drop_shared_guesses(first, guesses);
            drop_shared_guesses(second, guesses);
        },
        LayoutSession::Pane { .. } => {
            let Some(key) = guess_key(node) else { return };
            if guesses.get(&key).copied().unwrap_or(0) > 1 {
                log::info!(
                    "ceteris session restore: {} panes of {} in {} have no conversation id, reopening as shells",
                    guesses[&key],
                    key.0,
                    key.1
                );
                if let LayoutSession::Pane { agent, .. } = node {
                    *agent = None;
                }
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{AgentSession, SplitAxis, TabSession};

    fn pane(cwd: &str, agent: Option<(&str, Option<&str>)>) -> LayoutSession {
        LayoutSession::Pane {
            cwd: cwd.to_owned(),
            custom_name: None,
            agent: agent.map(|(source, id)| AgentSession {
                source: source.to_owned(),
                session_id: id.map(str::to_owned),
                session_file: None,
            }),
            launch: None,
        }
    }

    fn tab(layout: LayoutSession) -> TabSession {
        TabSession {
            cwd: layout.first_cwd().to_owned(),
            custom_name: None,
            color: None,
            launch: None,
            layout: Some(layout),
            active_pane: 0,
            ceteris: None,
        }
    }

    fn agents(session: &Session) -> Vec<Option<AgentSession>> {
        session
            .tabs
            .iter()
            .flat_map(|tab| tab.layout.as_ref().unwrap().leaves())
            .map(|leaf| match leaf {
                LayoutSession::Pane { agent, .. } => agent.clone(),
                LayoutSession::Split { .. } => unreachable!(),
            })
            .collect()
    }

    #[test]
    fn keeps_a_single_guess_per_folder() {
        let mut session = Session::new(0, vec![tab(pane(r"C:\work", Some(("claude", None))))]);
        apply(&mut session);
        assert!(agents(&session)[0].is_some());
    }

    #[test]
    fn drops_guesses_shared_by_two_panes_of_one_folder() {
        let split = LayoutSession::Split {
            axis: SplitAxis::LeftRight,
            ratio_permille: 500,
            first: Box::new(pane(r"C:\work", Some(("claude", None)))),
            second: Box::new(pane(r"c:\Work\", Some(("Claude", None)))),
        };
        let mut session =
            Session::new(0, vec![tab(split), tab(pane(r"C:\other", Some(("claude", None))))]);
        apply(&mut session);
        let agents = agents(&session);
        assert!(agents[0].is_none());
        assert!(agents[1].is_none());
        assert!(agents[2].is_some(), "a guess in another folder stays");
    }

    #[test]
    fn exact_ids_are_never_dropped() {
        let mut session = Session::new(
            0,
            vec![
                tab(pane(r"C:\work", Some(("claude", Some("a"))))),
                tab(pane(r"C:\work", Some(("claude", Some("b"))))),
                tab(pane(r"C:\work", Some(("codex", None)))),
            ],
        );
        apply(&mut session);
        assert!(agents(&session).iter().all(Option::is_some));
    }

    #[test]
    fn caps_tabs_and_clamps_the_active_tab() {
        let tabs = (0..75).map(|i| tab(pane(&format!(r"C:\t{i}"), None))).collect();
        let mut session = Session::new(70, tabs);
        apply(&mut session);
        assert_eq!(session.tabs.len(), MAX_RESTORED_TABS);
        assert_eq!(session.active_tab, MAX_RESTORED_TABS - 1);
    }

    #[test]
    fn command_ssh_and_serial_tabs_go_to_the_shelf() {
        let mut ssh = tab(pane(r"C:", None));
        ssh.launch = Some(LaunchSession::Ssh { host: "box".into() });
        let mut custom = tab(pane(r"C:", None));
        custom.launch = Some(LaunchSession::Command {
            name: "x".into(),
            program: "x.exe".into(),
            args: vec![],
        });
        let shell = tab(pane(r"C:\c", Some(("claude", Some("id")))));
        let mut session = Session::new(2, vec![ssh, custom, shell]);
        let shelved = take_shelved(&mut session);
        assert_eq!(shelved.len(), 2);
        assert_eq!(session.tabs.len(), 1);
        assert_eq!(session.tabs[0].cwd, r"C:\c");
        assert_eq!(session.active_tab, 0);
    }

    #[test]
    fn empty_snapshot_is_unchanged() {
        let mut session = Session::new(0, Vec::new());
        apply(&mut session);
        assert!(session.tabs.is_empty());
    }
}
