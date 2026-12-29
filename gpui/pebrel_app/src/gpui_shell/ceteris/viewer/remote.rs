//! Remote entries in the viewer: local copies of files in an SSH folder
//! (`ceteris::remote_entry`). They open read only, the header says they are
//! remote, and a refresh that stopped following the server shows a notice the
//! user can click to retry (which may ask for a login; background checks never
//! do). Copies and polling live in `gpui_shell/ceteris/remote_view.rs`.
//!
//! The download button saves the server's current version where the user picks.
//!
//! Do not write to the server or to the copy from here.

use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use super::header::icon_button;
use super::{FileViewer, message, viewer_for};
use crate::ceteris::remote_entry::{RemoteEntry, RemoteOrigin, RemoteState};
use crate::gpui_shell::prelude::*;
use crate::gpui_shell::toast::{ToastKind, toast};
use crate::i18n::Message;

/// Show the local copy `local` of `origin` beside pane `pane_id`, read only.
pub(crate) fn open_remote_beside(
    pane_id: u64,
    local: PathBuf,
    origin: RemoteOrigin,
    window: &mut Window,
    cx: &mut App,
) {
    super::open_beside(pane_id, vec![local.clone()], window, cx);
    let viewer = viewer_for(pane_id, cx).expect("open_beside just created or reused the viewer");
    viewer.update(cx, |viewer, cx| {
        viewer.remote.insert(local, RemoteEntry { origin, state: RemoteState::Following });
        viewer.apply_remote_read_only(cx);
        cx.notify();
    });
}

/// Record whether the copy `local` beside `pane_id` still follows its server.
/// Nothing happens when the viewer or the entry is gone.
pub(crate) fn set_remote_state(pane_id: u64, local: &Path, state: RemoteState, cx: &mut App) {
    let Some(viewer) = viewer_for(pane_id, cx) else { return };
    viewer.update(cx, |viewer, cx| {
        if let Some(entry) = viewer.remote.get_mut(local)
            && entry.state != state
        {
            entry.state = state;
            cx.notify();
        }
    });
}

impl FileViewer {
    /// The remote entry of the file on screen.
    pub(super) fn shown_remote(&self) -> Option<&RemoteEntry> {
        self.remote.get(self.list.shown())
    }

    /// Make the editor of the shown file read only when it is a remote copy.
    pub(super) fn apply_remote_read_only(&self, cx: &mut App) {
        let read_only = self.shown_remote().is_some();
        if let Some(editor) = self.body.file_editor(cx) {
            editor.update(cx, |editor, cx| editor.set_ceteris_read_only(read_only, cx));
        }
    }

    /// Saves the shown server file on this computer, right of the copy button.
    pub(super) fn render_download(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.shown_remote()?;
        Some(
            icon_button("ceteris-viewer-download", IconName::ArrowDown)
                .debug_selector(|| "ceteris-viewer-download".to_owned())
                .loading(self.downloading)
                .tooltip(message(Message::CeterisFilesDownload, cx))
                .on_click(cx.listener(|this, _, window, cx| this.download(window, cx)))
                .into_any_element(),
        )
    }

    /// Asks where to save, then fetches the file as it is on the server now.
    fn download(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.shown_remote().filter(|_| !self.downloading) else { return };
        let origin = entry.origin.clone();
        let home = crate::platform::dirs::home_dir().unwrap_or_else(std::env::temp_dir);
        let downloads = home.join("Downloads");
        let directory = if downloads.is_dir() { downloads } else { home };
        // The local copy may carry an added ".txt"; the server's name does not.
        let name = origin.path.rsplit('/').next().unwrap_or_default().to_owned();
        let picked = cx.prompt_for_new_path(&directory, Some(&name));
        cx.spawn_in(window, async move |viewer, cx| {
            let target = match picked.await {
                Ok(Ok(Some(target))) => target,
                Ok(Ok(None)) | Err(_) => return,
                Ok(Err(error)) => {
                    let _ = viewer.update_in(cx, |viewer, window, cx| {
                        viewer.finish_download(Err(error.to_string()), window, cx);
                    });
                    return;
                },
            };
            let Ok(fetched) = viewer.update_in(cx, |viewer, window, cx| {
                viewer.downloading = true;
                cx.notify();
                crate::gpui_shell::ceteris::remote_view::download(&origin, target, window)
            }) else {
                return;
            };
            let result = fetched.await;
            let _ = viewer.update_in(cx, |viewer, window, cx| {
                viewer.finish_download(result, window, cx);
            });
        })
        .detach();
    }

    fn finish_download(
        &mut self,
        result: Result<PathBuf, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.downloading = false;
        let language = crate::gpui_shell::config::ui_language(cx);
        let (kind, text) = match result {
            Ok(path) => (
                ToastKind::Success,
                language.format(
                    Message::CeterisFilesDownloaded,
                    &[("path", &path.display().to_string())],
                ),
            ),
            Err(error) => {
                log::warn!("ceteris download from server: {error}");
                let text =
                    language.format(Message::CeterisFilesDownloadFailed, &[("error", &error)]);
                (ToastKind::Warning, text)
            },
        };
        toast(window, cx, kind, text);
        cx.notify();
    }

    /// "Remote, read only" in the header, with `server:path` as its tooltip.
    pub(super) fn render_remote_chip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let entry = self.shown_remote()?;
        let tip = entry.origin.label();
        Some(
            div()
                .id("ceteris-viewer-remote")
                .debug_selector(|| "ceteris-viewer-remote".to_owned())
                .flex_shrink_0()
                .px_2()
                .rounded_full()
                .border_1()
                .border_color(cx.theme().border)
                .text_size(px(11.0))
                .text_color(cx.theme().muted_foreground)
                .child(message(Message::CeterisFilesRemoteReadOnly, cx))
                .tooltip(move |window, cx| {
                    gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
                })
                .into_any_element(),
        )
    }

    /// The notice under the header when the copy stopped following the
    /// server. A click retries with the user present (may ask for a login).
    pub(super) fn render_remote_state(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let entry = self.shown_remote()?;
        let language = crate::gpui_shell::config::ui_language(cx);
        let text: SharedString = match &entry.state {
            RemoteState::Following => return None,
            RemoteState::CannotRefresh(error) => language
                .format(Message::CeterisFilesRemoteCannotRefresh, &[("error", error)])
                .into(),
            RemoteState::SignInNeeded => language.text(Message::CeterisFilesRemoteSignIn).into(),
        };
        let pane_id = self.pane_id;
        let origin = entry.origin.clone();
        Some(
            div()
                .id("ceteris-viewer-remote-state")
                .debug_selector(|| "ceteris-viewer-remote-state".to_owned())
                .flex_shrink_0()
                .px_3()
                .py_1()
                .text_size(px(12.0))
                .text_color(cx.theme().warning)
                .cursor_pointer()
                .hover(|row| row.underline())
                .child(text)
                .on_click(cx.listener(move |_, _, window, cx| {
                    crate::gpui_shell::ceteris::remote_view::retry(
                        pane_id,
                        origin.clone(),
                        window,
                        cx,
                    );
                }))
                .into_any_element(),
        )
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
#[path = "remote_tests.rs"]
mod tests;
