//! The agent extension setup UI (Ceteris ADR-041): the one-time card on first start and
//! the rows on the Ceteris settings page. The rules (names, paths, the Codex table, the
//! install line) live in `crate::ceteris::extensions`.
//!
//! Key design:
//! - The card opens once, after the first window of a start shows, while
//!   `ceteris_extensions_setup_seen` is off. Set up and Later both turn it on, so it never
//!   comes back by itself; the settings page reopens it.
//! - It waits for the main agent card (ADR-042, `profile.rs`): it opens when that card has
//!   been answered, or at once when no agent is installed (that card is not shown then).
//! - Items are ticked in advance for the agents this machine has run.
//! - Set up writes the Codex table at once and, for Claude Code, opens a PowerShell tab
//!   with the install line typed and not run. The Enter is the user's consent.
//! - The card and the rows find the workspace through the window's root view, so they
//!   need no handle threaded through the settings pane.
//!
//! Do not press Enter for the user, and do not run `claude` or `codex` from here.

use std::collections::HashSet;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement as _, ParentElement as _,
    Styled as _, Window, div,
};

use crate::ceteris::extensions::{self as rules, SetupItem};
use crate::display::ToastKind;
use crate::gpui_shell::prelude::*;
use crate::gpui_shell::settings_pane::SettingsPane;
use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::i18n::Message;
use pebrel_settings::ceteris::extensions::ExtensionSettings;

/// The ticks of an open card.
struct SetupState {
    selected: HashSet<SetupItem>,
}

/// Holds the settings observer while the card waits for the main agent card.
struct WaitingForMainAgent(#[allow(dead_code)] gpui::Subscription);

impl gpui::Global for WaitingForMainAgent {}

fn main_agent_asked(cx: &App) -> bool {
    crate::gpui_shell::config::ceteris(cx).is_some_and(|ceteris| ceteris.profile.main_agent_asked)
}

fn open_in(handle: gpui::AnyWindowHandle, cx: &mut App) {
    if let Err(error) = handle.update(cx, |_, window, cx| open_setup_card(window, cx)) {
        log::warn!("ceteris extensions: the first window closed before the setup card ({error})");
    }
}

/// Opens the card after the first window shows, unless it was answered before. Waits for
/// the main agent card the same way `profile::start` decides to show it.
pub(crate) fn first_start(workspace: &Entity<NebulaWorkspace>, cx: &mut App) {
    if pebrel_settings::RuntimeSettings::load().ceteris.extensions.setup_seen {
        return;
    }
    let handle = workspace.read(cx).ceteris_window_handle();
    if main_agent_asked(cx) {
        cx.defer(move |cx| open_in(handle, cx));
        return;
    }
    let scan = cx
        .background_executor()
        .spawn(async { crate::ceteris::agent_versions::System::installed() });
    cx.spawn(async move |cx| {
        let any_installed = scan.await.into_iter().any(|(_, on)| on);
        cx.update(|cx| {
            if !any_installed || main_agent_asked(cx) {
                open_in(handle, cx);
                return;
            }
            let subscription =
                cx.observe_global::<crate::gpui_shell::config::Settings>(move |cx| {
                    if main_agent_asked(cx) && cx.has_global::<WaitingForMainAgent>() {
                        cx.remove_global::<WaitingForMainAgent>();
                        cx.defer(move |cx| open_in(handle, cx));
                    }
                });
            cx.set_global(WaitingForMainAgent(subscription));
        });
    })
    .detach();
}

/// The workspace of the window, when its root view is one.
fn workspace_in(window: &Window, cx: &App) -> Option<Entity<NebulaWorkspace>> {
    let root = window.root::<gpui_component::Root>().flatten()?;
    root.read(cx).view().clone().downcast::<NebulaWorkspace>().ok()
}

fn mark_seen(cx: &mut App) {
    if let Err(error) = super::profile::persist(
        &[(ExtensionSettings::SETUP_SEEN_KEY, ExtensionSettings::answered_value())],
        cx,
    ) {
        log::error!("ceteris extensions: cannot save that the setup card was answered: {error}");
    }
}

fn item_text(item: SetupItem) -> (Message, Message) {
    match item {
        SetupItem::ClaudeTabs => {
            (Message::CeterisExtensionsClaudeTabsTitle, Message::CeterisExtensionsClaudeTabsDetail)
        },
        SetupItem::CodexTabs => {
            (Message::CeterisExtensionsCodexTabsTitle, Message::CeterisExtensionsCodexTabsDetail)
        },
    }
}

fn warn(window: &mut Window, cx: &mut App, error: &str) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let text = language.format(Message::CeterisExtensionsFailed, &[("error", error)]);
    crate::gpui_shell::toast::toast(window, cx, ToastKind::Warning, text);
}

