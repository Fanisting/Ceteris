//! Narrow read access to workspace state for Ceteris features in
//! `gpui_shell/ceteris/`, which cannot see `NebulaWorkspace`'s private
//! fields. Add accessors here instead of making fields public.
//!
//! Do not put feature logic here.

use gpui::{
    AnyElement, Context, Entity, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Styled as _, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{Icon, Selectable as _};

use crate::display::side_panel::PanelView;

use super::NebulaWorkspace;
use crate::gpui_shell::terminal::view::TerminalView;

impl NebulaWorkspace {
    /// The focused pane of the active tab, when that tab is a terminal.
    pub(crate) fn active_terminal_view(&self) -> Option<Entity<TerminalView>> {
        self.tabs.get(self.active).and_then(|tab| tab.focused_view()).cloned()
    }

    /// Opens a local file the way a file tree double click does.
    pub(crate) fn ceteris_open_file(
        &mut self,
        path: std::path::PathBuf,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        self.open_document_path(path, window, cx);
    }

    /// Every terminal pane of this window: (tab index, pane view), in tab order.
    pub(crate) fn ceteris_terminal_views(&self) -> Vec<(usize, Entity<TerminalView>)> {
        let mut out = Vec::new();
        for (index, tab) in self.tabs.iter().enumerate() {
            if let super::WorkspaceTab::Terminal { panes, .. } = tab {
                out.extend(panes.iter().map(|pane| (index, pane.view.clone())));
            }
        }
        out
    }

    /// Opens a terminal tab with the default shell in `cwd`, typing
    /// `command` once the shell is ready, and returns its pane.
    ///
    /// # Errors
    /// The default shell cannot be resolved (see `shell_launch`).
    pub(crate) fn ceteris_open_terminal(
        &mut self,
        cwd: Option<std::path::PathBuf>,
        command: Option<String>,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> Result<Entity<TerminalView>, String> {
        let (launch, directory) =
            super::shell_launch::runtime_tab_launch(cwd.clone(), None, None, None, cx)
                .map_err(|error| format!("open terminal in {cwd:?}: {error:?}"))?;
        let pane_id = self.add_terminal_with(launch, directory, command, window, cx);
        self.ceteris_terminal_views()
            .into_iter()
            .map(|(_, view)| view)
            .find(|view| view.read(cx).pane_id == pane_id)
            .ok_or_else(|| format!("open terminal: pane {pane_id} vanished right after it opened"))
    }

    /// The user's name for tab `index` (`None` follows the task or folder).
    pub(crate) fn ceteris_tab_name(&self, index: usize) -> Option<String> {
        self.tab_meta.get(index).and_then(|meta| meta.custom_name.clone())
    }

    /// Names the tab holding `pane_id` as if the user renamed it.
    pub(crate) fn ceteris_name_pane_tab(
        &mut self,
        pane_id: u64,
        name: String,
        cx: &mut Context<Self>,
    ) {
        let index = self
            .ceteris_terminal_views()
            .into_iter()
            .find(|(_, view)| view.read(cx).pane_id == pane_id);
        if let Some((index, _)) = index
            && let Some(meta) = self.tab_meta.get_mut(index)
        {
            meta.custom_name = Some(name);
            cx.notify();
        }
    }

    /// Closes the tab holding `pane_id`, if it is still open.
    pub(crate) fn ceteris_close_pane_tab(
        &mut self,
        pane_id: u64,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let index = self
            .ceteris_terminal_views()
            .into_iter()
            .find(|(_, view)| view.read(cx).pane_id == pane_id)
            .map(|(index, _)| index);
        if let Some(index) = index
            && let Err(error) = self.close_runtime_tab(index, window, cx)
        {
            log::warn!("ceteris: close tab of pane {pane_id}: {error:?}");
        }
    }
}

impl NebulaWorkspace {
    /// Every open workspace window with its workspace. The quick terminal
    /// window is a workspace too but stays hidden most of the time, so it is
    /// left out: a notice there would never be seen.
    pub(crate) fn ceteris_all(cx: &mut gpui::App) -> Vec<(gpui::AnyWindowHandle, Entity<Self>)> {
        let handles: Vec<gpui::AnyWindowHandle> = cx
            .windows()
            .into_iter()
            .filter(|handle| !super::windowing::is_quick_terminal_window(*handle, cx))
            .collect();
        handles
            .into_iter()
            .filter_map(|handle| {
                handle
                    .update(cx, |_, window, cx| {
                        gpui_component::Root::read(window, cx)
                            .view()
                            .clone()
                            .downcast::<NebulaWorkspace>()
                            .ok()
                    })
                    .ok()
                    .flatten()
                    .map(|workspace| (handle, workspace))
            })
            .collect()
    }
}

impl NebulaWorkspace {
    /// Drawer header buttons of the registered Ceteris panels
    /// (`gpui_shell/ceteris/panels.rs`); a click toggles the panel.
    pub(super) fn ceteris_panel_buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let language = crate::gpui_shell::config::ui_language(cx);
        crate::gpui_shell::ceteris::panels::specs()
            .iter()
            .map(|spec| {
                let id = spec.id;
                let selected =
                    self.side_panel.open && self.side_panel.view == PanelView::Ceteris(id);
                Button::new(gpui::ElementId::Name(format!("ceteris-panel-{}", id.0).into()))
                    .ghost()
                    .h(px(28.0))
                    .w(px(28.0))
                    .tooltip(language.text(spec.title))
                    .selected(selected)
                    .debug_selector(move || format!("ceteris-panel-{}", id.0))
                    .child(Icon::new(spec.icon.clone()).size(px(16.0)))
                    .on_click(cx.listener(move |view, _, _, cx| view.toggle_ceteris_panel(id, cx)))
                    .into_any_element()
            })
            .collect()
    }
}

impl NebulaWorkspace {
    /// Whether this window shows Settings now (the update notice skips it).
    pub(crate) fn ceteris_settings_open(&self) -> bool {
        self.settings_open
    }

    /// Opens Settings on the About page, where the update status and
    /// Download are (`ceteris-update-check` Details).
    pub(crate) fn ceteris_open_about(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        self.open_settings(window, cx);
        if let Some((pane, _)) = &self.settings_surface {
            let pane = pane.clone();
            window.defer(cx, move |window, cx| {
                pane.update(cx, |pane, cx| pane.show_about(window, cx));
            });
        }
    }

    /// The settings button: goes straight to About while an update is known
    /// (Electron did the same), otherwise toggles Settings.
    pub(crate) fn ceteris_toggle_settings(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if !self.settings_open && crate::gpui_shell::ceteris::update_notice::available(cx).is_some()
        {
            self.ceteris_open_about(window, cx);
        } else {
            self.toggle_settings(window, cx);
        }
    }
}
