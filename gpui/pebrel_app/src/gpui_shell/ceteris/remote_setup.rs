//! Remote setup guide (ADR-032): Ceteris has no AI assistant of its own, so
//! it hands the setup of SSH to the user's own agent. It asks once, then opens
//! a tab with the main agent and types a one-line prompt that points at a
//! shipped guide (`guides/remote-setup-{host,client}.md`). The prompt is
//! typed, never sent: the user reads it and presses Enter.
//!
//! Key design:
//! - The guides are compiled into the exe and written to `guides/` in the data
//!   folder when used, so the agent gets a real file without packaging steps.
//! - Asked when the user switches the sidebar to Remote while nothing remote
//!   exists yet (no SSH host, no remote folder) and the question was never
//!   answered. Afterwards the Ceteris settings page keeps the entry.
//!
//! Do not put guide text in the prompt; the agent reads the file.

use std::path::PathBuf;

use gpui::{App, Context, IntoElement as _, ParentElement as _, Styled as _, Window};

use crate::gpui_shell::prelude::*;
use crate::i18n::{Message, UiLanguage};
use pebrel_settings::ceteris::remote::RemoteSettings;

const HOST_GUIDE: &str = include_str!("../../../guides/remote-setup-host.md");
const CLIENT_GUIDE: &str = include_str!("../../../guides/remote-setup-client.md");

/// Host: let other machines connect here. Client: connect this machine to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Host,
    Client,
}

impl Role {
    fn file(self) -> (&'static str, &'static str) {
        match self {
            Self::Host => ("remote-setup-host.md", HOST_GUIDE),
            Self::Client => ("remote-setup-client.md", CLIENT_GUIDE),
        }
    }
}

/// The one-line prompt typed into the agent tab (port of `buildRemoteSetupPrompt`).
pub(crate) fn prompt(role: Role, guide: &str, language: UiLanguage) -> String {
    let path = guide.replace('"', "");
    if language == UiLanguage::ZhCn {
        let goal = match role {
            Role::Host => {
                "帮我把这台电脑设置成可以用 SSH 连进来的主机,让我的其他电脑能在这里开终端。"
            },
            Role::Client => "帮我把这台电脑通过 SSH 连到另一台电脑,好在 Ceteris 里打开它的终端。",
        };
        return format!(
            "{goal}这台电脑是 Windows。先读 \"{path}\" 这份指南,然后一步一步带我做:\
             先检查已经配好的部分,缺什么就帮我装,只问我你自己查不到的事,改动系统前先征得我同意。用中文和我交流。"
        );
    }
    let goal = match role {
        Role::Host => {
            "Help me set up SSH access to this machine so my other machines can open terminals here."
        },
        Role::Client => {
            "Help me connect this machine to another machine over SSH so I can open its terminals in Ceteris."
        },
    };
    format!(
        "{goal} This machine runs Windows. First read the guide at \"{path}\", then walk me through it step by step: \
         check what is already in place, install what is missing, ask me only what you cannot find out yourself, \
         and get my okay before changing anything. Talk to me in English."
    )
}

/// Writes the guide for `role` into `dir` (when it differs) and returns its path.
fn write_guide(dir: &std::path::Path, role: Role) -> std::io::Result<PathBuf> {
    let (name, text) = role.file();
    let path = dir.join(name);
    if std::fs::read_to_string(&path).ok().as_deref() != Some(text) {
        std::fs::create_dir_all(dir)?;
        crate::atomic_file::write(&path, text.as_bytes())?;
    }
    Ok(path)
}

/// Whether the one-time question should come up now.
pub(crate) fn should_ask(cx: &mut App) -> bool {
    let seen =
        crate::gpui_shell::config::ceteris(cx).map(|ceteris| ceteris.remote.setup_guide_seen);
    if seen != Some(false) {
        return false;
    }
    let has_remote_folder = super::folder_store::get(cx)
        .folders
        .bookmarks()
        .iter()
        .any(|bookmark| bookmark.is_remote());
    let path = crate::display::nebula_data_dir().join("ssh_profiles.json");
    let has_host = match crate::ssh_profiles::SshProfiles::load(&path) {
        Ok(profiles) => !profiles.profiles().is_empty(),
        Err(error) => {
            log::warn!("remote setup: cannot read {}: {error}", path.display());
            true
        },
    };
    !has_remote_folder && !has_host
}

fn mark_seen(cx: &mut App) {
    if let Err(error) =
        super::profile::persist(&[(RemoteSettings::SETUP_GUIDE_SEEN_KEY, "1".into())], cx)
    {
        log::warn!("remote setup: cannot save that the question was answered: {error}");
    }
}

