//! The coordinator tour (ADR-024, feat/coordinator-tour) as a GPUI bubble over
//! the real window. Steps come from `crate::ceteris::coordinator_tour`.
//!
//! Key design (Electron `CoordinatorTour.tsx`):
//! - It points at the real UI and the user does the real thing: right-click a
//!   tab, Role, Coordinator. The step follows what happened, read from the
//!   workspace on every render. The bubble never blocks the window: it is a
//!   small card in the corner, not a modal.
//! - Prompts are pasted, never sent: "Paste an example" types a first job into
//!   the Coordinator, and a tab that becomes the Fintuner during the last part
//!   gets the brief once. The user reads it and presses Enter.
//! - It opens when the user ticks Coordinator and continues from the
//!   coordinator row. It no longer opens by itself on the first launch (user
//!   decision 2026-12-06: the user name card is the only first start card).
//!   Done and "Don't show again" write `ceteris_coordinator_tour_seen`; Later
//!   only closes it in this window.
//!
//! Hooks: `workspace/render.rs` draws [`NebulaWorkspace::render_ceteris_tour`];
//! `tab_role.rs::set_tab_role` calls [`NebulaWorkspace::ceteris_tour_role_set`].
//!
//! The Fintuner steps carry "Set it up for me" (`profile::set_up_fintuner`),
//! the one action the tour takes for the user.
//!
//! Not ported: the animated cursor and the spotlight; the bubble names the
//! target instead. Do not click or press Enter for the user here.

use std::collections::{HashMap, HashSet};

use gpui::{
    AnyElement, App, Context, EntityId, Global, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Styled as _, div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};

use super::NebulaWorkspace;
use crate::ceteris::coordinator_tour::{
    COORDINATOR_JOB_PROMPT, FINTUNER_PROMPT, STEPS, TourInput, TourStep, tour_step,
};
use crate::i18n::Message;
use crate::tab_control::Role;

#[derive(Default)]
struct TourState {
    intro_seen: bool,
    row_seen: bool,
    worker_seen: bool,
    start_seen: bool,
    /// "Not using Claude Code": the plugin step drops out.
    opted_out: bool,
    /// The user went past the plugin step without an install being found.
    plugin_skipped: bool,
    /// Tab count when the Fintuner part began; more tabs mean a candidate.
    fintuner_baseline: Option<usize>,
    briefed: HashSet<u64>,
}

#[derive(Default)]
struct Tours(HashMap<EntityId, TourState>);
impl Global for Tours {}

fn texts(step: TourStep) -> (Message, Message) {
    match step {
        TourStep::Intro => (Message::CeterisTourIntroTitle, Message::CeterisTourIntroBody),
        TourStep::OpenTab => (Message::CeterisTourOpenTabTitle, Message::CeterisTourOpenTabBody),
        TourStep::RightClick => {
            (Message::CeterisTourRightClickTitle, Message::CeterisTourRightClickBody)
        },
        TourStep::Tick => (Message::CeterisTourTickTitle, Message::CeterisTourTickBody),
        TourStep::Row => (Message::CeterisTourRowTitle, Message::CeterisTourRowBody),
        TourStep::Worker => (Message::CeterisTourWorkerTitle, Message::CeterisTourWorkerBody),
        TourStep::Plugin => (Message::CeterisTourPluginTitle, Message::CeterisTourPluginBody),
        TourStep::Start => (Message::CeterisTourStartTitle, Message::CeterisTourStartBody),
        TourStep::FintunerOpen => {
            (Message::CeterisTourFintunerOpenTitle, Message::CeterisTourFintunerOpenBody)
        },
        TourStep::FintunerRightClick => (
            Message::CeterisTourFintunerRightClickTitle,
            Message::CeterisTourFintunerRightClickBody,
        ),
        TourStep::FintunerPick => {
            (Message::CeterisTourFintunerPickTitle, Message::CeterisTourFintunerPickBody)
        },
        TourStep::Finish => (Message::CeterisTourFinishTitle, Message::CeterisTourFinishBody),
    }
}

fn persist_seen(cx: &mut App) {
    let key = pebrel_settings::ceteris::tour::TourSettings::SEEN_KEY;
    if let Err(error) = crate::gpui_shell::ceteris::profile::persist(&[(key, "1".to_owned())], cx) {
        log::warn!(
            "coordinator tour: cannot save {key}: {error}; the tour will open again next launch"
        );
    }
}

