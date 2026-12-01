//! Which step the coordinator tour (ADR-024) shows, and the prompts it pastes.
//! Ported from Electron `src/shared/coordinator-tour.ts` and
//! `coordinator-prompts.ts`.
//!
//! The tour follows what the user really did, so the step is derived from app
//! state on every render instead of being a counter clicked through:
//! - it opens by introducing three roles (Coordinator, Workers, Fintuner);
//! - making a coordinator comes next: open a tab, right-click it, tick
//!   Coordinator; each of these is detected;
//! - the intro, coordinator row, worker and start steps are acknowledged with
//!   Next, because reading them changes nothing in the app;
//! - the plugin step drops out once ceteris-tabs is installed, and for agents
//!   that cannot use tab control (or when the user says so);
//! - it ends by making a Fintuner the same way as the Coordinator.
//!
//! Pure: inputs in, step out. The GPUI bubble lives in
//! `gpui_shell/workspace/ceteris_tour.rs`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TourStep {
    Intro,
    OpenTab,
    RightClick,
    Tick,
    Row,
    Worker,
    Plugin,
    Start,
    FintunerOpen,
    FintunerRightClick,
    FintunerPick,
    Finish,
}

/// The steps in order, for the progress dots.
pub(crate) const STEPS: [TourStep; 12] = [
    TourStep::Intro,
    TourStep::OpenTab,
    TourStep::RightClick,
    TourStep::Tick,
    TourStep::Row,
    TourStep::Worker,
    TourStep::Plugin,
    TourStep::Start,
    TourStep::FintunerOpen,
    TourStep::FintunerRightClick,
    TourStep::FintunerPick,
    TourStep::Finish,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TourInput {
    pub(crate) intro_seen: bool,
    /// A running tab has the Coordinator role.
    pub(crate) has_coordinator: bool,
    /// The tab menu is open.
    pub(crate) menu_open: bool,
    /// The current folder shows at least one tab the user can right-click.
    pub(crate) has_folder_tab: bool,
    pub(crate) row_seen: bool,
    pub(crate) worker_seen: bool,
    /// The coordinator can use tab control (Claude Code or Codex) and the user
    /// did not opt out.
    pub(crate) control_supported: bool,
    /// ceteris-tabs is installed for the coordinator's agent; `None` while unknown.
    pub(crate) plugin_installed: Option<bool>,
    pub(crate) start_seen: bool,
    pub(crate) has_fintuner: bool,
    /// A tab opened since the Fintuner part began, ready to get the role.
    pub(crate) has_fintuner_candidate: bool,
}

pub(crate) fn tour_step(input: TourInput) -> TourStep {
    if !input.intro_seen {
        return TourStep::Intro;
    }
    if !input.has_coordinator {
        if input.menu_open {
            return TourStep::Tick;
        }
        return if input.has_folder_tab { TourStep::RightClick } else { TourStep::OpenTab };
    }
    if !input.row_seen {
        return TourStep::Row;
    }
    if !input.worker_seen {
        return TourStep::Worker;
    }
    if input.control_supported && input.plugin_installed != Some(true) {
        return TourStep::Plugin;
    }
    if !input.start_seen {
        return TourStep::Start;
    }
    if input.has_fintuner {
        return TourStep::Finish;
    }
    if input.menu_open {
        return TourStep::FintunerPick;
    }
    if input.has_fintuner_candidate { TourStep::FintunerRightClick } else { TourStep::FintunerOpen }
}

/// A prompt in both interface languages, each written for its reader.
pub(crate) struct LocalizedPrompt {
    pub(crate) zh: &'static str,
    pub(crate) en: &'static str,
}

/// A first job for the Coordinator, pasted (never sent) from the start step.
pub(crate) const COORDINATOR_JOB_PROMPT: LocalizedPrompt = LocalizedPrompt {
    zh: "在这个文件夹开两个新的 agent 标签:一个给最近改过的代码补测试,一个跑一遍测试并修掉失败的。盯着它们,两个都做完后把结果汇总给我。",
    en: "Open two new agent tabs in this folder: one adds tests for the code changed most recently, the other runs the tests and fixes what fails. Keep an eye on both and give me a summary when they are done.",
};

/// The Fintuner's brief, pasted (never sent) into a tab that gets the role
/// during the Fintuner part.
pub(crate) const FINTUNER_PROMPT: LocalizedPrompt = LocalizedPrompt {
    zh: "你是这个项目的 Fintuner。读这个文件夹最近的 agent 对话记录(Claude Code 在 ~/.claude/projects,Codex 在 ~/.codex/sessions,其他 agent 看它自己的历史目录),找出三类问题:哪里浪费了时间或 token;哪些步骤可以合并,或交给 Coordinator 自动做;哪些问题反复来问我,其实可以定成规则。给我一份按收益排序的改进清单,每条写清楚具体怎么改。",
    en: "You are this project's Fintuner. Read the recent agent chat history for this folder (Claude Code keeps it under ~/.claude/projects, Codex under ~/.codex/sessions, other agents in their own history folder) and look for three things: where time or tokens went to waste; which steps could be merged or handed to the Coordinator; and which questions keep coming back to me and could become rules. Give me a list of improvements ranked by payoff, each saying exactly what to change.",
};

#[cfg(test)]
mod tests {
    use super::*;

    fn seen() -> TourInput {
        TourInput {
            intro_seen: true,
            has_coordinator: true,
            row_seen: true,
            worker_seen: true,
            control_supported: true,
            plugin_installed: Some(true),
            start_seen: true,
            ..TourInput::default()
        }
    }

    #[test]
    fn opens_with_the_intro_then_follows_making_a_coordinator() {
        assert_eq!(tour_step(TourInput::default()), TourStep::Intro);
        let intro = TourInput { intro_seen: true, ..TourInput::default() };
        assert_eq!(tour_step(intro), TourStep::OpenTab);
        assert_eq!(tour_step(TourInput { has_folder_tab: true, ..intro }), TourStep::RightClick);
        assert_eq!(tour_step(TourInput { menu_open: true, ..intro }), TourStep::Tick);
        let made = TourInput { has_coordinator: true, ..intro };
        assert_eq!(tour_step(made), TourStep::Row);
        assert_eq!(tour_step(TourInput { row_seen: true, ..made }), TourStep::Worker);
    }

    #[test]
    fn plugin_step_drops_out_once_installed_or_unsupported() {
        let input = TourInput { plugin_installed: None, ..seen() };
        assert_eq!(tour_step(input), TourStep::Plugin);
        assert_eq!(
            tour_step(TourInput { plugin_installed: Some(false), ..seen() }),
            TourStep::Plugin
        );
        let other_agent = TourInput { control_supported: false, plugin_installed: None, ..seen() };
        assert_eq!(tour_step(TourInput { start_seen: false, ..other_agent }), TourStep::Start);
    }

    #[test]
    fn ends_by_making_a_fintuner_the_same_way() {
        assert_eq!(tour_step(seen()), TourStep::FintunerOpen);
        let candidate = TourInput { has_fintuner_candidate: true, ..seen() };
        assert_eq!(tour_step(candidate), TourStep::FintunerRightClick);
        assert_eq!(tour_step(TourInput { menu_open: true, ..candidate }), TourStep::FintunerPick);
        assert_eq!(tour_step(TourInput { has_fintuner: true, ..seen() }), TourStep::Finish);
    }
}
