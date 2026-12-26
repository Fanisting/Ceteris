//! Remote folders in the Ceteris folder list: a folder on an SSH server is a
//! folder like any other (Electron ch. 14.3, `features/ssh-remote-folders.md`).
//! A tab opened there is an SSH session that starts in the folder and, when
//! the server's profile asks for it, attaches to the folder's tmux session.
//!
//! Key design:
//! - The profile id in `ssh:<profile>:<path>` is the Electron profile id when
//!   the profile was imported, else the Pebrel destination
//!   (`ceteris::remote_profile::profile_id`).
//! - SSH tabs opened outside the sidebar (Pebrel's host list, a restore) join
//!   the remote folder of the first absolute cwd they report, as local tabs
//!   join theirs (ADR-015).
//!
//! Do not open connections here; `ssh_session` owns them.

use gpui::{App, Context, Window};

use super::folder_store;
use crate::ceteris::folders::FolderId;
use crate::gpui_shell::toast::{self, ToastKind};
use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::i18n::Message;

fn profiles_path() -> std::path::PathBuf {
    crate::display::nebula_data_dir().join("ssh_profiles.json")
}

/// Opens a tab from `template_id` in the remote `folder`.
pub(crate) fn launch(
    workspace: &mut NebulaWorkspace,
    folder: &FolderId,
    template_id: &str,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let store = folder_store::get(cx);
    let Some(bookmark) = store.folders.get(folder).cloned() else {
        toast::toast(
            window,
            cx,
            ToastKind::Warning,
            language.format(Message::CeterisRemoteFolderMissing, &[("folder", folder)]),
        );
        return;
    };
    let template = store.templates.get(template_id).cloned();
    let profile_id = bookmark.ssh_profile_id.clone().expect("ssh bookmarks carry a profile id");
    let profiles = match crate::ssh_profiles::SshProfiles::load(&profiles_path()) {
        Ok(profiles) => profiles,
        Err(error) => {
            toast::toast(
                window,
                cx,
                ToastKind::Warning,
                language.format(
                    Message::CeterisRemoteProfilesUnreadable,
                    &[("error", &error.to_string())],
                ),
            );
            return;
        },
    };
    let Some(profile) = crate::ceteris::remote_profile::find(profiles.profiles(), &profile_id)
    else {
        toast::toast(
            window,
            cx,
            ToastKind::Warning,
            language.format(Message::CeterisRemoteProfileMissing, &[("profile", &profile_id)]),
        );
        return;
    };
    let others_open = workspace
        .ceteris_terminal_keys()
        .iter()
        .any(|(_, key)| crate::ceteris::tab_folders::folder(*key).as_deref() == Some(folder));
    let prelude =
        crate::ceteris::remote_launch::prelude(&bookmark.path, &profile.ceteris, others_open);
    let command = template.as_ref().filter(|template| !template.is_shell()).map(|template| {
        crate::ceteris::remote_launch::remote_command_line(
            &template.command,
            &template.args,
            &template.env,
        )
    });
    folder_store::record_usage(cx, template_id);
    log::info!(
        "ceteris remote launch template={template_id} folder={folder} destination={}",
        profile.destination
    );
    let pane_id = workspace.ceteris_open_remote_tab(
        folder,
        profile.destination.clone(),
        prelude,
        command,
        window,
        cx,
    );
    crate::tab_control::set_template(pane_id, template_id);
}

/// The remote folder of an SSH tab the sidebar did not open, once it reported
/// an absolute cwd. `None` for local tabs and for SSH tabs still connecting.
pub(crate) fn folder_of_tab(
    workspace: &NebulaWorkspace,
    ix: usize,
    cx: &App,
) -> Option<Result<(String, String), ()>> {
    let (destination, cwd) = workspace.ceteris_first_pane_remote(ix, cx)?;
    if !cwd.starts_with('/') {
        return Some(Err(()));
    }
    let profiles = match crate::ssh_profiles::SshProfiles::load(&profiles_path()) {
        Ok(profiles) => profiles,
        Err(error) => {
            log::warn!(
                "ceteris remote folder of {destination}: cannot read ssh_profiles.json: {error}"
            );
            return Some(Err(()));
        },
    };
    let extras = profiles.for_destination(&destination).ceteris;
    let id = crate::ceteris::remote_profile::profile_id(&destination, &extras).to_owned();
    Some(Ok((id, cwd)))
}

/// Which folders the list shows, local or remote (ch. 14.5: they are not
/// mixed). Chosen in the title bar badge's menu (`link_badge.rs`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Segment {
    #[default]
    Local,
    Remote,
}

impl Segment {
    pub(crate) fn shows(self, folder: &str) -> bool {
        folder.starts_with("ssh:") == (self == Self::Remote)
    }
}

/// Keeps the folders of the chosen segment.
pub(crate) fn by_segment(
    mut shown: Vec<super::folder_sidebar::VisibleFolder>,
    segment: Segment,
) -> Vec<super::folder_sidebar::VisibleFolder> {
    shown.retain(|folder| segment.shows(&folder.id));
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_segment_shows_its_own_folders() {
        assert!(Segment::Local.shows(r"C:\work"));
        assert!(!Segment::Local.shows("ssh:box:~"));
        assert!(Segment::Remote.shows("ssh:box:~"));
        assert!(!Segment::Remote.shows(r"C:\work"));
    }
}
