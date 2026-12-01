//! The narrow window through which Ceteris sidebar code
//! (`gpui_shell/ceteris/folder_sidebar*.rs`) reads tab state and asks the
//! workspace to act. It lives inside `workspace` only because the workspace
//! fields are private to this module tree.
//!
//! Key design:
//! - Reads return plain snapshots ([`CeterisTab`]); actions delegate to the
//!   existing Pebrel methods (activate, tab menu, rename, close, new tab), so
//!   the sidebar never grows a second path for what a tab row already does.
//! - A tab's key is its first pane id: stable while tabs move or split.
//!
//! Do not put sidebar layout or folder rules here; keep this file a thin
//! adapter so merges with other features stay trivial.

use super::*;
use crate::ceteris::folders::FolderId;
use crate::gpui_shell::ceteris::folder_sidebar::SidebarState;

/// What the folder sidebar needs to draw one tab row.
#[derive(Clone)]
pub(crate) struct CeterisTab {
    pub ix: usize,
    pub key: u64,
    pub folder: Option<FolderId>,
    pub title: SharedString,
    pub activity: SidebarActivity,
    pub logo: Option<Arc<RenderImage>>,
    pub glyph: Option<&'static str>,
    pub active: bool,
    pub renaming: Option<Entity<gpui_component::input::InputState>>,
    /// Held by another window: drawn faded, a click focuses that window.
    pub foreign: bool,
    /// The live cwd when the shell has left the tab's folder (ADR-008).
    pub cwd_drift: Option<SharedString>,
}

/// Sizes shared with Pebrel's TABS rows so both sections line up.
#[derive(Clone, Copy)]
pub(crate) struct SidebarMetrics {
    pub row_height: f32,
    pub row_gap: f32,
    pub label_px: f32,
    pub title_scale: f32,
    pub width: f32,
    pub header_icon: f32,
    pub plus_size: f32,
}

impl NebulaWorkspace {
    pub(crate) fn ceteris_sidebar(&self) -> &SidebarState {
        &self.ceteris_sidebar
    }

    pub(crate) fn ceteris_sidebar_mut(&mut self) -> &mut SidebarState {
        &mut self.ceteris_sidebar
    }

    pub(crate) fn ceteris_metrics(&self, cx: &App) -> SidebarMetrics {
        let label_px = cx
            .try_global::<crate::gpui_shell::config::Settings>()
            .map(|settings| settings.ui_font_size_px)
            .unwrap_or(15.0);
        SidebarMetrics {
            row_height: tab_scroll::tab_row_height(self.density),
            row_gap: tab_scroll::tab_row_gap(self.density),
            label_px,
            title_scale: SIDEBAR_TITLE_SCALE,
            width: self.sidebar_width,
            header_icon: SIDEBAR_HEADER_ICON,
            plus_size: SIDEBAR_PLUS_SIZE,
        }
    }

    /// First pane id of each terminal tab, with its index. Other tab kinds
    /// (documents, images, settings) belong to no folder.
    /// Number of tabs in this window, terminal or not.
    pub(crate) fn ceteris_tab_count(&self) -> usize {
        self.tabs.len()
    }

    pub(crate) fn ceteris_terminal_keys(&self) -> Vec<(usize, u64)> {
        self.tabs
            .iter()
            .enumerate()
            .filter_map(|(ix, tab)| match tab {
                WorkspaceTab::Terminal { panes, .. } => panes.first().map(|pane| (ix, pane.id)),
                _ => None,
            })
            .collect()
    }

    /// Every pane id of each terminal tab, first pane first.
    pub(crate) fn ceteris_tab_panes(&self) -> Vec<Vec<u64>> {
        self.tabs
            .iter()
            .filter_map(|tab| match tab {
                WorkspaceTab::Terminal { panes, .. } => {
                    Some(panes.iter().map(|pane| pane.id).collect())
                },
                _ => None,
            })
            .collect()
    }

