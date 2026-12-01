//! First start cards of `main-agent` (ADR-042) and `user-name` (ADR-052),
//! and the Fintuner shortcut (`fintuner-shortcut`, ADR-024).
//!
//! - Main agent card: lists the installed agents (PATH scan on the
//!   background executor), the most opened one preselected; Continue saves
//!   it and puts it first in quick launch, Later only marks it asked.
//!   [`main_agent`] falls back to the first installed.
//! - User name card, after the main agent card: "What should I call you?"
//!   prefilled with the OS account name, capitalised; Save or Skip; asked
//!   once. The name ends user facing notices and is never sent to agents.
//! - Fintuner shortcut: opens the main agent in the active tab's folder,
//!   names the tab Fintuner and types the brief once the agent is ready,
//!   without Enter (the user reads and sends it).
//!
//! Cards are bottom right notices in the first window, never modal.
//! Settings writes go through [`persist`], which refreshes the global
//! `Settings` the same way the settings page does.

use gpui::{App, AppContext as _, IntoElement as _, ParentElement as _, Styled as _, div};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputState};
use gpui_component::notification::Notification;
use gpui_component::{Selectable as _, Sizable as _, h_flex, v_flex};
use pebrel_settings::ceteris::profile::{ProfileSettings, clean_user_name};

use crate::ceteris::agent_versions;
use crate::i18n::Message;

struct Marker;

/// Wait after start before the first card, so the window it lands in exists.
const CARD_DELAY: std::time::Duration = std::time::Duration::from_millis(1500);

/// Agents offered as the main agent, in the order of the new tab page.
const MAIN_AGENT_ORDER: &[&str] =
    &["claude-code", "codex", "gemini-cli", "opencode", "github-copilot"];

/// Writes settings keys and refreshes the global `Settings`.
///
/// # Errors
/// The settings file cannot be written.
pub(crate) fn persist(updates: &[(&str, String)], cx: &mut App) -> std::io::Result<()> {
    pebrel_settings::persist_keys(updates)?;
    let runtime = pebrel_settings::RuntimeSettings::load();
    let theme = crate::gpui_shell::theme::resolve_theme_name(
        runtime.theme,
        runtime.follow_system_theme,
        crate::gpui_shell::theme::system_is_light(cx),
    );
    cx.set_global(crate::gpui_shell::config::Settings::load_with_runtime(theme, runtime));
    cx.refresh_windows();
    Ok(())
}

fn persist_logged(updates: &[(&str, String)], cx: &mut App) {
    if let Err(error) = persist(updates, cx) {
        log::warn!(
            "profile: saving {:?} failed: {error}",
            updates.iter().map(|u| u.0).collect::<Vec<_>>()
        );
    }
}

/// The OS account name with a capital first letter (the card's default).
pub(crate) fn os_user_name() -> String {
    let raw = std::env::var("USERNAME").unwrap_or_default();
    let mut chars = raw.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// The main agent's template id: the chosen one, else the first installed.
pub(crate) fn main_agent(installed: &[&'static str], cx: &App) -> Option<String> {
    let chosen = crate::gpui_shell::config::ceteris(cx)
        .map(|c| c.profile.main_agent.clone())
        .unwrap_or_default();
    if !chosen.is_empty() {
        return Some(chosen);
    }
    MAIN_AGENT_ORDER.iter().find(|id| installed.contains(id)).map(|id| (*id).to_owned())
}

/// Shows the cards that were not asked yet. Call once per process.
pub(crate) fn start(cx: &mut App) {
    let Some(profile) = crate::gpui_shell::config::ceteris(cx).map(|c| c.profile.clone()) else {
        log::warn!("profile: settings are not loaded yet; first start cards skipped");
        return;
    };
    if profile.main_agent_asked && profile.user_name_asked {
        return;
    }
    log::info!(
        "profile: first start cards pending (main agent asked={}, name asked={})",
        profile.main_agent_asked,
        profile.user_name_asked
    );
    let scan = cx.background_executor().spawn(async { agent_versions::System::installed() });
    let executor = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        let installed: Vec<&'static str> =
            scan.await.into_iter().filter(|(_, on)| *on).map(|(id, _)| id).collect();
        // Start runs while the first window is being built; show the card
        // once that window is registered and drawn.
        executor.timer(CARD_DELAY).await;
        cx.update(|cx| {
            if !profile.main_agent_asked && !installed.is_empty() {
                main_agent_card(installed, !profile.user_name_asked, cx);
            } else if !profile.user_name_asked {
                user_name_card(cx);
            }
        });
    })
    .detach();
}

/// A workspace window: `cx.windows()` also lists hidden helper windows
/// (residency, quick terminal) where a card would never be seen.
fn first_window(cx: &mut App) -> Option<gpui::AnyWindowHandle> {
    super::agent_updates::active_workspace(cx).map(|(handle, _)| handle)
}

