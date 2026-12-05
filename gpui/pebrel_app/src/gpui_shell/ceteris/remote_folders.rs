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

use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use super::folder_store;
use crate::ceteris::folders::FolderId;
use crate::gpui_shell::prelude::*;
use crate::gpui_shell::toast::{self, ToastKind};
use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::i18n::Message;
use gpui::prelude::FluentBuilder as _;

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

/// The Local | Remote switch above the folder list (ch. 14.5: local and
/// remote folders are reached through a segment, not mixed).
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

/// The segment row drawn above the folder header.
pub(crate) fn segment_bar(
    workspace: &NebulaWorkspace,
    cx: &mut Context<NebulaWorkspace>,
) -> AnyElement {
    let language = crate::gpui_shell::config::ui_language(cx);
    let current = workspace.ceteris_sidebar().segment;
    let theme = cx.theme();
    let (active_bg, muted, fg, track) =
        (theme.background, theme.muted_foreground, theme.foreground, theme.muted);
    let item = |segment: Segment, id: &'static str, label: &'static str| {
        let selected = segment == current;
        div()
            .id(id)
            .debug_selector(move || id.into())
            .flex_1()
            .h(px(24.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .cursor_pointer()
            .text_sm()
            .text_color(if selected { fg } else { muted })
            .when(selected, |item| item.bg(active_bg).shadow_xs())
            .child(label)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.ceteris_sidebar_mut().segment = segment;
                if segment == Segment::Remote && super::remote_setup::should_ask(cx) {
                    super::remote_setup::ask(window, cx);
                }
                cx.notify();
            }))
    };
    div()
        .mx_2()
        .p(px(2.0))
        .flex()
        .gap(px(2.0))
        .rounded_lg()
        .bg(track)
        .child(item(
            Segment::Local,
            "ceteris-segment-local",
            language.text(Message::CeterisRemoteSegmentLocal),
        ))
        .child(item(
            Segment::Remote,
            "ceteris-segment-remote",
            language.text(Message::CeterisRemoteSegmentRemote),
        ))
        .into_any_element()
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
