//! Pure rules of the main agent (ADR-042, Electron `src/shared/main-agent.ts`):
//! which agent the first start card preselects, and quick launch with the
//! main agent in front.
//!
//! Key design:
//! - The card preselects the agent opened most often (template usage
//!   counts), else the first installed one in display order.
//! - Choosing a main agent moves it to the front of quick launch, because the
//!   coordinator tour and the remote setup guide start from the first agent
//!   there. When the list is full, the last agent makes room; shells the user
//!   put there stay.
//!
//! Do not write settings here; the card and the new tab page persist.

use crate::ceteris::templates::{ADMIN_SHELL_ID, SHELL_ID};

/// Whether a template runs an agent rather than a plain shell.
pub(crate) fn is_agent(id: &str) -> bool {
    id != SHELL_ID && id != ADMIN_SHELL_ID
}

/// Index in `agents` the card preselects: the most opened (by `count`),
/// else the first. `None` when there are no agents.
pub(crate) fn preselect(agents: &[&str], count: impl Fn(&str) -> u32) -> Option<usize> {
    let mut best: Option<(usize, u32)> = None;
    for (index, id) in agents.iter().enumerate() {
        let n = count(id);
        if n > 0 && best.is_none_or(|(_, top)| n > top) {
            best = Some((index, n));
        }
    }
    best.map(|(index, _)| index).or((!agents.is_empty()).then_some(0))
}

/// `items` with `main` first, holding at most `max` entries.
pub(crate) fn quick_launch_with_main(items: &[String], main: &str, max: usize) -> Vec<String> {
    let mut rest: Vec<String> = items.iter().filter(|id| *id != main).cloned().collect();
    if rest.len() >= max {
        let drop = rest.iter().rposition(|id| is_agent(id)).unwrap_or(rest.len() - 1);
        rest.remove(drop);
    }
    let mut out = vec![main.to_owned()];
    out.extend(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn the_most_opened_agent_is_preselected() {
        let agents = ["claude-code", "codex", "gemini-cli"];
        let count = |id: &str| match id {
            "codex" => 5,
            "gemini-cli" => 5,
            _ => 1,
        };
        assert_eq!(preselect(&agents, count), Some(1), "first of the tied leaders");
        assert_eq!(preselect(&agents, |_| 0), Some(0), "never opened: first installed");
        assert_eq!(preselect(&[], |_| 3), None);
    }

    #[test]
    fn main_agent_moves_to_the_front_of_quick_launch() {
        let list = ids(&["claude-code", "codex", "shell"]);
        assert_eq!(
            quick_launch_with_main(&list, "codex", 8),
            ids(&["codex", "claude-code", "shell"])
        );
        assert_eq!(
            quick_launch_with_main(&list, "pi", 8),
            ids(&["pi", "claude-code", "codex", "shell"])
        );
        let full = ids(&["a", "b", "shell"]);
        assert_eq!(
            quick_launch_with_main(&full, "pi", 3),
            ids(&["pi", "a", "shell"]),
            "last agent goes"
        );
        let shells = ids(&["shell", "admin-shell"]);
        assert_eq!(quick_launch_with_main(&shells, "pi", 2), ids(&["pi", "shell"]));
    }
}
