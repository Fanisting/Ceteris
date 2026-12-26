//! Ceteris tab menu items about the session itself: Copy initial path,
//! Copy PID and Show in Explorer (Electron `sessionContextMenu.ts`).
//!
//! Facts are read when the menu opens; the click only copies or opens. The
//! Explorer command comes from `platform::file_manager`, never built here.
//!
//! Also the active tab marker of the top strip: a solid down triangle on
//! the tab's top edge (the bottom edge belongs to the wave and approval bar).
//!
//! And the greyed tabs of other windows at the end of the top strip; a click
//! focuses the window that holds the tab (one owner per session).
//!
//! Do not add menu items that act on other tabs here.

use super::*;
use crate::i18n::Message;
use gpui_component::menu::PopupMenuItem;

/// What the menu needs from the focused pane of a terminal tab.
#[derive(Clone)]
pub(super) struct SessionItems {
    initial_cwd: Option<String>,
    cwd: Option<String>,
    pid: Option<u32>,
    workspace: gpui::WeakEntity<NebulaWorkspace>,
    ix: usize,
}

impl NebulaWorkspace {
    /// `None` for tabs without a terminal (settings, documents).
    pub(super) fn ceteris_session_items(
        &self,
        ix: usize,
        cx: &Context<Self>,
    ) -> Option<SessionItems> {
        let view = self.tabs.get(ix)?.focused_view()?.read(cx);
        let initial = view.ceteris_initial_cwd();
        Some(SessionItems {
            initial_cwd: (!initial.is_empty()).then(|| initial.to_owned()),
            cwd: view.working_directory().map(str::to_owned),
            pid: view.ceteris_shell_pid(),
            workspace: cx.entity().downgrade(),
            ix,
        })
    }
}

fn copied(text: String, toast: String, window: &mut Window, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    crate::gpui_shell::toast::toast(window, cx, crate::display::ToastKind::Info, toast);
}

impl SessionItems {
    pub(super) fn append(self, menu: PopupMenu, language: crate::i18n::UiLanguage) -> PopupMenu {
        let initial = self.initial_cwd.clone();
        let pid = self.pid;
        let folder = self.cwd.clone().or(self.initial_cwd.clone());
        let (workspace, ix) = (self.workspace.clone(), self.ix);
        menu.item(
            PopupMenuItem::new(language.text(Message::CeterisSessionsFocusWindow))
                .icon(IconName::Maximize)
                .on_click(move |_, _, cx| {
                    let Some(workspace) = workspace.upgrade() else { return };
                    workspace.update(cx, |workspace, cx| {
                        let Some(payload) = workspace.cross_window_drag_payload(ix, cx) else {
                            return;
                        };
                        cx.defer(move |cx| super::windowing::move_tab_to_focus_window(payload, cx));
                    });
                }),
        )
        .item(
            PopupMenuItem::new(language.text(Message::CeterisSessionsCopyInitialPath))
                .icon(IconName::Folder)
                .disabled(initial.is_none())
                .on_click(move |_, window, cx| {
                    if let Some(path) = initial.clone() {
                        let toast = language.text(Message::CeterisSessionsInitialPathCopied);
                        copied(path, toast.to_owned(), window, cx);
                    }
                }),
        )
        .item(
            PopupMenuItem::new(language.text(Message::CeterisSessionsCopyPid))
                .icon(IconName::Copy)
                .disabled(pid.is_none())
                .on_click(move |_, window, cx| {
                    if let Some(pid) = pid {
                        let toast = language
                            .format(Message::CeterisSessionsPidCopied, &[("pid", &pid.to_string())]);
                        copied(pid.to_string(), toast, window, cx);
                    }
                }),
        )
        .item(
            PopupMenuItem::new(language.text(Message::CeterisSessionsShowInExplorer))
                .icon(IconName::FolderOpen)
                .disabled(folder.is_none())
                .on_click(move |_, window, cx| {
                    let Some(path) = folder.clone() else { return };
                    if let Err(error) = crate::platform::file_manager::open(Path::new(&path)) {
                        log::warn!("ceteris tab menu: open {path} in Explorer failed: {error}");
                        crate::gpui_shell::toast::toast(
                            window,
                            cx,
                            crate::display::ToastKind::Warning,
                            language.format(
                                Message::CeterisSessionsExplorerFailed,
                                &[("path", &path), ("error", &error.to_string())],
                            ),
                        );
                    }
                }),
        )
        .separator()
    }
}

/// Solid down triangle centred on the active top tab's upper edge, `slide`
/// pixels off while it moves there from the tab chosen before.
pub(super) fn active_tab_triangle(slide: f32, cx: &App) -> gpui::AnyElement {
    h_flex()
        .absolute()
        .top(px(-3.0))
        .left(px(slide))
        .right(px(-slide))
        .justify_center()
        .child(
            div()
                .text_size(px(8.0))
                .line_height(px(8.0))
                .text_color(cx.theme().primary)
                .child("\u{25BC}"),
        )
        .into_any_element()
}

/// Greyed chips for the tabs other windows hold. Clicking one focuses its
/// window and tab through the notification focus path.
pub(super) fn other_window_tabs(workspace: &NebulaWorkspace, cx: &mut Context<NebulaWorkspace>) -> Vec<gpui::AnyElement> {
    let tabs = strip_other_tabs(workspace, cx);
    let muted = cx.theme().muted_foreground;
    let border = cx.theme().border;
    let title_font = crate::gpui_shell::typography::terminal_font(cx);
    // The height and corners of the tabs and the quick launch box beside them.
    let pill_h = super::top_tabs::TOP_PILL_H;
    tabs.into_iter()
        .map(|(window_id, title, pane_id)| {
            div()
                .id(SharedString::from(format!("ceteris-other-tab-{window_id}-{pane_id}")))
                .debug_selector(move || format!("ceteris-other-tab-{pane_id}"))
                .px_2()
                .h(px(pill_h))
                .max_w(px(160.0))
                .flex()
                .items_center()
                .rounded(crate::gpui_shell::ceteris::look::block_radius())
                .border_1()
                .border_color(border.opacity(0.5))
                .font(title_font.clone())
                .text_xs()
                .text_color(muted.opacity(0.7))
                .cursor_pointer()
                .child(div().truncate().child(title))
                .on_click(move |_, _, cx| {
                    super::windowing::focus_notification(Some(pane_id), cx);
                })
                .into_any_element()
        })
        .collect()
}

/// Other windows' tabs of the folder this strip shows.
pub(super) fn strip_other_tabs(
    workspace: &NebulaWorkspace,
    cx: &gpui::App,
) -> Vec<(u64, String, u64)> {
    use crate::gpui_shell::ceteris::folder_sidebar;
    let folder = folder_sidebar::strip_folder(workspace);
    let mut tabs = super::windowing::ceteris_other_window_tabs(workspace.runtime_window_id, cx);
    tabs.retain(|(_, _, pane)| folder_sidebar::in_strip_folder(*pane, folder.as_deref()));
    tabs
}

impl NebulaWorkspace {
    /// Give the tab holding `pane_id` a role (full reload restores roles).
    pub(crate) fn ceteris_set_pane_tab_role(
        &mut self,
        pane_id: u64,
        role: crate::tab_control::Role,
        cx: &mut Context<Self>,
    ) {
        if let Some(ix) = self.tab_of_pane(pane_id) {
            self.set_tab_role(ix, role, cx);
        }
    }
}