/// Writes the Codex table for the installed `ceteris-mcp.exe`.
fn write_codex_entry() -> Result<rules::CodexStatus, String> {
    let home = rules::codex_home().ok_or("Cannot find the home folder for Codex's config")?;
    rules::install_codex_block(&home, &rules::mcp_exe()?)
}

/// Opens a PowerShell tab in this window's workspace with `line` typed, not run.
fn type_line(line: String, window: &mut Window, cx: &mut App) -> Result<(), String> {
    let workspace = workspace_in(window, cx)
        .ok_or("This window has no terminal workspace; open Ceteris's main window and retry")?;
    workspace.update(cx, |workspace, cx| workspace.type_into_new_powershell(line, window, cx))?;
    Ok(())
}

/// Runs the selected items. Returns the first error; earlier items stay done.
fn set_up(selected: &HashSet<SetupItem>, window: &mut Window, cx: &mut App) -> Result<(), String> {
    if selected.contains(&SetupItem::CodexTabs) {
        write_codex_entry()?;
    }
    if selected.contains(&SetupItem::ClaudeTabs) {
        type_line(rules::claude_install_line(&rules::marketplace_dir()?), window, cx)?;
    }
    Ok(())
}

/// Shows the setup card in `window`.
pub(crate) fn open_setup_card(window: &mut Window, cx: &mut App) {
    let claude = rules::claude_home();
    let codex = rules::codex_home();
    let selected = rules::preselected(claude.as_deref(), codex.as_deref()).into_iter().collect();
    let state = cx.new(|_| SetupState { selected });
    window.open_dialog(cx, move |dialog, window, cx| {
        let language = crate::gpui_shell::config::ui_language(cx);
        let chosen = state.read(cx).selected.clone();
        let mut list = v_flex().gap_3().pt_2();
        for (group, items) in [
            (Message::CeterisExtensionsGroupClaude, [SetupItem::ClaudeTabs]),
            (Message::CeterisExtensionsGroupCodex, [SetupItem::CodexTabs]),
        ] {
            list = list.child(div().text_sm().font_semibold().child(language.text(group)));
            for item in items {
                let (title, detail) = item_text(item);
                let toggle = state.clone();
                list = list.child(
                    v_flex()
                        .gap_1()
                        .child(
                            Checkbox::new(match item {
                                SetupItem::ClaudeTabs => "ceteris-setup-claude-tabs",
                                SetupItem::CodexTabs => "ceteris-setup-codex-tabs",
                            })
                            .label(language.text(title))
                            .checked(chosen.contains(&item))
                            .on_click(
                                move |checked: &bool, window, cx| {
                                    toggle.update(cx, |state, _| {
                                        if *checked {
                                            state.selected.insert(item);
                                        } else {
                                            state.selected.remove(&item);
                                        }
                                    });
                                    window.refresh();
                                },
                            ),
                        )
                        .child(
                            div()
                                .pl_6()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(language.text(detail)),
                        ),
                );
            }
        }
        if chosen.contains(&SetupItem::ClaudeTabs) {
            list = list.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(language.text(Message::CeterisExtensionsTerminalNote)),
            );
        }
        let run = state.clone();
        crate::gpui_shell::prelude::confirm_dialog(
            dialog,
            window,
            language.text(Message::CeterisExtensionsCardTitle),
            language.text(Message::CeterisExtensionsCardBody),
            language.text(Message::CeterisExtensionsSetUp),
            language.text(Message::CeterisExtensionsLater),
            ButtonVariant::Primary,
        )
        .child(list)
        .on_ok(move |_, window, cx| {
            let selected = run.read(cx).selected.clone();
            mark_seen(cx);
            match set_up(&selected, window, cx) {
                Ok(()) => {
                    if !selected.contains(&SetupItem::ClaudeTabs) && !selected.is_empty() {
                        let language = crate::gpui_shell::config::ui_language(cx);
                        crate::gpui_shell::toast::toast(
                            window,
                            cx,
                            ToastKind::Success,
                            language.text(Message::CeterisExtensionsDone),
                        );
                    }
                },
                Err(error) => warn(window, cx, &error),
            }
            true
        })
        .on_cancel(|_, _, cx| {
            mark_seen(cx);
            true
        })
    });
}