impl NebulaWorkspace {
    fn ceteris_tour_input(&self, state: &TourState) -> TourInput {
        let roles: Vec<Role> = (0..self.tabs.len()).map(|ix| self.tab_role(ix)).collect();
        let has_coordinator = roles.contains(&Role::Coordinator);
        let plugin_installed = (state.plugin_skipped).then_some(true).or_else(|| {
            // Read once per render only while the plugin step can show; the
            // registry is one small file in the agent's config folder.
            (has_coordinator && state.worker_seen && !state.opted_out).then(|| {
                crate::ceteris::extensions::claude_home()
                    .is_some_and(|home| crate::ceteris::extensions::plugin_installed(&home))
            })
        });
        TourInput {
            intro_seen: state.intro_seen,
            has_coordinator,
            menu_open: self.tab_menu.is_some(),
            has_folder_tab: (0..self.tabs.len()).any(|ix| self.tabs[ix].is_terminal()),
            row_seen: state.row_seen,
            worker_seen: state.worker_seen,
            control_supported: !state.opted_out,
            plugin_installed,
            start_seen: state.start_seen,
            has_fintuner: roles.contains(&Role::Fintuner),
            has_fintuner_candidate: state
                .fintuner_baseline
                .is_some_and(|baseline| self.tabs.len() > baseline),
        }
    }

    /// A role was set from the tab menu: ticking Coordinator opens the tour
    /// from the coordinator row; a new Fintuner during the tour gets its brief.
    pub(super) fn ceteris_tour_role_set(&mut self, ix: usize, role: Role, cx: &mut Context<Self>) {
        let id = cx.entity_id();
        let tours = cx.default_global::<Tours>();
        match role {
            Role::Coordinator if !tours.0.contains_key(&id) => {
                tours.0.insert(id, TourState { intro_seen: true, ..TourState::default() });
            },
            Role::Fintuner => {
                let Some(state) = tours.0.get_mut(&id) else { return };
                let panes = self.tab_terminal_panes(ix);
                let Some(&pane) = panes.first() else { return };
                if !state.briefed.insert(pane) {
                    return;
                }
                let zh =
                    crate::gpui_shell::config::ui_language(cx) == crate::i18n::UiLanguage::ZhCn;
                let brief = if zh { FINTUNER_PROMPT.zh } else { FINTUNER_PROMPT.en };
                if let Some(view) = self.ceteris_pane_view(pane) {
                    view.update(cx, |view, cx| view.type_saved_prompt(brief, cx));
                    log::info!("coordinator tour: Fintuner brief pasted into pane {pane}");
                }
            },
            _ => {},
        }
        cx.notify();
    }

    /// The Fintuner shortcut opened `pane` and types its brief itself.
    pub(crate) fn ceteris_tour_mark_briefed(&mut self, pane: u64, cx: &mut Context<Self>) {
        let id = cx.entity_id();
        if let Some(state) = cx.default_global::<Tours>().0.get_mut(&id) {
            state.briefed.insert(pane);
        }
    }

    /// The terminal view of pane `pane` in any tab of this window.
    pub(super) fn ceteris_pane_view(
        &self,
        pane: u64,
    ) -> Option<gpui::Entity<crate::gpui_shell::terminal::view::TerminalView>> {
        self.tabs.iter().find_map(|tab| match tab {
            super::WorkspaceTab::Terminal { panes, .. } => {
                panes.iter().find(|p| p.id == pane).map(|p| p.view.clone())
            },
            _ => None,
        })
    }

