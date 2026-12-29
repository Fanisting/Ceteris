//! The folder picker for remote folders (Electron `RemoteFolderPicker.tsx`):
//! pick a saved SSH server, browse its folders over SFTP and add one to the
//! folder list. Paths are clicked, not typed; only when the server cannot be
//! reached may the path be typed, so a folder can still be added offline.
//!
//! Key design:
//! - Browsing is a user action: it passes the failure cache and may show
//!   login prompts, which go to this window (`ssh_prompt::PromptOrigin`).
//! - Each listing carries a generation; a late answer for a folder the user
//!   already left is dropped.
//!
//! Do not open terminal tabs here; adding a folder only changes the list.

use gpui::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div, px,
};

use super::folder_store;
use crate::ceteris::remote_access::RemoteEntry;
use crate::gpui_shell::prelude::*;
use crate::i18n::Message;
use crate::ssh_prompt::PromptOrigin;

#[derive(Clone)]
struct Server {
    id: String,
    label: String,
    destination: String,
    start: String,
}

pub(crate) struct RemotePicker {
    servers: Vec<Server>,
    server: Option<usize>,
    path: String,
    entries: Vec<RemoteEntry>,
    loading: bool,
    error: Option<String>,
    generation: u64,
    typed: Entity<InputState>,
    origin: PromptOrigin,
}

impl RemotePicker {
    fn new(servers: Vec<Server>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            servers,
            server: None,
            path: String::new(),
            entries: Vec::new(),
            loading: false,
            error: None,
            generation: 0,
            typed: cx.new(|cx| InputState::new(window, cx)),
            origin: PromptOrigin::window(window.window_handle().window_id().as_u64()),
        }
    }

    fn pick_server(&mut self, index: usize, cx: &mut Context<Self>) {
        self.server = Some(index);
        let start = self.servers[index].start.clone();
        self.load(start, cx);
    }

    fn load(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(server) = self.server.map(|index| self.servers[index].destination.clone()) else {
            return;
        };
        self.generation += 1;
        let generation = self.generation;
        self.loading = true;
        self.error = None;
        let origin = self.origin;
        let (sender, receiver) = tokio::sync::oneshot::channel();
        match crate::ssh_session::runtime() {
            Ok(runtime) => {
                runtime.spawn(async move {
                    let listed =
                        crate::ceteris::remote_access::list_folders(&server, &path, origin).await;
                    let _ = sender.send(listed);
                });
            },
            Err(error) => {
                self.loading = false;
                self.error = Some(error.to_string());
                cx.notify();
                return;
            },
        }
        cx.spawn(async move |this, cx| {
            let listed = receiver.await;
            let _ = this.update(cx, |picker, cx| {
                if picker.generation != generation {
                    return;
                }
                picker.loading = false;
                match listed {
                    Ok(Ok((resolved, entries))) => {
                        picker.path = resolved;
                        picker.entries = entries;
                    },
                    Ok(Err(error)) => picker.error = Some(error),
                    Err(_) => picker.error = Some("the folder listing stopped".into()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn parent(&self) -> Option<String> {
        parent_of(&self.path)
    }

    /// The server and folder the Add button adds: the folder shown, or the
    /// typed path when the server could not be reached.
    fn choice(&self, cx: &gpui::App) -> Option<(String, String)> {
        let server = self.servers.get(self.server?)?;
        if self.error.is_some() {
            let typed = self.typed.read(cx).value().trim().to_owned();
            return (typed.starts_with('/') || typed.starts_with('~'))
                .then(|| (server.id.clone(), typed));
        }
        (!self.loading && !self.path.is_empty()).then(|| (server.id.clone(), self.path.clone()))
    }
}

/// The folder above `path` on the server, `None` at the root.
fn parent_of(path: &str) -> Option<String> {
    let trimmed = path.trim_end_matches('/');
    let (parent, _) = trimmed.rsplit_once('/')?;
    Some(if parent.is_empty() { "/".into() } else { parent.into() })
}

fn row(
    id: SharedString,
    label: String,
    cx: &mut Context<RemotePicker>,
) -> gpui::Stateful<gpui::Div> {
    let hover = cx.theme().list_hover;
    div()
        .id(id)
        .w_full()
        .h(px(32.0))
        .px_2()
        .flex()
        .items_center()
        .rounded(super::look::item_radius())
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(div().truncate().child(label))
}

impl Render for RemotePicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let language = crate::gpui_shell::config::ui_language(cx);
        let muted = cx.theme().muted_foreground;
        let danger = cx.theme().danger;
        let mut body = div().w_full().flex().flex_col().gap_2();
        if self.servers.is_empty() {
            return body.child(
                div().text_color(muted).child(language.text(Message::CeterisRemotePickerNoServers)),
            );
        }
        let Some(index) = self.server else {
            body = body.child(
                div()
                    .text_color(muted)
                    .child(language.text(Message::CeterisRemotePickerChooseServer)),
            );
            let mut list = div()
                .id("ceteris-remote-servers")
                .flex()
                .flex_col()
                .max_h(px(320.0))
                .overflow_y_scroll();
            for (index, server) in self.servers.iter().enumerate() {
                let label = format!("{}  ·  {}", server.label, server.destination);
                list = list.child(
                    row(format!("ceteris-remote-server-{index}").into(), label, cx).on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |picker, _, _, cx| picker.pick_server(index, cx)),
                    ),
                );
            }
            return body.child(list);
        };
        let server = &self.servers[index];
        body = body.child(div().text_sm().text_color(muted).child(format!(
            "{}  ·  {}",
            server.label,
            if self.path.is_empty() { "~" } else { &self.path }
        )));
        if self.loading {
            return body.child(
                div()
                    .text_color(muted)
                    .child(language.text(Message::CeterisRemotePickerConnecting)),
            );
        }
        if let Some(error) = &self.error {
            let start = server.start.clone();
            return body
                .child(div().text_color(danger).child(error.clone()))
                .child(
                    div()
                        .text_color(muted)
                        .child(language.text(Message::CeterisRemotePickerTypePath)),
                )
                .child(Input::new(&self.typed).w_full())
                .child(
                    Button::new("ceteris-remote-retry")
                        .label(language.text(Message::CeterisRemotePickerRetry))
                        .small()
                        .on_click(
                            cx.listener(move |picker, _, _, cx| picker.load(start.clone(), cx)),
                        ),
                );
        }
        let mut list = div()
            .id("ceteris-remote-folders")
            .flex()
            .flex_col()
            .max_h(px(320.0))
            .overflow_y_scroll();
        if let Some(parent) = self.parent() {
            list = list.child(row("ceteris-remote-up".into(), "..".into(), cx).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |picker, _, _, cx| picker.load(parent.clone(), cx)),
            ));
        }
        for (index, entry) in self.entries.iter().enumerate() {
            let path = entry.path.clone();
            list = list.child(
                row(
                    format!("ceteris-remote-folder-{index}").into(),
                    format!("{}/", entry.name),
                    cx,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |picker, _, _, cx| picker.load(path.clone(), cx)),
                ),
            );
        }
        if self.entries.is_empty() {
            list = list.child(
                div()
                    .px_2()
                    .text_color(muted)
                    .child(language.text(Message::CeterisRemotePickerEmpty)),
            );
        }
        body.child(list)
    }
}

