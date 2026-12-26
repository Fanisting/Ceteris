//! Image paste on Ceteris Link panes (ADR-062, `features/image-paste-remote.md`).
//!
//! Client: a screenshot pasted into a remote pane goes to the host (PNG, or
//! JPEG quality 90 when the PNG is over 5 MB) and the path the host answers
//! with is typed as a paste, no Enter. "Uploading the image" shows after
//! 150 ms (`view/ceteris_link.rs` draws it).
//!
//! Host: the pane's own view saves the image exactly where its own paste
//! would go (temp file, its WSL path, or an SFTP upload for SSH) and keeps it
//! in the pane's attachments, so the 128 MiB budget and the cleanup after the
//! agent's turn work as for a local paste.
//!
//! Do not type anything on the host; the client types the path, so type
//! ahead and the paste guard see it like any other paste.

use std::io::Write as _;
use std::time::Duration;

use gpui::{Context, Task, Window};

use super::lifetime::{Attachment, ImageOwner};
use super::{ImageTarget, StagedImage, TerminalView, ui_language};
use crate::ceteris::link::connections;
use crate::ceteris::remote_paste::{self, PasteImage};
use crate::gpui_shell::toast::{self, ToastKind};
use crate::i18n::Message;

/// The host answers within the command timeout; this is only a backstop.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(40);

impl TerminalView {
    /// Client side: sends a pasted image to the host of this Link pane.
    pub(super) fn ceteris_link_paste_image(
        &mut self,
        bytes: Vec<u8>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((host, remote)) = connections::remote_of(self.pane_id) else { return };
        if self.image_paste.pending {
            toast::toast(
                window,
                cx,
                ToastKind::Warning,
                ui_language().text(Message::CommonImagePasteBusy),
            );
            return;
        }
        let Some(connection) = connections::get(&host) else {
            let text =
                ui_language().format(Message::CeterisLinkImageNotConnected, &[("host", &host)]);
            toast::toast(window, cx, ToastKind::Warning, text);
            return;
        };
        self.image_paste.pending = true;
        super::super::ceteris_link::start_image_pill(self.pane_id, cx);
        let (sender, receiver) = futures::channel::oneshot::channel();
        let spawned =
            std::thread::Builder::new().name("ceteris-link-paste-image".into()).spawn(move || {
                let result = super::super::super::inline_image::clipboard_png(&bytes)
                    .and_then(|png| remote_paste::fit(png, remote))
                    .and_then(|image| {
                        connection
                            .paste_image(remote, &image.bytes, image.extension)
                            .recv_timeout(ANSWER_TIMEOUT)
                            .map_err(|_| "the host did not answer".to_owned())?
                    })
                    .and_then(|path| {
                        path.as_str()
                            .filter(|path| !path.chars().any(char::is_control))
                            .map(str::to_owned)
                            .ok_or_else(|| {
                                format!("the host answered with an unusable path: {path}")
                            })
                    });
                let _ = sender.send(result);
            });
        if let Err(error) = spawned {
            log::error!("link pane {}: cannot start the image paste thread: {error}", self.pane_id);
            self.image_paste.pending = false;
            super::super::ceteris_link::stop_image_pill(self.pane_id, cx);
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let result =
                receiver.await.unwrap_or_else(|_| Err("the image paste stopped".to_owned()));
            let _ = this.update_in(cx, |view, window, cx| {
                view.image_paste.pending = false;
                super::super::ceteris_link::stop_image_pill(view.pane_id, cx);
                match result {
                    Ok(path) => view.paste_now_impl(&path, false, cx),
                    Err(error) => {
                        log::warn!("link pane {}: image paste failed: {error}", view.pane_id);
                        let text = ui_language()
                            .format(Message::CommonImagePasteFailed, &[("error", &error)]);
                        toast::toast(window, cx, ToastKind::Warning, text);
                    },
                }
            });
        })
        .detach();
    }

    /// Host side: saves an image a Link client pasted into this pane and
    /// returns the path to type. Errors name the reason for the client user.
    pub(crate) fn ceteris_link_stage_image(
        &mut self,
        bytes: Vec<u8>,
        extension: &'static str,
        cx: &mut Context<Self>,
    ) -> Task<Result<String, String>> {
        self.image_paste.attachments.forget_disconnected_files();
        if self.session.is_none() || self.exited.is_some() {
            return Task::ready(Err("the tab's program has exited on the host".into()));
        }
        if bytes.len() > self.image_paste.attachments.remaining() {
            return Task::ready(Err(
                "the tab on the host holds 128 MiB of pasted images already".into()
            ));
        }
        let target = self.image_target();
        let connection = self
            .session
            .as_ref()
            .and_then(|session| session.remote_connection.lock().ok()?.clone());
        if matches!(target, ImageTarget::Ssh(_))
            && (connection.is_none() || self.ready_ssh_destination().is_none())
        {
            return Task::ready(Err("the SSH tab on the host is not connected".into()));
        }
        let pane_id = self.pane_id;
        let work =
            cx.background_executor().spawn(stage(target, connection, bytes, extension, pane_id));
        cx.spawn(async move |view, cx| {
            let staged = work.await?;
            view.update(cx, |view, _| {
                let owner = if view
                    .running_program
                    .as_deref()
                    .and_then(crate::ai_agents::AgentKind::parse)
                    .is_some()
                {
                    ImageOwner::AgentDraft
                } else if view.command_running && !view.command_running_disproved {
                    ImageOwner::Shell
                } else {
                    ImageOwner::Draft
                };
                view.image_paste.attachments.push(staged.attachment, owner);
            })
            .map_err(|_| "the tab closed on the host".to_owned())?;
            Ok(staged.path)
        })
    }
}

/// Saves bytes already fitted by the client: no second PNG to JPEG pass.
async fn stage(
    target: ImageTarget,
    connection: Option<crate::ssh_session::PaneConnection>,
    bytes: Vec<u8>,
    extension: &'static str,
    pane_id: u64,
) -> Result<StagedImage, String> {
    let size = bytes.len();
    if let ImageTarget::Ssh(_) = target {
        let connection = connection.ok_or("SSH pane connection closed")?;
        let owner = connection.clone();
        let (sender, receiver) = futures::channel::oneshot::channel();
        let image = PasteImage { bytes, extension, tab: pane_id };
        crate::ssh_sftp::upload_clipboard_image_on_pane(connection, image, move |result| {
            let staged = result.map(|path| StagedImage {
                attachment: Attachment::remote(path.clone(), owner, size),
                path,
            });
            let _ = sender.send(staged);
        });
        return receiver.await.map_err(|_| "image upload stopped".to_owned())?;
    }
    let mut file = tempfile::Builder::new()
        .prefix("pebrel-paste-")
        .suffix(&format!(".{extension}"))
        .tempfile()
        .map_err(|error| format!("cannot create a temp file for the image: {error}"))?;
    file.write_all(&bytes).map_err(|error| format!("cannot write the image: {error}"))?;
    let file = file.into_temp_path();
    let path = match target {
        ImageTarget::Host => file.to_str().ok_or("image path is not UTF-8")?.to_owned(),
        ImageTarget::Wsl(distro) => super::wsl_image_path(distro.as_deref(), &file)?,
        ImageTarget::Ssh(_) => unreachable!("handled above"),
    };
    Ok(StagedImage { path, attachment: Attachment::local(file, size) })
}
