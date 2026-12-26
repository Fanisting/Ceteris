//! Tab shelf in the workspace (收纳盒, ADR-036): put a tab away, reopen it
//! from the shelf panel, and the idle sweep that shelves quiet tabs.
//!
//! The store and the idle rule live in `crate::ceteris::shelf`; this file
//! only reads workspace state (tabs, panes, activity) and drives the panel.
//! Shelving snapshots the tab the same way `session.json` does and closes
//! it; reopening goes through `restore_tab`, so splits, folders and agent
//! resume commands come back exactly like a cold restore.
//!
//! The shelf is one file shared by every window, held in the [`ShelfStore`]
//! global; any change refreshes all windows.
//!
//! Do not shelve from here without a snapshot: a tab whose snapshot fails
//! stays open.

use super::*;
use crate::ceteris::shelf::{self, IdleFacts, ShelfEntry, ShelfReason};
use crate::i18n::Message;
use gpui_component::menu::PopupMenuItem;

/// Drawer panel id of the shelf.
pub(crate) const PANEL_ID: crate::ceteris::PanelId = crate::ceteris::PanelId("ceteris-shelf");

/// Drawer registration: header button and body of the shelf.
pub(crate) const PANEL: crate::gpui_shell::ceteris::panels::PanelSpec =
    crate::gpui_shell::ceteris::panels::PanelSpec {
        id: PANEL_ID,
        render,
        icon: IconName::GalleryVerticalEnd,
        title: Message::CeterisSessionsShelfTitle,
    };

/// How often the idle sweep looks at the tabs.
const IDLE_SWEEP_INTERVAL: Duration = Duration::from_secs(60);

/// Process-wide shelf, loaded on first use.
pub(crate) struct ShelfStore {
    shelf: shelf::Shelf,
    /// Load error; while set, writes are refused so a damaged file is never
    /// replaced by an empty shelf.
    error: Option<String>,
}

impl gpui::Global for ShelfStore {}

fn store(cx: &mut App) -> &mut ShelfStore {
    if !cx.has_global::<ShelfStore>() {
        let store = match shelf::load_from(&shelf::path()) {
            Ok(shelf) => ShelfStore { shelf, error: None },
            Err(error) => {
                log::error!("ceteris shelf: {error}");
                ShelfStore { shelf: shelf::Shelf::default(), error: Some(error) }
            },
        };
        cx.set_global(store);
    }
    cx.global_mut::<ShelfStore>()
}

/// Apply `change` and save. Returns the save error, if any.
fn update_store(cx: &mut App, change: impl FnOnce(&mut shelf::Shelf)) -> Result<(), String> {
    let store = store(cx);
    if let Some(error) = &store.error {
        return Err(error.clone());
    }
    let mut next = store.shelf.clone();
    change(&mut next);
    shelf::save_to(&shelf::path(), &next).map_err(|error| {
        format!(
            "write {}: {error}. Check free disk space and that the data folder is writable",
            shelf::path().display()
        )
    })?;
    store.shelf = next;
    cx.refresh_windows();
    Ok(())
}

pub(crate) fn shelf_len(cx: &mut App) -> usize {
    store(cx).shelf.entries.len()
}

fn report(error: &str, window: &mut Window, cx: &mut App) {
    let language = crate::gpui_shell::config::ui_language(cx);
    log::error!("ceteris shelf: {error}");
    crate::gpui_shell::toast::toast(
        window,
        cx,
        crate::display::ToastKind::Warning,
        language.format(Message::CeterisSessionsShelfSaveFailed, &[("error", error)]),
    );
}

impl NebulaWorkspace {
    /// Snapshot terminal tab `ix` as a shelf entry. `None` for other tabs.
    fn shelf_entry(&self, ix: usize, reason: ShelfReason, cx: &App) -> Option<ShelfEntry> {
        if !matches!(self.tabs.get(ix), Some(WorkspaceTab::Terminal { .. })) {
            return None;
        }
        // `snapshot_session` only lists terminal tabs; map `ix` onto that list.
        let terminal_ix = self
            .tabs
            .iter()
            .take(ix)
            .filter(|tab| matches!(tab, WorkspaceTab::Terminal { .. }))
            .count();
        let tab = self.snapshot_session(cx).tabs.into_iter().nth(terminal_ix)?;
        let agent =
            tab.layout.as_ref().and_then(|layout| match layout.leaves().get(tab.active_pane)? {
                crate::session::LayoutSession::Pane { agent, .. } => {
                    agent.as_ref().map(|agent| agent.source.clone())
                },
                crate::session::LayoutSession::Split { .. } => None,
            });
        let now = shelf::now_ms();
        Some(ShelfEntry {
            id: format!("{}-{now}", self.tab_meta[ix].runtime_id.0),
            name: self.tab_title(ix, cx).to_string(),
            tab,
            agent,
            shelved_at_ms: now,
            reason,
        })
    }