fn servers() -> Result<Vec<Server>, String> {
    let path = crate::display::nebula_data_dir().join("ssh_profiles.json");
    let profiles = crate::ssh_profiles::SshProfiles::load(&path)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let labels = profiles.labels();
    // The same hosts as the SSH list, so an alias that only exists in
    // `~/.ssh/config` can be browsed too.
    Ok(crate::gpui_shell::ssh_hosts::SshHostLists::load()
        .merged()
        .into_iter()
        .filter(|host| !host.starts_with(crate::serial_session::SCHEME))
        .map(|host| {
            let extras = profiles.for_destination(&host).ceteris;
            Server {
                id: crate::ceteris::remote_profile::profile_id(&host, &extras).to_owned(),
                label: labels.get(&host).cloned().unwrap_or_else(|| host.clone()),
                start: extras.default_remote_cwd.unwrap_or_else(|| "~".into()),
                destination: host,
            }
        })
        .collect())
}

/// Saved SSH servers as (profile id, label), for the title bar badge menu.
pub(crate) fn server_labels() -> Result<Vec<(String, String)>, String> {
    Ok(servers()?.into_iter().map(|server| (server.id, server.label)).collect())
}

/// Opens the picker in `window`; Add puts the folder in the list.
pub(crate) fn open(window: &mut Window, cx: &mut gpui::App) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let servers = match servers() {
        Ok(servers) => servers,
        Err(error) => {
            let text =
                language.format(Message::CeterisRemoteProfilesUnreadable, &[("error", &error)]);
            crate::gpui_shell::toast::toast(
                window,
                cx,
                crate::gpui_shell::toast::ToastKind::Warning,
                text,
            );
            return;
        },
    };
    let picker = cx.new(|cx| RemotePicker::new(servers, window, cx));
    window.open_dialog(cx, move |dialog, window, _| {
        let chosen = picker.clone();
        confirm_dialog(
            dialog,
            window,
            language.text(Message::CeterisRemotePickerTitle),
            language.text(Message::CeterisRemotePickerDescription),
            language.text(Message::CeterisRemotePickerAdd),
            language.text(Message::CommonCancel),
            ButtonVariant::Primary,
        )
        .child(picker.clone())
        .on_ok(move |_, window, cx| {
            let Some((profile, path)) = chosen.read(cx).choice(cx) else { return false };
            let now = crate::ceteris::folders::now_ms();
            folder_store::mutate(window, cx, move |folders| {
                folders.ensure_remote(&profile, &path, now).map(|_| ())
            });
            true
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_walks_up_to_the_root() {
        assert_eq!(parent_of("/srv/app").as_deref(), Some("/srv"));
        assert_eq!(parent_of("/srv/").as_deref(), Some("/"));
        assert_eq!(parent_of("/"), None);
    }
}
