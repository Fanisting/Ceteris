//! Remote files in the Ceteris viewer: a file clicked in the SFTP tree of an
//! SSH tab opens beside that tab's terminal, like a local file (Electron
//! `features/remote-file-tree.md`, ch. 14.9).
//!
//! Key design:
//! - The file is copied to a private temp folder (`remote_access::mirror`)
//!   and the viewer shows the copy, so PDFs, images, Markdown and code use
//!   the same views as local files.
//! - Live refresh: every 3 s while the copy is shown, the server file is
//!   stat'ed as background work (never prompts, honours the failure cache).
//!   After two equal stamps that differ from the copy's, it is copied again;
//!   the viewer's own refresh then rereads the local copy, keeping page and
//!   zoom.
//!
//! Do not upload anything here: the copy is read only; edits stay local.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{App, AppContext as _, Context, Window};

use crate::ceteris::remote_access::{self, RemoteStamp};
use crate::ceteris::remote_entry::{RemoteOrigin, RemoteState};
use crate::ceteris::sftp_policy::Asker;
use crate::gpui_shell::ceteris::viewer;
use crate::gpui_shell::toast::{self, ToastKind};
use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::i18n::Message;
use crate::ssh_prompt::PromptOrigin;

const REMOTE_POLL: Duration = Duration::from_secs(3);

/// Decides when a changed remote file is copied again: the stamp must differ
/// from the copy's and stay the same for two polls, so a file still being
/// written is not copied half way.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RemoteWatch {
    copied: RemoteStamp,
    last: Option<RemoteStamp>,
}

impl RemoteWatch {
    pub(crate) fn new(copied: RemoteStamp) -> Self {
        Self { copied, last: None }
    }

    /// Feeds one poll; `true` means copy now.
    pub(crate) fn poll(&mut self, stamp: RemoteStamp) -> bool {
        let settled = self.last == Some(stamp) && stamp != self.copied;
        self.last = Some(stamp);
        settled
    }

    pub(crate) fn copied(&mut self, stamp: RemoteStamp) {
        self.copied = stamp;
        self.last = None;
    }
}

/// Runs `work` on the SSH runtime and hands its result to the caller's executor.
async fn on_ssh_runtime<T: Send + 'static>(
    work: impl std::future::Future<Output = T> + Send + 'static,
) -> Option<T> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    crate::ssh_session::runtime().ok()?.spawn(async move {
        let _ = sender.send(work.await);
    });
    receiver.await.ok()
}

fn window_origin(window: &Window) -> PromptOrigin {
    PromptOrigin::window(window.window_handle().window_id().as_u64())
}

/// Opens `path` on `server` beside terminal pane `pane`.
pub(crate) fn open(
    pane: u64,
    server: String,
    path: String,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) {
    open_all(pane, server, vec![path], Asker::User, window, cx);
}

/// Opens `paths` on `server` beside terminal pane `pane`, the first on screen.
/// `asker` says whether a login question may be shown for it.
pub(crate) fn open_all(
    pane: u64,
    server: String,
    paths: Vec<String>,
    asker: Asker,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let origin = window_origin(window);
    cx.spawn_in(window, async move |_, cx| {
        // Each file opens on top of the one before, so the first goes last.
        for path in paths.into_iter().rev() {
            let (task_server, task_path) = (server.clone(), path.clone());
            let result = on_ssh_runtime(async move {
                remote_access::mirror(&task_server, &task_path, asker, origin).await
            })
            .await;
            let server = server.clone();
            let _ = cx.update(|window, cx| match result {
                Some(Ok((local, stamp))) => {
                    let origin = RemoteOrigin { server: server.clone(), path: path.clone() };
                    viewer::open_remote_beside(pane, local.clone(), origin, window, cx);
                    watch(pane, server, path, local, stamp, cx);
                },
                Some(Err(error)) => {
                    let message =
                        language.format(Message::CeterisRemoteOpenFailed, &[("error", &error)]);
                    toast::toast(window, cx, ToastKind::Warning, message);
                },
                None => {
                    log::warn!("ceteris remote view: SSH runtime unavailable for {server}:{path}");
                },
            });
        }
    })
    .detach();
}

