//! Ceteris per tab state kept in the session snapshot (`session::TabSession::ceteris`):
//! each pane's role and done bell, and the tab name from before its first role. Saved
//! with every snapshot, so session restore and the tab shelf both bring them back
//! (Electron `restore.json` `role`, `notifyOnDone`).
//!
//! Panes are listed in the tab's split tree leaf order, the order restore rebuilds them.
//! Only state that differs from a fresh tab is written: a plain tab stays `None`, so old
//! readers and plain snapshots see no change.
//!
//! Do not apply the state here; `gpui_shell/workspace/tab_role.rs` owns that.

use serde::{Deserialize, Serialize};

use crate::tab_control::Role;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CeterisPaneState {
    /// "coordinator" or "fintuner"; absent for a Worker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bell: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CeterisTabState {
    #[serde(default)]
    pub panes: Vec<CeterisPaneState>,
    /// The tab's own name before its first role; absent when the tab never had a role.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_prior_name: Option<PriorName>,
}

/// A wrapper so "had an automatic name" (`name: None`) survives JSON, where a bare
/// `Option<Option<String>>` would read `null` back as "never had a role".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriorName {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

pub(crate) fn role_id(role: Role) -> Option<&'static str> {
    match role {
        Role::Worker => None,
        Role::Coordinator => Some("coordinator"),
        Role::Fintuner => Some("fintuner"),
    }
}

/// Unknown ids (a newer build's role) restore as Worker, with a log line.
pub(crate) fn parse_role(id: Option<&str>) -> Role {
    match id {
        None => Role::Worker,
        Some("coordinator") => Role::Coordinator,
        Some("fintuner") => Role::Fintuner,
        Some(other) => {
            log::warn!("ceteris tab state: unknown role {other:?} restored as Worker");
            Role::Worker
        },
    }
}

impl CeterisTabState {
    /// `None` when nothing differs from a fresh tab.
    pub(crate) fn non_empty(self) -> Option<Self> {
        let plain = self.role_prior_name.is_none()
            && self.panes.iter().all(|pane| pane.role.is_none() && !pane.bell);
        (!plain).then_some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_tabs_write_nothing_and_roles_round_trip() {
        let plain = CeterisTabState { panes: vec![Default::default(); 2], role_prior_name: None };
        assert_eq!(plain.non_empty(), None);
        let state = CeterisTabState {
            panes: vec![
                CeterisPaneState {
                    role: role_id(Role::Coordinator).map(str::to_owned),
                    bell: true,
                },
                CeterisPaneState::default(),
            ],
            role_prior_name: Some(PriorName { name: None }),
        };
        let json = serde_json::to_string(&state).unwrap();
        assert_eq!(
            json,
            r#"{"panes":[{"role":"coordinator","bell":true},{}],"role_prior_name":{}}"#
        );
        let back: CeterisTabState = serde_json::from_str(&json).unwrap();
        assert_eq!(back, state, "an automatic prior name survives the round trip");
        for role in Role::ALL {
            assert_eq!(parse_role(role_id(role)), role);
        }
        assert_eq!(parse_role(Some("captain")), Role::Worker);
    }
}