    /// Put tab `ix` in the shelf and close it (tab menu "Put in the shelf").
    pub(super) fn put_tab_in_shelf(
        &mut self,
        ix: usize,
        reason: ShelfReason,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self.shelf_entry(ix, reason, cx) else { return };
        let name = entry.name.clone();
        if let Err(error) = update_store(cx, |shelf| shelf.push(entry)) {
            report(&error, window, cx);
            return;
        }
        log::info!("ceteris shelf: shelved tab {name:?} ({reason:?})");
        self.finish_close_tab(ix, window, cx);
        let language = crate::gpui_shell::config::ui_language(cx);
        crate::gpui_shell::toast::toast(
            window,
            cx,
            crate::display::ToastKind::Info,
            language.format(Message::CeterisSessionsShelvedToast, &[("name", &name)]),
        );
    }

    /// Launch-time tabs that wait in the shelf (reason `restore`).
    pub(super) fn shelve_restored_tabs(
        &mut self,
        tabs: Vec<crate::session::TabSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if tabs.is_empty() {
            return;
        }
        let now = shelf::now_ms();
        let entries: Vec<ShelfEntry> = tabs
            .into_iter()
            .enumerate()
            .map(|(ix, tab)| {
                let name = tab.custom_name.clone().unwrap_or_else(|| match &tab.launch {
                    Some(crate::session::LaunchSession::Ssh { host }) => host.clone(),
                    Some(crate::session::LaunchSession::Command { name, .. }) => name.clone(),
                    _ => tab.cwd.clone(),
                });
                ShelfEntry {
                    id: format!("restore-{now}-{ix}"),
                    name,
                    tab,
                    agent: None,
                    shelved_at_ms: now,
                    reason: ShelfReason::Restore,
                }
            })
            .collect();
        log::info!("ceteris shelf: {} tabs wait in the shelf after launch", entries.len());
        if let Err(error) = update_store(cx, |shelf| {
            for entry in entries.into_iter().rev() {
                shelf.push(entry);
            }
        }) {
            report(&error, window, cx);
        }
    }

    /// Reopen a shelf entry as a new tab in this window and focus it.
    fn reopen_from_shelf(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = store(cx).shelf.entries.iter().find(|entry| entry.id == id).cloned()
        else {
            return;
        };
        let resume_ai = pebrel_settings::RuntimeSettings::load().resume_ai;
        if !self.restore_tab(&entry.tab, resume_ai, window, cx) {
            let language = crate::gpui_shell::config::ui_language(cx);
            let error = format!("folder {} is gone or not reachable", entry.tab.cwd);
            log::error!("ceteris shelf: reopen {:?} failed: {error}", entry.name);
            crate::gpui_shell::toast::toast(
                window,
                cx,
                crate::display::ToastKind::Warning,
                language.format(
                    Message::CeterisSessionsShelfRestoreFailed,
                    &[("name", &entry.name), ("error", &error)],
                ),
            );
            return;
        }
        if let Err(error) = update_store(cx, |shelf| {
            shelf.take(id);
        }) {
            report(&error, window, cx);
        }
        self.active = self.tabs.len() - 1;
        self.reveal_active_tab();
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Start the idle sweep for this window. The task holds a weak handle and
    /// ends with the window.
    pub(super) fn start_ceteris_idle_sweep(window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(IDLE_SWEEP_INTERVAL).await;
                let Ok(()) = this.update_in(cx, |workspace, window, cx| {
                    workspace.sweep_idle_tabs(window, cx);
                }) else {
                    break;
                };
            }
        })
        .detach();
    }

    fn sweep_idle_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hours = cx
            .try_global::<crate::gpui_shell::config::Settings>()
            .map_or(0, |settings| settings.ceteris.sessions.shelve_idle_hours);
        if hours == 0 {
            return;
        }
        // Highest index first so earlier indices stay valid while closing.
        for ix in (0..self.tabs.len()).rev() {
            let WorkspaceTab::Terminal { panes, .. } = &self.tabs[ix] else { continue };
            let mut idle_ms = u64::MAX;
            let mut agent_busy = false;
            for pane in panes {
                let view = pane.view.read(cx);
                idle_ms = idle_ms.min(view.ceteris_idle_for().as_millis() as u64);
                // Coordinator and Fintuner tabs steer other tabs; never shelve them.
                agent_busy |= crate::tab_control::role(pane.id).controls_tabs();
                agent_busy |= matches!(
                    view.sidebar_activity(),
                    SidebarActivity::Running
                        | SidebarActivity::Paused
                        | SidebarActivity::Attention
                        | SidebarActivity::WaitingInput
                );
            }
            let facts = IdleFacts {
                idle_ms,
                agent_busy,
                visible: ix == self.active && !self.window_hidden,
            };
            if shelf::should_shelve_idle(hours, facts) {
                self.put_tab_in_shelf(ix, ShelfReason::Idle, window, cx);
            }
        }
    }
}