fn main_agent_card(installed: Vec<&'static str>, then_name: bool, cx: &mut App) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let Some(handle) = first_window(cx) else {
        log::warn!("profile: no workspace window for the main agent card");
        return;
    };
    log::info!("profile: main agent card with {installed:?}");
    let mut choices: Vec<&'static str> =
        MAIN_AGENT_ORDER.iter().copied().filter(|id| installed.contains(id)).collect();
    choices.extend(installed.iter().copied().filter(|id| !MAIN_AGENT_ORDER.contains(id)));
    let counts: Vec<u32> =
        choices.iter().map(|id| super::folder_store::usage_count(cx, id)).collect();
    let first = crate::ceteris::main_agent::preselect(&choices, |id| {
        choices.iter().position(|c| *c == id).map_or(0, |at| counts[at])
    })
    .expect("the card is only shown with installed agents");
    let picked = std::rc::Rc::new(std::cell::Cell::new(first));
    let _ = handle.update(cx, |_, window, cx| {
        let note =
            Notification::info(language.text(Message::CeterisProfileMainAgentTitle).to_owned())
                .id1::<Marker>("main-agent")
                .autohide(false)
                .content(move |_, _, cx| {
                    let buttons = choices.iter().enumerate().map(|(index, id)| {
                        let picked = picked.clone();
                        let name = agent_versions::find_spec(id).map_or(*id, |spec| spec.name);
                        Button::new(("ceteris-main-agent", index))
                            .small()
                            .outline()
                            .selected(picked.get() == index)
                            .label(name)
                            .on_click(cx.listener(move |_, _, _, cx| {
                                picked.set(index);
                                cx.notify();
                            }))
                    });
                    let ids = choices.clone();
                    let chosen = picked.clone();
                    let go = Button::new("ceteris-main-agent-continue")
                        .small()
                        .primary()
                        .label(language.text(Message::CeterisProfileContinue))
                        .on_click(cx.listener(move |note, _, window, cx| {
                            note.dismiss(window, cx);
                            let id = ids[chosen.get()].to_owned();
                            cx.defer(move |cx| {
                                persist_logged(
                                    &[
                                        (ProfileSettings::MAIN_AGENT_KEY, id.clone()),
                                        (ProfileSettings::MAIN_AGENT_ASKED_KEY, "1".into()),
                                    ],
                                    cx,
                                );
                                if let Err(error) = super::folder_store::main_agent_first(cx, &id) {
                                    log::warn!("profile: {error}");
                                }
                                if then_name {
                                    user_name_card(cx);
                                }
                            });
                        }));
                    let later = Button::new("ceteris-main-agent-later")
                        .small()
                        .ghost()
                        .label(language.text(Message::CeterisProfileLater))
                        .on_click(cx.listener(move |note, _, window, cx| {
                            note.dismiss(window, cx);
                            cx.defer(move |cx| {
                                persist_logged(
                                    &[(ProfileSettings::MAIN_AGENT_ASKED_KEY, "1".into())],
                                    cx,
                                );
                                if then_name {
                                    user_name_card(cx);
                                }
                            });
                        }));
                    v_flex()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .child(language.text(Message::CeterisProfileMainAgentHint)),
                        )
                        .child(h_flex().flex_wrap().gap_1().children(buttons))
                        .child(h_flex().gap_2().justify_end().child(later).child(go))
                        .into_any_element()
                });
        crate::gpui_shell::toast::push_notification(window, cx, note, None);
        log::info!(
            "profile: card pushed; window now holds {} notices",
            gpui_component::WindowExt::notifications(window, cx).len()
        );
    });
}

fn save_name(raw: &str, cx: &mut App) {
    let name = clean_user_name(raw).unwrap_or_default();
    persist_logged(
        &[
            (ProfileSettings::USER_NAME_KEY, name),
            (ProfileSettings::USER_NAME_ASKED_KEY, "1".into()),
        ],
        cx,
    );
}

fn user_name_card(cx: &mut App) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let Some(handle) = first_window(cx) else {
        log::warn!("profile: no workspace window for the user name card");
        return;
    };
    log::info!("profile: user name card");
    let _ = handle.update(cx, |_, window, cx| {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(os_user_name()));
        let note = Notification::info(language.text(Message::CeterisProfileNameTitle).to_owned())
            .id1::<Marker>("user-name")
            .autohide(false)
            .content(move |_, _, cx| {
                let save_input = input.clone();
                let save = Button::new("ceteris-user-name-save")
                    .small()
                    .primary()
                    .label(language.text(Message::CeterisPromptsSave))
                    .on_click(cx.listener(move |note, _, window, cx| {
                        let raw = save_input.read(cx).value().to_string();
                        note.dismiss(window, cx);
                        cx.defer(move |cx| save_name(&raw, cx));
                    }));
                let skip = Button::new("ceteris-user-name-skip")
                    .small()
                    .ghost()
                    .label(language.text(Message::CeterisProfileSkip))
                    .on_click(cx.listener(|note, _, window, cx| {
                        note.dismiss(window, cx);
                        cx.defer(|cx| {
                            persist_logged(
                                &[(ProfileSettings::USER_NAME_ASKED_KEY, "1".into())],
                                cx,
                            )
                        });
                    }));
                v_flex()
                    .gap_2()
                    .child(Input::new(&input))
                    .child(h_flex().gap_2().justify_end().child(skip).child(save))
                    .into_any_element()
            });
        crate::gpui_shell::toast::push_notification(window, cx, note, None);
        log::info!(
            "profile: card pushed; window now holds {} notices",
            gpui_component::WindowExt::notifications(window, cx).len()
        );
    });
}