    /// The cwd a terminal tab's first pane reports, used once to assign the
    /// folder of a tab the sidebar did not open itself.
    pub(crate) fn ceteris_first_pane_cwd(&self, ix: usize, cx: &App) -> Option<std::path::PathBuf> {
        match self.tabs.get(ix)? {
            WorkspaceTab::Terminal { panes, .. } => panes.first()?.view.read(cx).local_cwd(),
            _ => None,
        }
    }

    pub(crate) fn ceteris_active_key(&self) -> Option<u64> {
        if self.settings_open {
            return None;
        }
        match self.tabs.get(self.active)? {
            WorkspaceTab::Terminal { panes, .. } => panes.first().map(|pane| pane.id),
            _ => None,
        }
    }

    pub(crate) fn ceteris_tabs(&self, cx: &App) -> Vec<CeterisTab> {
        let dark = cx.theme().is_dark();
        self.ceteris_terminal_keys()
            .into_iter()
            .map(|(ix, key)| {
                let presentation = self.tab_presentation(ix, cx, dark);
                let folder = crate::ceteris::tab_folders::folder(key);
                let cwd_drift = match (&self.tabs[ix], &folder) {
                    (WorkspaceTab::Terminal { panes, .. }, Some(folder)) => {
                        panes.first().and_then(|pane| {
                            crate::ceteris::cwd_drift::drift(folder, &pane.view.read(cx).cwd)
                        })
                    },
                    _ => None,
                };
                CeterisTab {
                    ix,
                    key,
                    folder,
                    title: presentation.title,
                    activity: presentation.activity,
                    logo: presentation.logo_image,
                    glyph: presentation.program_glyph,
                    // The new tab page covers the active tab, so no row is selected.
                    active: ix == self.active
                        && !self.settings_open
                        && self.ceteris_sidebar.launch_page.is_none(),
                    renaming: presentation.renaming,
                    foreign: false,
                    cwd_drift: cwd_drift.map(SharedString::from),
                }
            })
            .collect()
    }

    pub(crate) fn ceteris_tab_index(&self, key: u64) -> Option<usize> {
        self.ceteris_terminal_keys().into_iter().find(|(_, k)| *k == key).map(|(ix, _)| ix)
    }

    pub(crate) fn ceteris_activate_tab(
        &mut self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.activate_tab(ix, window, cx);
        // Clicking the tab that is already active must still leave the new
        // tab page, which `activate_tab` does not know about.
        self.ceteris_sidebar.close_launch_page();
        self.focus_active(window, cx);
        cx.notify();
    }

    pub(crate) fn ceteris_open_tab_menu(
        &mut self,
        ix: usize,
        position: gpui::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ceteris_sidebar.close_launch_page();
        self.open_tab_context_menu(ix, position, window, cx);
    }

    pub(crate) fn ceteris_rename_tab(
        &mut self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.begin_rename(ix, window, cx);
    }

    pub(crate) fn ceteris_close_tab(
        &mut self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.request_close_tab(ix, window, cx);
    }