/// Short age like "3 hours" from the existing relative time strings.
fn age_text(shelved_at_ms: u64, now_ms: u64, language: crate::i18n::UiLanguage) -> String {
    let seconds = now_ms.saturating_sub(shelved_at_ms) / 1000;
    let (count, singular, plural) = match seconds {
        0..=59 => return language.text(Message::VcsTimeNow).to_owned(),
        60..=3599 => (seconds / 60, Message::VcsTimeMinute, Message::VcsTimeMinutes),
        3600..=86_399 => (seconds / 3600, Message::VcsTimeHour, Message::VcsTimeHours),
        _ => (seconds / 86_400, Message::VcsTimeDay, Message::VcsTimeDays),
    };
    let message = if count == 1 { singular } else { plural };
    language.format(message, &[("count", &count.to_string())])
}

/// Drawer body of the shelf: one row per entry (click reopens, x forgets),
/// and a Clear button.
pub(crate) fn render(
    workspace: &mut NebulaWorkspace,
    _window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) -> gpui::AnyElement {
    let language = crate::gpui_shell::config::ui_language(cx);
    let entries = store(cx).shelf.entries.clone();
    let error = store(cx).error.clone();
    let _ = workspace;
    let theme = cx.theme();
    let (muted, border, hover, danger) =
        (theme.muted_foreground, theme.border, theme.list_hover, theme.danger);
    let empty = entries.is_empty();
    let now = shelf::now_ms();

    let header =
        h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .px_3()
            .py_2()
            .child(div().text_sm().font_weight(gpui::FontWeight::SEMIBOLD).child(language.format(
                Message::CeterisSessionsShelfCount,
                &[("count", &entries.len().to_string())],
            )))
            .when(!entries.is_empty(), |header| {
                header.child(
                    Button::new("ceteris-shelf-clear")
                        .debug_selector(|| "ceteris-shelf-clear".to_owned())
                        .small()
                        .ghost()
                        .label(language.text(Message::CeterisSessionsShelfClear))
                        .on_click(cx.listener(|_, _, window, cx| {
                            if let Err(error) = update_store(cx, shelf::Shelf::clear) {
                                report(&error, window, cx);
                            }
                        })),
                )
            });

    let rows = entries.into_iter().map(|entry| {
        let id: SharedString = entry.id.clone().into();
        let reopen_id = entry.id.clone();
        let forget_id = entry.id.clone();
        let detail = match &entry.agent {
            Some(agent) => format!("{agent} · {}", entry.tab.cwd),
            None => entry.tab.cwd.clone(),
        };
        h_flex()
            .id(SharedString::from(format!("ceteris-shelf-row-{id}")))
            .debug_selector(move || format!("ceteris-shelf-row-{reopen_id}"))
            .w_full()
            .px_3()
            .py_1p5()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(border)
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_click(cx.listener({
                let id = entry.id.clone();
                move |workspace, _, window, cx| workspace.reopen_from_shelf(&id, window, cx)
            }))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().truncate().child(entry.name.clone()))
                    .child(div().text_xs().text_color(muted).truncate().child(detail)),
            )
            .child(div().text_xs().text_color(muted).flex_shrink_0().child(age_text(
                entry.shelved_at_ms,
                now,
                language,
            )))
            .child(
                Button::new(SharedString::from(format!("ceteris-shelf-forget-{id}")))
                    .small()
                    .ghost()
                    .icon(IconName::Close)
                    .on_click(cx.listener(move |_, _, window, cx| {
                        cx.stop_propagation();
                        if let Err(error) = update_store(cx, |shelf| {
                            shelf.take(&forget_id);
                        }) {
                            report(&error, window, cx);
                        }
                    })),
            )
    });
    let rows: Vec<_> = rows.collect();

    v_flex()
        .size_full()
        .child(header)
        .when_some(error, |panel, error| {
            panel.child(div().px_3().py_2().text_xs().text_color(danger).child(error))
        })
        .child(v_flex().id("ceteris-shelf-list").flex_1().overflow_y_scroll().children(rows).when(
            empty,
            |list| {
                list.child(
                    div()
                        .px_3()
                        .py_4()
                        .text_sm()
                        .text_color(muted)
                        .child(language.text(Message::CeterisSessionsShelfEmpty)),
                )
            },
        ))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn age_uses_the_coarsest_unit() {
        let language = crate::i18n::UiLanguage::EnUs;
        let hour = 3_600_000;
        assert_eq!(age_text(0, 30_000, language), language.text(Message::VcsTimeNow));
        assert!(age_text(0, 3 * hour, language).contains('3'));
        assert!(age_text(0, 50 * hour, language).contains('2'));
    }

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn both_shelf_boxes_open_the_shelf(cx: &mut gpui::TestAppContext) {
        use crate::gpui_shell::ceteris::shelf_box::{SIDEBAR_ID, TABS_ID};

        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("note.md");
        std::fs::write(&file, "# Note").unwrap();
        let cwd = folder.path().to_string_lossy().into_owned();
        let entry = ShelfEntry {
            id: "one".into(),
            name: "one".into(),
            tab: crate::session::TabSession::single(cwd, None, None),
            agent: None,
            shelved_at_ms: 0,
            reason: ShelfReason::Manual,
        };
        cx.update(|cx| {
            gpui_component::init(cx);
            crate::gpui_shell::math_view::register(cx);
            crate::gpui_shell::file_editor::init(cx);
            super::super::init(cx);
            cx.set_reduce_motion(true);
            windowing::initialize(cx, crate::runtime_api::RuntimeHub::new());
            let mut shelf = shelf::Shelf::default();
            shelf.push(entry);
            cx.set_global(ShelfStore { shelf, error: None });
        });
        let mut workspace = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| {
                NebulaWorkspace::new(
                    window,
                    None,
                    None,
                    1,
                    crate::runtime_api::RuntimeHub::new(),
                    windowing::WorkspaceStartup::Empty,
                    windowing::WindowRole::Regular,
                    cx,
                )
            });
            view.update(cx, |view, cx| {
                view.tabs_position = pebrel_settings::TabsPositionName::Top;
                view.open_document_path(file, window, cx);
            });
            workspace = Some(view.clone());
            Root::new(view, window, cx)
        });
        let workspace = workspace.unwrap();
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        for id in [TABS_ID, SIDEBAR_ID] {
            workspace.update(cx, |view, _| view.side_panel.open = false);
            let button = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} is not drawn"));
            cx.simulate_click(button.center(), gpui::Modifiers::default());
            cx.run_until_parked();
            workspace.read_with(cx, |view, _| {
                assert!(view.side_panel.open, "{id} did not open the shelf");
                assert!(
                    view.side_panel.view
                        == crate::display::side_panel::PanelView::Ceteris(PANEL_ID)
                );
            });
        }
    }
}