/// The Fintuner brief, typed (never sent) into the new tab.
pub(crate) fn fintuner_brief(language: crate::i18n::UiLanguage) -> &'static str {
    language.text(Message::CeterisProfileFintunerBrief)
}

/// Opens the main agent in the active tab's folder as a Fintuner and types
/// the brief once the agent is ready, without Enter.
pub(crate) fn set_up_fintuner(cx: &mut App) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let scan = cx.background_executor().spawn(async { agent_versions::System::installed() });
    cx.spawn(async move |cx| {
        let installed: Vec<&'static str> =
            scan.await.into_iter().filter(|(_, on)| *on).map(|(id, _)| id).collect();
        cx.update(|cx| {
            let Some(command) = main_agent(&installed, cx)
                .and_then(|id| agent_versions::find_spec(&id))
                .map(|spec| spec.command)
            else {
                log::warn!("profile: Fintuner: no agent is installed");
                return;
            };
            let Some((handle, workspace)) = super::agent_updates::active_workspace(cx) else {
                return;
            };
            let folder = workspace
                .read(cx)
                .active_terminal_view()
                .and_then(|view| view.read(cx).local_cwd());
            let _ = handle.update(cx, |_, window, cx| {
                let opened = workspace.update(cx, |w, cx| {
                    w.ceteris_open_terminal(folder.clone(), Some(command.to_owned()), window, cx)
                });
                match opened {
                    Ok(view) => {
                        let pane_id = view.read(cx).pane_id;
                        // The role names the tab "Fintuner" and lets its agent use the tab
                        // tools. The tour must not paste the brief a second time.
                        workspace.update(cx, |w, cx| {
                            w.ceteris_tour_mark_briefed(pane_id, cx);
                            w.set_pane_tab_role(pane_id, crate::tab_control::Role::Fintuner, cx)
                        });
                        let brief = fintuner_brief(language).to_owned();
                        view.update(cx, |view, cx| {
                            view.type_brief_when_agent_ready(command.to_owned(), brief, window, cx)
                        });
                    },
                    Err(error) => log::warn!("profile: Fintuner tab: {error}"),
                }
            });
        });
    })
    .detach();
}

/// Settings rows: the user name field and the Fintuner shortcut.
pub(crate) fn rows(
    pane: &mut crate::gpui_shell::settings_pane::SettingsPane,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<crate::gpui_shell::settings_pane::SettingsPane>,
) -> Vec<gpui::AnyElement> {
    let language = crate::gpui_shell::config::ui_language(cx);
    let current = pane.runtime.ceteris.profile.user_name.clone();
    let input = name_input(current, window, cx);
    let save_input = input.clone();
    let save = Button::new("ceteris-user-name-settings-save")
        .small()
        .outline()
        .label(language.text(Message::CeterisPromptsSave))
        .on_click(move |_, _, cx| {
            let raw = save_input.read(cx).value().to_string();
            save_name(&raw, cx);
        });
    let name_row = pane
        .row(
            language.text(Message::CeterisProfileNameLabel),
            language.text(Message::CeterisProfileNameDescription),
            h_flex().gap_1().child(div().w(gpui::px(200.0)).child(Input::new(&input))).child(save),
            cx,
        )
        .into_any_element();
    let fintuner = Button::new("ceteris-fintuner-set-up")
        .small()
        .outline()
        .label(language.text(Message::CeterisProfileFintunerButton))
        .on_click(|_, _, cx| set_up_fintuner(cx));
    let fintuner_row = pane
        .row(
            language.text(Message::CeterisProfileFintunerLabel),
            language.text(Message::CeterisProfileFintunerDescription),
            fintuner,
            cx,
        )
        .into_any_element();
    vec![
        pane.group(language.text(Message::CeterisProfileRowsTitle), cx)
            .child(name_row)
            .child(fintuner_row)
            .into_any_element(),
    ]
}

/// One input per process for the settings row, kept so typing survives redraws.
struct NameInput(gpui::Entity<InputState>);
impl gpui::Global for NameInput {}

fn name_input(
    current: String,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<crate::gpui_shell::settings_pane::SettingsPane>,
) -> gpui::Entity<InputState> {
    if let Some(NameInput(input)) = cx.try_global::<NameInput>() {
        return input.clone();
    }
    let input = cx.new(|cx| InputState::new(window, cx).default_value(current));
    cx.set_global(NameInput(input.clone()));
    input
}