/// Copy `origin` again because the user clicked the viewer's refresh notice.
/// The user is present, so a login question may be asked in this window.
pub(crate) fn retry(pane: u64, origin: RemoteOrigin, window: &mut Window, cx: &mut App) {
    let prompt_origin = window_origin(window);
    let local = remote_access::mirror_path(&origin.server, &origin.path);
    let (server, path) = (origin.server.clone(), origin.path.clone());
    let copy = on_ssh_runtime(async move {
        remote_access::mirror(&server, &path, Asker::User, prompt_origin).await
    });
    log::info!("ceteris remote view: retry {}", origin.label());
    cx.spawn(async move |cx| {
        let state = match copy.await {
            Some(Ok(_)) => RemoteState::Following,
            Some(Err(error)) => RemoteState::after_error(&error),
            None => RemoteState::CannotRefresh("the SSH runtime is not available".to_owned()),
        };
        cx.update(|cx| viewer::set_remote_state(pane, &local, state, cx));
    })
    .detach();
}

/// Fetches `origin` as it is on the server now and saves it as `target`.
/// The user clicked, so a login question may be asked in this window.
pub(crate) fn download(
    origin: &RemoteOrigin,
    target: PathBuf,
    window: &Window,
) -> impl std::future::Future<Output = Result<PathBuf, String>> + use<> {
    let prompt_origin = window_origin(window);
    let (server, path) = (origin.server.clone(), origin.path.clone());
    let work = on_ssh_runtime(async move {
        let (copy, _) = remote_access::mirror(&server, &path, Asker::User, prompt_origin).await?;
        remote_access::save_copy(copy, target).await
    });
    async move { work.await.unwrap_or_else(|| Err("the SSH runtime is not available".to_owned())) }
}

fn shown(pane: u64, local: &Path, cx: &App) -> bool {
    crate::gpui_shell::ceteris::viewer::viewer_for(pane, cx)
        .is_some_and(|viewer| viewer.read(cx).files().iter().any(|file| file == local))
}

fn watch(
    pane: u64,
    server: String,
    path: String,
    local: PathBuf,
    stamp: RemoteStamp,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        let mut rule = RemoteWatch::new(stamp);
        let mut warned = false;
        loop {
            cx.background_executor().timer(REMOTE_POLL).await;
            if !cx.update(|cx| shown(pane, &local, cx)) {
                return;
            }
            let (task_server, task_path) = (server.clone(), path.clone());
            let polled = on_ssh_runtime(async move {
                remote_access::stat(
                    &task_server,
                    &task_path,
                    Asker::Background,
                    PromptOrigin::BACKGROUND,
                )
                .await
            })
            .await;
            let stamp = match polled {
                Some(Ok(stamp)) => stamp,
                Some(Err(error)) => {
                    // Keep the copy on screen; the viewer says why it stopped
                    // following (Sign-in needed never prompts from here).
                    if !warned {
                        warned = true;
                        log::warn!(
                            "ceteris remote view: refresh of {server}:{path} paused: {error}"
                        );
                    }
                    let state = RemoteState::after_error(&error);
                    cx.update(|cx| viewer::set_remote_state(pane, &local, state, cx));
                    continue;
                },
                None => return,
            };
            if warned {
                cx.update(|cx| viewer::set_remote_state(pane, &local, RemoteState::Following, cx));
            }
            warned = false;
            if !rule.poll(stamp) {
                continue;
            }
            let (task_server, task_path) = (server.clone(), path.clone());
            let copied = on_ssh_runtime(async move {
                remote_access::mirror(
                    &task_server,
                    &task_path,
                    Asker::Background,
                    PromptOrigin::BACKGROUND,
                )
                .await
            })
            .await;
            match copied {
                Some(Ok((_, stamp))) => rule.copied(stamp),
                Some(Err(error)) => {
                    log::warn!("ceteris remote view: recopy of {server}:{path}: {error}");
                    let state = RemoteState::after_error(&error);
                    cx.update(|cx| viewer::set_remote_state(pane, &local, state, cx));
                },
                None => return,
            }
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(size: u64, mtime: u32) -> RemoteStamp {
        RemoteStamp { size, mtime }
    }

    #[test]
    fn a_change_is_copied_once_it_settles() {
        let mut rule = RemoteWatch::new(stamp(10, 1));
        assert!(!rule.poll(stamp(10, 1)));
        assert!(!rule.poll(stamp(10, 1)));
        assert!(!rule.poll(stamp(20, 2)));
        assert!(!rule.poll(stamp(30, 3)));
        assert!(rule.poll(stamp(30, 3)));
        rule.copied(stamp(30, 3));
        assert!(!rule.poll(stamp(30, 3)));
        assert!(!rule.poll(stamp(30, 3)));
    }
}
