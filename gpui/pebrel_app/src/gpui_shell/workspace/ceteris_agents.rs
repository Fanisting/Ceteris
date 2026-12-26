//! Ceteris agent state on the workspace: the unseen done dot (ADR-021).
//!
//! Pebrel draws the done dot whenever a finished tab is not the active one,
//! so leaving a tab you already read brings the dot back. Ceteris treats a
//! finish as news: once the tab was shown, the dot stays gone until the next
//! turn. The per pane record is `PhaseTracker` in `crate::ceteris`.
//!
//! It also builds the tab wave (`gpui_shell/ceteris/agent_wave.rs`) from the
//! focused pane's activity, work kind and pace.
//!
//! Do not decide agent status here; read it from the pane views.

use gpui::{AnyElement, App, Context, Window};
use gpui_component::ActiveTheme as _;

use super::{NebulaWorkspace, WorkspaceTab};
use crate::gpui_shell::terminal::view::SidebarActivity;

/// Pebrel sends a system notification for every agent turn and question in a
/// background tab. Ceteris notifies only tabs whose bell is on (ADR-048), so
/// Pebrel's broader agent notifications stay behind a setting, off by default.
/// Other notifications (bells, commands, runtime) are unchanged.
pub(super) fn pebrel_system_notice_allowed(notification: &crate::notify::Notification) -> bool {
    !notification.is_ai()
        || pebrel_settings::RuntimeSettings::load().ceteris.agent_notices.notify_all_agents
}

static STICKERS: std::sync::Mutex<crate::ceteris::done_notify::StickerCount> =
    std::sync::Mutex::new(crate::ceteris::done_notify::StickerCount::new());

fn deliver_done(title: String, body: String, pane_id: u64) {
    crate::notify::deliver_gpui(
        &crate::notify::Notification::Runtime { title: Some(title), message: body },
        pane_id,
    );
}

impl NebulaWorkspace {
    /// Marks the finish of every pane in the active tab as seen. Runs from the
    /// 1 Hz agent watchdog and on tab activation; a hidden window sees nothing.
    pub(super) fn ceteris_mark_active_seen(&mut self, cx: &mut Context<Self>) {
        if self.window_hidden || self.settings_open {
            return;
        }
        let Some(WorkspaceTab::Terminal { panes, .. }) = self.tabs.get(self.active) else {
            return;
        };
        let views: Vec<_> = panes.iter().map(|pane| (pane.id, pane.view.clone())).collect();
        let in_front = self.spinner_window_active;
        for (pane_id, view) in views {
            view.update(cx, |view, cx| view.mark_ceteris_done_seen(cx));
            // A decision card leaves once its tab is on screen (ADR-035).
            if in_front {
                crate::gpui_shell::ceteris::choice_notice::dismiss_pane(pane_id, cx);
            }
        }
    }

    /// The finish of the tab's focused pane was already seen: no dot, no tick.
    pub(super) fn ceteris_resting_activity(
        &self,
        ix: usize,
        activity: SidebarActivity,
        cx: &App,
    ) -> SidebarActivity {
        let seen = || {
            self.tabs[ix]
                .focused_view()
                .is_some_and(|view| view.read(cx).ceteris_phase().done_seen())
        };
        match activity {
            SidebarActivity::Done | SidebarActivity::Completed if seen() => SidebarActivity::Idle,
            other => other,
        }
    }