/// Asks once whether the user's agent should set up remote access.
pub(crate) fn ask(window: &mut Window, cx: &mut App) {
    let language = crate::gpui_shell::config::ui_language(cx);
    window.open_dialog(cx, move |dialog, window, _| {
        let pick = |role: Role, id: &'static str, label: Message| {
            Button::new(id).label(language.text(label)).small().on_click(move |_, window, cx| {
                window.close_dialog(cx);
                mark_seen(cx);
                start(role, cx);
            })
        };
        confirm_dialog(
            dialog,
            window,
            language.text(Message::CeterisRemoteSetupTitle),
            language.text(Message::CeterisRemoteSetupDescription),
            language.text(Message::CeterisRemoteSetupLater),
            language.text(Message::CommonCancel),
            ButtonVariant::Secondary,
        )
        .child(
            h_flex()
                .gap_2()
                .child(pick(
                    Role::Client,
                    "ceteris-remote-setup-client",
                    Message::CeterisRemoteSetupClient,
                ))
                .child(pick(
                    Role::Host,
                    "ceteris-remote-setup-host",
                    Message::CeterisRemoteSetupHost,
                )),
        )
        .on_ok(|_, _, cx| {
            mark_seen(cx);
            true
        })
    });
}

/// Opens the main agent in the active window and types the guide prompt.
pub(crate) fn start(role: Role, cx: &mut App) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let guide = match write_guide(&crate::display::nebula_data_dir().join("guides"), role) {
        Ok(path) => path,
        Err(error) => {
            log::warn!("remote setup: cannot write the guide: {error}");
            return;
        },
    };
    let text = prompt(role, &guide.to_string_lossy(), language);
    let scan = cx
        .background_executor()
        .spawn(async { crate::ceteris::agent_versions::System::installed() });
    cx.spawn(async move |cx| {
        let installed: Vec<&'static str> =
            scan.await.into_iter().filter(|(_, on)| *on).map(|(id, _)| id).collect();
        cx.update(|cx| {
            let command = super::profile::main_agent(&installed, cx)
                .or_else(|| installed.first().map(|id| (*id).to_owned()))
                .and_then(|id| crate::ceteris::agent_versions::find_spec(&id))
                .map(|spec| spec.command);
            let Some((handle, workspace)) = super::agent_updates::active_workspace(cx) else {
                return;
            };
            let _ = handle.update(cx, |_, window, cx| {
                let Some(command) = command else {
                    let message = language.text(Message::CeterisRemoteSetupNoAgent);
                    crate::gpui_shell::toast::toast(
                        window,
                        cx,
                        crate::gpui_shell::toast::ToastKind::Warning,
                        message,
                    );
                    return;
                };
                let folder = workspace
                    .read(cx)
                    .active_terminal_view()
                    .and_then(|view| view.read(cx).local_cwd());
                match workspace.update(cx, |w, cx| {
                    w.ceteris_open_terminal(folder.clone(), Some(command.to_owned()), window, cx)
                }) {
                    Ok(view) => view.update(cx, |view, cx| {
                        view.type_when_agent_ready(
                            command.to_owned(),
                            text.clone(),
                            false,
                            window,
                            cx,
                        )
                    }),
                    Err(error) => log::warn!("remote setup: cannot open the agent tab: {error}"),
                }
            });
        });
    })
    .detach();
}

/// Settings rows: the guide stays reachable after the one-time question.
pub(crate) fn rows(
    pane: &mut crate::gpui_shell::settings_pane::SettingsPane,
    _: &mut Window,
    cx: &mut Context<crate::gpui_shell::settings_pane::SettingsPane>,
) -> Vec<gpui::AnyElement> {
    let language = crate::gpui_shell::config::ui_language(cx);
    let buttons = h_flex()
        .gap_1()
        .child(
            Button::new("ceteris-remote-setup-client-row")
                .small()
                .outline()
                .label(language.text(Message::CeterisRemoteSetupClient))
                .on_click(|_, _, cx| start(Role::Client, cx)),
        )
        .child(
            Button::new("ceteris-remote-setup-host-row")
                .small()
                .outline()
                .label(language.text(Message::CeterisRemoteSetupHost))
                .on_click(|_, _, cx| start(Role::Host, cx)),
        );
    let row = pane
        .row(
            language.text(Message::CeterisRemoteSetupTitle),
            language.text(Message::CeterisRemoteSetupRow),
            buttons,
            cx,
        )
        .into_any_element();
    vec![
        pane.group(language.text(Message::CeterisRemoteSetupGroup), cx)
            .child(row)
            .into_any_element(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_are_one_line_and_name_the_guide() {
        for language in [UiLanguage::EnUs, UiLanguage::ZhCn] {
            for role in [Role::Host, Role::Client] {
                let text = prompt(role, r#"C:\data\guides\x"y.md"#, language);
                assert!(!text.contains('\n'));
                assert!(text.contains(r#""C:\data\guides\xy.md""#));
            }
        }
        assert!(prompt(Role::Host, "g", UiLanguage::EnUs).starts_with("Help me set up SSH access"));
    }

    #[test]
    fn guides_are_written_once_and_kept_current() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_guide(dir.path(), Role::Client).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), CLIENT_GUIDE);
        std::fs::write(&path, "old").unwrap();
        write_guide(dir.path(), Role::Client).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), CLIENT_GUIDE);
        assert!(HOST_GUIDE.contains("Settings → SSH"));
    }
}
