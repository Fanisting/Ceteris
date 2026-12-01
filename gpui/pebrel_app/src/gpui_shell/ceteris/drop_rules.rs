//! Ceteris drop rules for terminal panes (features/terminal-search-and-paste-guard.md).
//!
//! Dropping exactly one local folder on a pane opens a new tab in that folder
//! (principle: paths are clicked or dropped, never typed). Files, several
//! paths, and drops on SSH panes keep Pebrel's path insertion.
//! Uploading dropped files to an SSH host is off by default (red line: no
//! remote file management); `ceteris_ssh_drop_upload` turns it back on.
//!
//! Do not decide tab placement here; the workspace opens the tab.

use std::path::{Path, PathBuf};

use gpui::App;

/// The folder to open as a new tab, when the drop is one local directory.
pub(crate) fn folder_tab(paths: &[PathBuf], ssh_pane: bool) -> Option<PathBuf> {
    folder_tab_with(paths, ssh_pane, Path::is_dir)
}

fn folder_tab_with(
    paths: &[PathBuf],
    ssh_pane: bool,
    is_dir: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    match paths {
        [only] if !ssh_pane && is_dir(only) => Some(only.clone()),
        _ => None,
    }
}

/// Whether drops on SSH panes upload files (Pebrel) instead of typing paths.
pub(crate) fn ssh_drop_upload(cx: &App) -> bool {
    cx.try_global::<crate::gpui_shell::config::Settings>()
        .is_some_and(|settings| settings.ceteris.sessions.ssh_drop_upload)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_local_folder_opens_a_tab() {
        let folder = PathBuf::from(r"C:\work");
        assert_eq!(folder_tab_with(&[folder.clone()], false, |_| true), Some(folder));
    }

    #[test]
    fn files_many_paths_and_ssh_panes_keep_path_insertion() {
        let a = PathBuf::from(r"C:\a");
        let b = PathBuf::from(r"C:\b");
        assert_eq!(folder_tab_with(&[a.clone()], false, |_| false), None, "a file");
        assert_eq!(folder_tab_with(&[a.clone(), b], false, |_| true), None, "two folders");
        assert_eq!(folder_tab_with(&[a], true, |_| true), None, "ssh pane");
        assert_eq!(folder_tab_with(&[], false, |_| true), None);
    }
}