    /// Ceteris decorations of tab `ix`: the wave strip (running work or a
    /// blocked breath) and the celebration burst on a fresh finish.
    pub(super) fn ceteris_tab_decor(
        &self,
        ix: usize,
        active: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let Some(view) = self.tabs.get(ix).and_then(WorkspaceTab::focused_view) else {
            return Vec::new();
        };
        let view = view.read(cx);
        let activity = view.sidebar_activity();
        let phase = view.ceteris_phase();
        let key = format!("ceteris-tab-{:?}", self.meta(ix).runtime_id);
        let wave = crate::gpui_shell::ceteris::agent_wave::TabWave {
            key: format!("{key}-wave").into(),
            running: activity == SidebarActivity::Running,
            blocked: activity == SidebarActivity::Attention,
            work: phase.work(),
            pace: phase.pace(),
            offscreen: self.window_hidden,
            color: cx.theme().primary,
            warning: cx.theme().warning,
        };
        // Pebrel's completion tick shows only on a tab you are not watching.
        let resting = super::sidebar::resting_activity(activity, active, false);
        let celebrate = resting == SidebarActivity::Completed
            && !cx.reduce_motion()
            && crate::gpui_shell::config::ceteris(cx)
                .is_some_and(|ceteris| ceteris.agent_notices.celebrations);
        let mut decor = Vec::new();
        decor.extend(crate::gpui_shell::ceteris::agent_wave::tab_wave(wave, window, cx));
        if celebrate {
            let theme = crate::gpui_shell::ceteris::celebration::theme_id(cx);
            let style = crate::ceteris::celebration::CelebrationStyle::for_theme(&theme);
            decor.push(crate::gpui_shell::ceteris::celebration::burst(
                format!("{key}-burst").into(),
                style,
                cx.theme().primary,
            ));
        }
        decor
    }

