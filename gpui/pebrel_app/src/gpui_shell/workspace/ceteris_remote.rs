//! Workspace side of Ceteris remote folders: open an SSH tab in a remote
//! folder and report which SSH server and folder a tab's first pane is in.
//! Lives inside `workspace` only because the pane fields are private here.
//!
//! Do not decide policy here (tmux, prompts, read only file tree); that is
//! `crate::ceteris::remote_*` and `gpui_shell/ceteris/remote_folders.rs`.

use super::*;
use crate::ceteris::folders::FolderId;

impl NebulaWorkspace {
    /// Opens an SSH tab to `destination` in `folder`. `prelude` runs before
    /// the remote login shell (`cd` and tmux); `command` is typed into the
    /// shell once its prompt is ready, as for local folder tabs. Returns the
    /// new pane id, already registered in the folder.
    pub(crate) fn ceteris_open_remote_tab(
        &mut self,
        folder: &FolderId,
        destination: String,
        prelude: String,
        command: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> u64 {
        if self.settings_open {
            self.leave_settings(window, cx);
        }
        self.ceteris_sidebar.close_launch_page();
        // The view reads the prelude while it spawns, inside `new_pane`.
        let pane_id = self.next_pane_id;
        crate::ceteris::remote_tabs::set_prelude(pane_id, prelude);
        crate::ceteris::tab_folders::set_folder(pane_id, folder.clone());
        let launch = crate::gpui_shell::terminal::view::TerminalLaunch::Ssh {
            destination: destination.clone(),
            cwd: None,
            resume_target: None,
        };
        let session = crate::session::LaunchSession::Ssh { host: destination };
        self.open_remote_tab(launch, session, window, cx);
        assert_eq!(self.next_pane_id, pane_id + 1, "remote tab took an unexpected pane id");
        if let Some(command) = command
            && let Some(view) = self.ceteris_pane_view(pane_id)
        {
            view.update(cx, |view, cx| view.run_command(command, cx));
        }
        pane_id
    }

    /// SSH destination and last reported cwd of a terminal tab's first pane.
    pub(crate) fn ceteris_first_pane_remote(
        &self,
        ix: usize,
        cx: &App,
    ) -> Option<(String, String)> {
        let WorkspaceTab::Terminal { panes, .. } = self.tabs.get(ix)? else { return None };
        let view = panes.first()?.view.read(cx);
        Some((view.ssh_destination.clone()?, view.cwd.clone()))
    }

    fn ceteris_pane_view(&self, pane_id: u64) -> Option<Entity<TerminalView>> {
        self.tabs.iter().find_map(|tab| match tab {
            WorkspaceTab::Terminal { panes, .. } => {
                panes.iter().find(|pane| pane.id == pane_id).map(|pane| pane.view.clone())
            },
            _ => None,
        })
    }
}