impl NebulaWorkspace {
    /// Tab menu entries: "Put in the shelf" for terminal tabs and "Shelf",
    /// which opens the shelf panel.
    pub(super) fn ceteris_shelf_items(
        menu: PopupMenu,
        workspace: gpui::WeakEntity<Self>,
        ix: usize,
        terminal: bool,
        language: crate::i18n::UiLanguage,
    ) -> PopupMenu {
        let put = workspace.clone();
        menu.separator()
            .when(terminal, |menu| {
                menu.item(
                    PopupMenuItem::new(language.text(Message::CeterisSessionsPutInShelf))
                        .icon(IconName::Inbox)
                        .on_click(move |_, window, cx| {
                            if let Some(workspace) = put.upgrade() {
                                workspace.update(cx, |workspace, cx| {
                                    workspace.put_tab_in_shelf(ix, ShelfReason::Manual, window, cx);
                                });
                            }
                        }),
                )
            })
            .item(
                PopupMenuItem::new(language.text(Message::CeterisSessionsShelfTitle))
                    .icon(IconName::Inbox)
                    .on_click(move |_, _, cx| {
                        if let Some(workspace) = workspace.upgrade() {
                            workspace.update(cx, |workspace, cx| {
                                workspace.toggle_ceteris_panel(PANEL_ID, cx);
                            });
                        }
                    }),
            )
    }
}