    /// Opens a terminal tab in `folder` and types `command` into its shell
    /// (shell first, so the shell stays when the agent exits). Returns the
    /// new pane id, already registered in the folder.
    pub(crate) fn ceteris_open_tab(
        &mut self,
        folder: &FolderId,
        command: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> u64 {
        self.ceteris_sidebar.close_launch_page();
        let pane_id =
            self.add_terminal_at(Some(std::path::PathBuf::from(folder)), command, window, cx);
        crate::ceteris::tab_folders::set_folder(pane_id, folder.clone());
        pane_id
    }

    /// [`Self::ceteris_open_tab`] with a launch template's environment
    /// variables on the shell process (`crate::ceteris::template_env`).
    ///
    /// # Errors
    /// Variables the shell launch refuses; nothing is opened then.
    pub(crate) fn ceteris_open_tab_with_env(
        &mut self,
        folder: &FolderId,
        command: Option<String>,
        env: &std::collections::BTreeMap<String, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<u64, String> {
        let cwd = std::path::PathBuf::from(folder);
        let launch = crate::ceteris::template_env::with_env(
            shell_launch::configured_at(cx, Some(&cwd)),
            env,
        )?;
        self.ceteris_sidebar.close_launch_page();
        let pane_id = self.add_terminal_with(launch, Some(cwd), command, window, cx);
        crate::ceteris::tab_folders::set_folder(pane_id, folder.clone());
        Ok(pane_id)
    }

    /// Opens a terminal tab in `folder` running `launch` as its process (a
    /// template's "Run command directly"). Returns the new pane id.
    pub(crate) fn ceteris_open_launch(
        &mut self,
        folder: &FolderId,
        launch: crate::session::LaunchSession,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> u64 {
        self.ceteris_sidebar.close_launch_page();
        let cwd = std::path::PathBuf::from(folder);
        let pane_id = self.add_terminal_with(launch, Some(cwd), None, window, cx);
        crate::ceteris::tab_folders::set_folder(pane_id, folder.clone());
        pane_id
    }

    /// Opens a detected shell (PowerShell, cmd, Git Bash, a WSL distro) in
    /// `folder`, the way Pebrel's shell picker launches it.
    pub(crate) fn ceteris_open_shell(
        &mut self,
        folder: &FolderId,
        shell: crate::shell_detect::DetectedShell,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> u64 {
        self.ceteris_sidebar.close_launch_page();
        let launch = crate::session::LaunchSession::Shell {
            name: shell.name.clone(),
            program: shell.shell().program().to_owned(),
            args: shell.shell().args().to_vec(),
        };
        let pane_id = self.add_terminal_with(
            launch,
            Some(std::path::PathBuf::from(folder)),
            None,
            window,
            cx,
        );
        crate::ceteris::tab_folders::set_folder(pane_id, folder.clone());
        pane_id
    }

    pub(crate) fn ceteris_toggle_files_panel(&mut self, cx: &mut Context<Self>) {
        self.toggle_file_tree(cx);
    }

    pub(crate) fn ceteris_files_panel_open(&self) -> bool {
        self.side_panel.open && self.side_panel.view == crate::display::side_panel::PanelView::Files
    }

    pub(crate) fn ceteris_logo(
        &self,
        logo: crate::display::AiLogo,
        dark: bool,
    ) -> Option<Arc<RenderImage>> {
        self.sidebar_logo_images.get(&(logo, dark)).cloned()
    }

    /// The same resting status glyph a TABS row draws for `activity`.
    pub(crate) fn ceteris_status_glyph(
        &self,
        activity: SidebarActivity,
        active: bool,
        label_px: f32,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let theme = cx.theme();
        let (primary, warning, success, danger) =
            (theme.primary, theme.warning, theme.success, theme.danger);
        Some(match activity {
            SidebarActivity::Running => {
                let (track, head) = crate::gpui_shell::theme::sidebar_spinner_colors(cx, active);
                Self::spinner(self.spinner_phase, track, head, cx.weak_entity()).into_any_element()
            },
            SidebarActivity::Paused => {
                Icon::new(IconName::Pause).xsmall().text_color(warning).into_any_element()
            },
            SidebarActivity::Done => {
                div().size(px(6.0)).rounded_full().bg(primary).into_any_element()
            },
            SidebarActivity::Completed => {
                Icon::new(IconName::Check).xsmall().text_color(success).into_any_element()
            },
            SidebarActivity::CommandFailed => {
                Icon::new(IconName::TriangleAlert).xsmall().text_color(danger).into_any_element()
            },
            SidebarActivity::WaitingInput => {
                Self::waiting_hand(label_px, primary).into_any_element()
            },
            SidebarActivity::Attention => Self::waiting_hand(label_px, warning).into_any_element(),
            SidebarActivity::Failed => {
                Icon::new(IconName::CircleX).xsmall().text_color(danger).into_any_element()
            },
            SidebarActivity::Idle => return None,
        })
    }
}