fn status_text(language: crate::display::UiLanguage, message: Message) -> AnyElement {
    div().text_sm().child(language.text(message)).into_any_element()
}

/// Rows on the Ceteris settings page.
pub(crate) fn rows(
    pane: &mut SettingsPane,
    _window: &mut Window,
    cx: &mut Context<SettingsPane>,
) -> Vec<AnyElement> {
    let language = crate::gpui_shell::config::ui_language(cx);
    let claude = rules::claude_home();
    let installed = claude.as_deref().is_some_and(rules::plugin_installed);
    let claude_status = match claude.as_deref() {
        _ if installed => Message::CeterisExtensionsInstalled,
        Some(home) if home.is_dir() => Message::CeterisExtensionsNotInstalled,
        _ => Message::CeterisExtensionsNoClaude,
    };
    let claude_button = Button::new("ceteris-extensions-claude")
        .small()
        .label(language.text(if installed {
            Message::CeterisExtensionsTypeUpdate
        } else {
            Message::CeterisExtensionsTypeInstall
        }))
        .on_click(cx.listener(move |_, _, window, cx| {
            let line = if installed {
                Ok(rules::claude_update_line())
            } else {
                rules::marketplace_dir().map(|dir| rules::claude_install_line(&dir))
            };
            if let Err(error) = line.and_then(|line| type_line(line, window, cx)) {
                warn(window, cx, &error);
            }
        }));
    let codex_status = rules::codex_home()
        .ok_or_else(|| "Cannot find the home folder for Codex's config".to_owned())
        .and_then(|home| rules::codex_status(&home));
    let codex_message = match &codex_status {
        Ok(status) if status.configured => Message::CeterisExtensionsConfigured,
        Ok(_) => Message::CeterisExtensionsNotConfigured,
        Err(_) => Message::CeterisExtensionsUnreadable,
    };
    let codex_button = Button::new("ceteris-extensions-codex")
        .small()
        .label(language.text(Message::CeterisExtensionsWriteCodex))
        .on_click(cx.listener(|_, _, window, cx| {
            let language = crate::gpui_shell::config::ui_language(cx);
            match write_codex_entry() {
                Ok(status) => crate::gpui_shell::toast::toast(
                    window,
                    cx,
                    ToastKind::Success,
                    language.format(
                        Message::CeterisExtensionsCodexWritten,
                        &[("path", &status.config_path.display().to_string())],
                    ),
                ),
                Err(error) => warn(window, cx, &error),
            }
            cx.notify();
        }));
    let open_button = Button::new("ceteris-extensions-open-list")
        .small()
        .label(language.text(Message::CeterisExtensionsOpenList))
        .on_click(cx.listener(|_, _, window, cx| open_setup_card(window, cx)));
    let control = |status: AnyElement, button: Button| {
        h_flex().gap_3().items_center().child(status).child(button).into_any_element()
    };
    vec![
        pane.row(
            language.text(Message::CeterisExtensionsClaudeRow),
            language.text(Message::CeterisExtensionsClaudeRowHelp),
            control(status_text(language, claude_status), claude_button),
            cx,
        )
        .into_any_element(),
        pane.row(
            language.text(Message::CeterisExtensionsCodexRow),
            language.text(Message::CeterisExtensionsCodexRowHelp),
            control(status_text(language, codex_message), codex_button),
            cx,
        )
        .into_any_element(),
        pane.row(
            language.text(Message::CeterisExtensionsListRow),
            language.text(Message::CeterisExtensionsListRowHelp),
            open_button,
            cx,
        )
        .into_any_element(),
    ]
}
