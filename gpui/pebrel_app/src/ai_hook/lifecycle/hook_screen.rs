//! Ceteris (ADR-063): two narrow screen duties under full Claude Code hooks.
//!
//! With lifecycle hooks Pebrel never consults the screen. Claude Code sends no
//! hook for two transitions, so the Electron build let the screen close them:
//! 1. a hook `Blocked` ends once the screen has shown the prompt and then two
//!    reads in a row no longer show it (the user answered in the terminal and
//!    the next hook may be minutes away);
//! 2. a hook `Working` ends when two reads in a row show the agent idle at its
//!    input: Esc interrupts a turn and Claude Code sends no Stop for that.
//!
//! Anything else stays with the hooks. A new hook (a newer activity instant)
//! or a status change resets the counters, so half-way evidence from before
//! the hook never completes after it.
//!
//! Do not widen this to other agents without recorded screens for them.

use crate::ai_agents::{AgentStatus, AgentStatusSource, Detection};

use super::{AgentActivity, HookCoverage};

/// Reads in a row a correction needs.
const CONFIRM_READS: u8 = 2;

#[derive(Debug, Clone, Default)]
pub(crate) struct HookScreenCheck {
    /// The status and hook instant the counters belong to.
    watched: Option<(AgentStatus, Option<std::time::Instant>)>,
    prompt_seen: bool,
    misses: u8,
}

impl AgentActivity {
    /// Whether [`Self::observe_screen_under_hooks`] wants a screen read now.
    pub fn wants_hook_screen(&self) -> bool {
        self.coverage == HookCoverage::Lifecycle
            && self.native_title.is_none()
            && self.source == AgentStatusSource::Hook
            && matches!(self.status, AgentStatus::Working | AgentStatus::Blocked)
            && self.owner.as_ref().is_some_and(|owner| owner.source == "claude")
    }

    /// Folds one screen read of a hook-owned Claude Code turn. Returns whether
    /// the status changed.
    pub fn observe_screen_under_hooks(&mut self, detection: Option<&Detection>) -> bool {
        if !self.wants_hook_screen() {
            self.hook_screen = HookScreenCheck::default();
            return false;
        }
        let key = (self.status, self.last_activity_at);
        if self.hook_screen.watched != Some(key) {
            self.hook_screen = HookScreenCheck { watched: Some(key), ..Default::default() };
        }
        let detected = detection.map(|detection| detection.status);
        let check = &mut self.hook_screen;
        let (next, rule) = match self.status {
            AgentStatus::Blocked => {
                if detected == Some(AgentStatus::Blocked) {
                    check.prompt_seen = true;
                    check.misses = 0;
                    return false;
                }
                if !check.prompt_seen {
                    return false;
                }
                check.misses += 1;
                if check.misses < CONFIRM_READS {
                    return false;
                }
                (AgentStatus::Working, "ceteris.hook_blocked.answered")
            },
            AgentStatus::Working => {
                if detected != Some(AgentStatus::Idle) {
                    check.misses = 0;
                    return false;
                }
                check.misses += 1;
                if check.misses < CONFIRM_READS {
                    return false;
                }
                (AgentStatus::Done, "ceteris.hook_working.interrupted")
            },
            _ => unreachable!("wants_hook_screen admits only working and blocked"),
        };
        self.status = next;
        // The hook still owns the session; the next hook replaces this rule.
        self.rule = Some(rule.to_owned());
        self.attention_kind = super::AttentionKind::Unknown;
        self.hook_screen = HookScreenCheck::default();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_agents::AgentKind;

    fn hook_owned(status: AgentStatus) -> AgentActivity {
        AgentActivity {
            status,
            source: AgentStatusSource::Hook,
            coverage: HookCoverage::Lifecycle,
            owner: Some(super::super::Owner {
                source: "claude".into(),
                session: Some("s1".into()),
                pid: None,
                remote_process: None,
                bridge_instance: None,
                antigravity_lease: None,
            }),
            last_activity_at: Some(std::time::Instant::now()),
            ..Default::default()
        }
    }

    fn seen(status: AgentStatus) -> Option<Detection> {
        Some(Detection { agent: AgentKind::Claude, status, rule_id: "test".into() })
    }

    #[test]
    fn esc_interrupt_ends_a_hook_turn_after_two_idle_reads() {
        let mut activity = hook_owned(AgentStatus::Working);
        assert!(!activity.observe_screen_under_hooks(seen(AgentStatus::Idle).as_ref()));
        assert!(activity.observe_screen_under_hooks(seen(AgentStatus::Idle).as_ref()));
        assert_eq!(activity.status(), AgentStatus::Done);
        assert_eq!(activity.rule(), Some("ceteris.hook_working.interrupted"));
    }

    #[test]
    fn one_idle_frame_between_working_frames_is_not_an_interrupt() {
        let mut activity = hook_owned(AgentStatus::Working);
        for detected in [AgentStatus::Idle, AgentStatus::Working, AgentStatus::Idle] {
            assert!(!activity.observe_screen_under_hooks(seen(detected).as_ref()));
        }
        assert!(!activity.observe_screen_under_hooks(None), "an unknown frame resets too");
        assert_eq!(activity.status(), AgentStatus::Working);
    }

    #[test]
    fn hook_blocked_ends_only_after_the_prompt_was_seen_and_then_gone_twice() {
        let mut activity = hook_owned(AgentStatus::Blocked);
        // The prompt is not drawn yet: absence proves nothing.
        assert!(!activity.observe_screen_under_hooks(None));
        assert!(!activity.observe_screen_under_hooks(None));
        assert!(!activity.observe_screen_under_hooks(seen(AgentStatus::Blocked).as_ref()));
        assert!(!activity.observe_screen_under_hooks(seen(AgentStatus::Working).as_ref()));
        assert!(activity.observe_screen_under_hooks(None));
        assert_eq!(activity.status(), AgentStatus::Working);
        assert_eq!(activity.attention_kind(), None);
    }

    #[test]
    fn a_newer_hook_resets_half_way_evidence() {
        let mut activity = hook_owned(AgentStatus::Working);
        assert!(!activity.observe_screen_under_hooks(seen(AgentStatus::Idle).as_ref()));
        activity.last_activity_at =
            Some(std::time::Instant::now() + std::time::Duration::from_millis(5));
        assert!(!activity.observe_screen_under_hooks(seen(AgentStatus::Idle).as_ref()));
        assert_eq!(activity.status(), AgentStatus::Working);
    }

    #[test]
    fn other_agents_and_partial_hooks_keep_pebrel_rules() {
        let mut codex = hook_owned(AgentStatus::Working);
        codex.owner.as_mut().unwrap().source = "codex".into();
        assert!(!codex.wants_hook_screen());
        let mut screen_owned = hook_owned(AgentStatus::Working);
        screen_owned.source = AgentStatusSource::Screen;
        assert!(!screen_owned.wants_hook_screen());
        let mut turns_only = hook_owned(AgentStatus::Working);
        turns_only.coverage = HookCoverage::Turns;
        assert!(!turns_only.wants_hook_screen());
        assert!(!hook_owned(AgentStatus::Done).wants_hook_screen());
    }
}