    /// Delivers the done notification (ADR-048) of every pane whose finish
    /// settled. Runs from the 1 Hz agent watchdog. Settings are read from
    /// disk only when a finish is waiting, which is rare.
    pub(super) fn ceteris_deliver_done_notices(&mut self, cx: &mut Context<Self>) {
        let mut finished = Vec::new();
        for (ix, tab) in self.tabs.iter().enumerate() {
            let WorkspaceTab::Terminal { panes, .. } = tab else { continue };
            for pane in panes {
                let turn = pane.view.update(cx, |view, _| view.take_ceteris_finish());
                if let Some(turn) = turn {
                    finished.push((ix, pane.id, pane.view.clone(), turn));
                }
            }
        }
        if finished.is_empty() {
            return;
        }
        let ceteris = pebrel_settings::RuntimeSettings::load().ceteris;
        let (settings, settings_profile) = (ceteris.agent_notices, ceteris.profile);
        let window_in_front = self.spinner_window_active && !self.window_hidden;
        let language = crate::gpui_shell::config::ui_language(cx);
        for (ix, pane_id, view, turn) in finished {
            let (bell, program, cwd) = {
                let view = view.read(cx);
                (view.ceteris_bell(), view.running_program.clone(), view.cwd.clone())
            };
            if !crate::ceteris::done_notify::should_notify(
                settings.notify_enabled,
                bell,
                window_in_front,
            ) {
                log::debug!(
                    "ceteris done notice: pane={pane_id} skipped bell={bell} front={window_in_front}"
                );
                continue;
            }
            let agent = program
                .as_deref()
                .and_then(crate::ai_agents::AgentKind::parse)
                .map_or("Agent", crate::ai_agents::AgentKind::display_name);
            let folder = std::path::Path::new(&cwd)
                .file_name()
                .map_or_else(|| cwd.clone(), |name| name.to_string_lossy().into_owned());
            let chinese = language == crate::i18n::UiLanguage::ZhCn;
            let body = crate::ceteris::done_notify::with_user_name(
                &language.format(
                    crate::i18n::Message::CeterisNoticesDoneBody,
                    &[("agent", agent), ("folder", &folder)],
                ),
                &settings_profile.user_name,
                chinese,
            );
            let title = self.tab_title(ix, cx).to_string();
            log::info!(
                "ceteris done notice: pane={pane_id} tab={title:?} turn={}s voice={}",
                turn.turn.as_secs(),
                settings.voice_enabled
            );
            if !settings.voice_enabled {
                deliver_done(title, body, pane_id);
                continue;
            }
            let answer = if settings.voice_include_answer {
                view.read(cx)
                    .ceteris_screen_text()
                    .map(|screen| crate::ceteris::push_voice::answer_tail(&screen))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            let sticker = STICKERS
                .lock()
                .expect("sticker count lock poisoned")
                .next(chrono::Local::now().date_naive());
            let request = crate::ceteris::push_voice_client::VoiceRequest {
                voice: settings.voice,
                chinese,
                model: settings.voice_model.clone(),
                turn: crate::ceteris::push_voice::PushTurn {
                    agent: agent.to_owned(),
                    tab: title.clone(),
                    folder,
                    user_name: settings_profile.user_name.clone(),
                    minutes: turn.turn.as_secs_f32() / 60.0,
                    sticker,
                    answer,
                },
            };
            let task = cx
                .background_executor()
                .spawn(async move { crate::ceteris::push_voice_client::request(&request) });
            cx.spawn(async move |this, cx| {
                let written = task.await;
                // The user may have come back or started the next turn while
                // the model wrote; check again before showing anything.
                let still_wanted = this
                    .update(cx, |workspace, cx| {
                        !(workspace.spinner_window_active && !workspace.window_hidden)
                            && view.read(cx).ceteris_phase().unseen_done()
                    })
                    .unwrap_or(false);
                if !still_wanted {
                    log::debug!("ceteris done notice: pane={pane_id} dropped after the voice call");
                    return;
                }
                match written {
                    Ok((voice_title, voice_body)) => deliver_done(voice_title, voice_body, pane_id),
                    Err(error) => {
                        log::warn!(
                            "ceteris done notice: voice failed, plain text instead: {error}"
                        );
                        deliver_done(title, body, pane_id);
                    },
                }
            })
            .detach();
        }
    }

    /// Ceteris entries of the tab menu for tab `ix`, captured before the
    /// menu is built (the build closure cannot read the workspace).
    pub(super) fn ceteris_tab_menu(&self, ix: usize, cx: &App) -> CeterisTabMenu {
        let view = self.tabs.get(ix).and_then(WorkspaceTab::focused_view).cloned();
        let agent = view.as_ref().is_some_and(|view| {
            let view = view.read(cx);
            view.running_program.as_deref().and_then(crate::ai_agents::AgentKind::parse).is_some()
        });
        let bell = view.as_ref().is_some_and(|view| view.read(cx).ceteris_bell());
        let answer = view.as_ref().is_some_and(|view| view.read(cx).has_last_answer());
        CeterisTabMenu { view: view.filter(|_| agent), bell, answer }
    }

    /// "<tab> is waiting for your decision" (ADR-035).
    pub(super) fn ceteris_choice_text(&self, ix: usize, cx: &App) -> String {
        let language = crate::gpui_shell::config::ui_language(cx);
        let text = language.format(
            crate::i18n::Message::CeterisNoticesChoiceWaiting,
            &[("tab", &self.tab_title(ix, cx))],
        );
        let name = crate::gpui_shell::config::ceteris(cx)
            .map(|ceteris| ceteris.profile.user_name.as_str())
            .unwrap_or_default();
        crate::ceteris::done_notify::with_user_name(
            &text,
            name,
            language == crate::i18n::UiLanguage::ZhCn,
        )
    }
}

/// What the Ceteris part of a tab menu shows. Only agent tabs get entries.
#[derive(Clone)]
pub(super) struct CeterisTabMenu {
    view: Option<gpui::Entity<crate::gpui_shell::terminal::view::TerminalView>>,
    bell: bool,
    /// A last answer can be shown: a Stop hook answer or a transcript (show-last-answer).
    answer: bool,
}

impl CeterisTabMenu {
    pub(super) fn append(
        self,
        menu: gpui_component::menu::PopupMenu,
        language: crate::i18n::UiLanguage,
    ) -> gpui_component::menu::PopupMenu {
        let Some(view) = self.view else { return menu };
        let bell = self.bell;
        let reader = view.clone();
        menu.item(
            gpui_component::menu::PopupMenuItem::new(
                language.text(crate::i18n::Message::CeterisNoticesShowLastAnswer),
            )
            .icon(gpui_component::IconName::BookOpen)
            .disabled(!self.answer)
            .on_click(move |_, window, cx| {
                reader.update(cx, |view, cx| view.show_last_answer(window, cx))
            }),
        )
        .item(
            gpui_component::menu::PopupMenuItem::new(
                language.text(crate::i18n::Message::CeterisNoticesBellMenu),
            )
            .checked(bell)
            .on_click(move |_, _, cx| view.update(cx, |view, cx| view.set_ceteris_bell(!bell, cx))),
        )
        .separator()
    }
}