    /// The tour bubble, or `None` while the tour is closed in this window.
    pub(super) fn render_ceteris_tour(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let id = cx.entity_id();
        let state = cx.try_global::<Tours>()?.0.get(&id)?;
        let input = self.ceteris_tour_input(state);
        let step = tour_step(input);
        let language = crate::gpui_shell::config::ui_language(cx);
        let zh = language == crate::i18n::UiLanguage::ZhCn;
        let (title, body) = texts(step);
        let theme = cx.theme();
        let (popover, border, muted, primary) =
            (theme.popover, theme.border, theme.muted_foreground, theme.primary);
        let index = STEPS.iter().position(|s| *s == step).unwrap_or(0);
        let dots = h_flex().gap_1().children(STEPS.iter().enumerate().map(|(at, _)| {
            div().size(px(6.0)).rounded_full().bg(if at <= index {
                primary
            } else {
                muted.opacity(0.4)
            })
        }));

        let next = |label: Message, id: &'static str, change: fn(&mut TourState, usize)| {
            Button::new(id)
                .debug_selector(move || id.to_owned())
                .label(language.text(label))
                .primary()
                .small()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let id = cx.entity_id();
                    let tabs = this.tabs.len();
                    if let Some(state) = cx.global_mut::<Tours>().0.get_mut(&id) {
                        change(state, tabs);
                    }
                    cx.notify();
                }))
        };
        let mut actions = h_flex().gap_2().justify_end().items_center();
        match step {
            TourStep::Intro => {
                actions =
                    actions.child(next(Message::CeterisTourNext, "ceteris-tour-next", |s, _| {
                        s.intro_seen = true
                    }))
            },
            TourStep::Row => {
                actions =
                    actions.child(next(Message::CeterisTourNext, "ceteris-tour-next", |s, _| {
                        s.row_seen = true
                    }))
            },
            TourStep::Worker => {
                actions =
                    actions.child(next(Message::CeterisTourNext, "ceteris-tour-next", |s, _| {
                        s.worker_seen = true
                    }))
            },
            TourStep::Plugin => {
                actions = actions
                    .child(
                        Button::new("ceteris-tour-no-claude")
                            .label(language.text(Message::CeterisTourNotClaude))
                            .ghost()
                            .small()
                            .on_click(cx.listener(|_, _, _, cx| {
                                let id = cx.entity_id();
                                if let Some(state) = cx.global_mut::<Tours>().0.get_mut(&id) {
                                    state.opted_out = true;
                                }
                                cx.notify();
                            })),
                    )
                    .child(next(Message::CeterisTourNext, "ceteris-tour-next", |s, _| {
                        s.plugin_skipped = true
                    }))
            },
            TourStep::Start => actions = actions
                .child(
                    Button::new("ceteris-tour-paste-job")
                        .label(language.text(Message::CeterisTourPasteExample))
                        .ghost()
                        .small()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let job = if zh {
                                COORDINATOR_JOB_PROMPT.zh
                            } else {
                                COORDINATOR_JOB_PROMPT.en
                            };
                            let coordinator = (0..this.tabs.len())
                                .find(|&ix| this.tab_role(ix) == Role::Coordinator)
                                .and_then(|ix| this.tab_terminal_panes(ix).first().copied())
                                .and_then(|pane| this.ceteris_pane_view(pane));
                            match coordinator {
                                Some(view) => {
                                    view.update(cx, |view, cx| view.type_saved_prompt(job, cx))
                                },
                                None => log::warn!(
                                    "coordinator tour: no Coordinator tab to paste the example into"
                                ),
                            }
                        })),
                )
                .child(next(Message::CeterisTourNext, "ceteris-tour-next", |s, tabs| {
                    s.start_seen = true;
                    s.fintuner_baseline = Some(tabs);
                })),
            TourStep::FintunerOpen | TourStep::FintunerRightClick | TourStep::FintunerPick => {
                // ADR-024: the one place the tour acts for the user. It opens the
                // main agent as the Fintuner and pastes the brief, never sends it.
                actions = actions.child(
                    Button::new("ceteris-tour-set-up-fintuner")
                        .label(language.text(Message::CeterisProfileFintunerButton))
                        .ghost()
                        .small()
                        .on_click(cx.listener(|_, _, _, cx| {
                            crate::gpui_shell::ceteris::profile::set_up_fintuner(cx);
                        })),
                )
            },
            TourStep::Finish => {
                actions = actions.child(
                    Button::new("ceteris-tour-done")
                        .label(language.text(Message::CeterisTourDone))
                        .primary()
                        .small()
                        .on_click(cx.listener(|_, _, _, cx| {
                            let id = cx.entity_id();
                            cx.global_mut::<Tours>().0.remove(&id);
                            persist_seen(cx);
                            cx.notify();
                        })),
                )
            },
            _ => {},
        }
        let later = h_flex()
            .gap(px(crate::display::ui::tokens::space::XS))
            .child(
                Button::new("ceteris-tour-later")
                    .label(language.text(Message::CeterisTourLater))
                    .ghost()
                    .xsmall()
                    .on_click(cx.listener(|_, _, _, cx| {
                        let id = cx.entity_id();
                        cx.global_mut::<Tours>().0.remove(&id);
                        cx.notify();
                    })),
            )
            .child(
                Button::new("ceteris-tour-never")
                    .label(language.text(Message::CeterisTourNever))
                    .ghost()
                    .xsmall()
                    .on_click(cx.listener(|_, _, _, cx| {
                        let id = cx.entity_id();
                        cx.global_mut::<Tours>().0.remove(&id);
                        persist_seen(cx);
                        cx.notify();
                    })),
            );
        let theme = cx.theme();
        Some(
            div()
                .absolute()
                .left(px(self.sidebar_width + 24.0))
                .bottom(px(24.0))
                .child(
                    v_flex()
                        .id("ceteris-tour")
                        .debug_selector(|| "ceteris-tour".to_owned())
                        .occlude()
                        .w(px(380.0))
                        // A card with text (option B): 20 on every side, 12
                        // between the text blocks, 16 above the button row.
                        .gap(px(crate::gpui_shell::ceteris::look::TITLE_GAP))
                        .p(px(crate::gpui_shell::ceteris::look::CARD_PAD))
                        .bg(popover)
                        .border_1()
                        .border_color(border)
                        .rounded(crate::gpui_shell::ceteris::look::card_radius())
                        .shadow_lg()
                        .text_color(theme.popover_foreground)
                        .child(dots)
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(language.text(title)),
                        )
                        .child(
                            div().text_size(px(13.0)).text_color(muted).child(language.text(body)),
                        )
                        .child(
                            h_flex()
                                .mt(px(
                                    crate::gpui_shell::ceteris::look::BLOCK_GAP
                                        - crate::gpui_shell::ceteris::look::TITLE_GAP,
                                ))
                                .justify_between()
                                .items_center()
                                .child(later)
                                .child(actions),
                        ),
                )
                .into_any_element(),
        )
    }
}
