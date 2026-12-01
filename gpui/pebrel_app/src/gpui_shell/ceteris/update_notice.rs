//! In-app notice of a new Ceteris release (`ceteris-update-check`, ADR-018).
//! One process-wide loop: first check 20 s after start, then every 6 hours,
//! while `ceteris_auto_check_updates` is on and this is the stable channel
//! (beta and dev never check on their own). Check now on the Ceteris settings
//! page and in About runs a check in any channel.
//!
//! A newer release raises one notice per version per run, with Download (the
//! installer for this computer, else the release page) and Details (Settings,
//! About). Windows that have Settings open get no notice: the user is already
//! there and the page shows the result. While an update is known, the
//! settings button carries a dot ([`settings_dot`]) and opens About.
//!
//! Never downloads or installs and never raises an OS notification (user
//! rule: update notices stay in the app). The network call runs on the
//! background executor (`crate::ceteris::update_check`).

use gpui::{
    AnyElement, App, Global, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Styled as _, div, px,
};
use gpui_component::notification::Notification;

use crate::ceteris::update_check::{self, Release, Status};
use crate::gpui_shell::prelude::*;
use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::i18n::Message;

#[derive(Default)]
struct State {
    started: bool,
    status: Status,
}
impl Global for State {}

fn state(cx: &mut App) -> &mut State {
    if !cx.has_global::<State>() {
        cx.set_global(State::default());
    }
    cx.global_mut::<State>()
}

fn enabled(cx: &App) -> bool {
    crate::ceteris::channel::current().checks_for_updates()
        && crate::gpui_shell::config::ceteris(cx)
            .is_some_and(|ceteris| ceteris.updates.check_ceteris)
}

/// The update status shared by every window.
pub(crate) fn status(cx: &App) -> Status {
    cx.try_global::<State>().map(|state| state.status.clone()).unwrap_or_default()
}

/// The newer release found by the last good check, if any.
pub(crate) fn available(cx: &App) -> Option<Release> {
    cx.try_global::<State>().and_then(|state| state.status.release.clone())
}

/// Starts the check loop once per process. Safe to call from every window.
pub(crate) fn start(cx: &mut App) {
    // Agent CLI checks share this once per process start point.
    super::agent_updates::start(cx);
    if std::mem::replace(&mut state(cx).started, true) {
        return;
    }
    super::profile::start(cx);
    let executor = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        executor.timer(update_check::FIRST_CHECK_AFTER).await;
        loop {
            if cx.update(|cx| enabled(cx)) {
                cx.update(check_now);
            }
            executor.timer(update_check::CHECK_EVERY).await;
        }
    })
    .detach();
}

/// Checks GitHub now (the loop, and Check now in settings and About). Does
/// nothing while a check runs.
pub(crate) fn check_now(cx: &mut App) {
    if !state(cx).status.begin() {
        return;
    }
    cx.refresh_windows();
    let work = cx.background_executor().spawn(async { update_check::fetch() });
    cx.spawn(async move |cx| {
        let result = work.await;
        cx.update(|cx| {
            match &result {
                Ok(Some(release)) => log::info!(
                    "update_check: {} is available (this build {})",
                    release.version,
                    update_check::current_version()
                ),
                Ok(None) => {
                    log::info!("update_check: {} is current", update_check::current_version())
                },
                Err(error) => log::warn!("update_check: {error}"),
            }
            let now = chrono::Utc::now().timestamp();
            if let Some(release) = state(cx).status.finish(result, now) {
                notify_windows(&release, cx);
            }
            cx.refresh_windows();
        });
    })
    .detach();
}

fn notice_text(release: &Release, cx: &App) -> String {
    let language = crate::gpui_shell::config::ui_language(cx);
    let name = crate::gpui_shell::config::ceteris(cx)
        .map(|ceteris| ceteris.profile.user_name.clone())
        .unwrap_or_default();
    let text = language.format(
        Message::CeterisUpdateAvailable,
        &[("version", &release.version), ("current", update_check::current_version())],
    );
    if name.is_empty() { text } else { format!("{text} {name}") }
}

/// One notice in every window that is not in Settings.
fn notify_windows(release: &Release, cx: &mut App) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let text = notice_text(release, cx);
    let download = Status::download_url(release).to_owned();
    for (handle, workspace) in NebulaWorkspace::ceteris_all(cx) {
        if workspace.read(cx).ceteris_settings_open() {
            continue;
        }
        let (text, download) = (text.clone(), download.clone());
        let weak = workspace.downgrade();
        let shown = handle.update(cx, |_, window, cx| {
            let note = Notification::info(text.clone())
                .id1::<State>("ceteris-update")
                .autohide(false)
                .content(move |_, _, cx| {
                    let download = download.clone();
                    let weak = weak.clone();
                    let get = Button::new("ceteris-update-download")
                        .small()
                        .primary()
                        .label(language.text(Message::CeterisUpdateDownload))
                        .on_click(cx.listener(move |note, _, window, cx| {
                            note.dismiss(window, cx);
                            cx.open_url(&download);
                        }));
                    let details = Button::new("ceteris-update-details")
                        .small()
                        .ghost()
                        .label(language.text(Message::CeterisUpdateDetails))
                        .on_click(cx.listener(move |note, _, window, cx| {
                            note.dismiss(window, cx);
                            if let Some(workspace) = weak.upgrade() {
                                workspace.update(cx, |workspace, cx| {
                                    workspace.ceteris_open_about(window, cx);
                                });
                            }
                        }));
                    v_flex()
                        .gap_2()
                        .child(div().text_sm().child(text.clone()))
                        .child(h_flex().gap_2().justify_end().child(details).child(get))
                        .into_any_element()
                });
            crate::gpui_shell::toast::push_notification(window, cx, note, None);
        });
        if let Err(error) = shown {
            log::warn!("update_check: notice for a closed window skipped: {error}");
        }
    }
}

/// The dot on the settings button while an update is known. Place it in a
/// `relative()` wrapper around the button.
pub(crate) fn settings_dot(cx: &App) -> Option<AnyElement> {
    available(cx)?;
    Some(
        div()
            .absolute()
            .top(px(3.0))
            .right(px(3.0))
            .size(px(8.0))
            .rounded_full()
            .bg(cx.theme().primary)
            .border_2()
            .border_color(cx.theme().background)
            .debug_selector(|| "ceteris-update-dot".to_owned())
            .into_any_element(),
    )
}

/// Records `release` as found, as a finished check would, without a notice.
#[cfg(all(test, feature = "gpui-test-support"))]
pub(crate) fn set_found_for_test(release: Release, cx: &mut App) {
    let status = &mut state(cx).status;
    status.begin();
    status.finish(Ok(Some(release)), 0);
}

/// One line on the state of the check, for the settings row and About.
pub(crate) fn status_text(cx: &App) -> String {
    let language = crate::gpui_shell::config::ui_language(cx);
    let status = status(cx);
    let current = update_check::current_version();
    if status.checking {
        return language.text(Message::CeterisUpdateStatusChecking).to_owned();
    }
    let checked =
        status.checked_at.and_then(|seconds| chrono::DateTime::from_timestamp(seconds, 0));
    let Some(checked) = checked else {
        return if crate::ceteris::channel::current().checks_for_updates() {
            language.text(Message::CeterisUpdateStatusNever).to_owned()
        } else {
            language.text(Message::CeterisUpdateStatusNeverChannel).to_owned()
        };
    };
    let time = checked.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string();
    let last = language.format(Message::CeterisUpdateStatusChecked, &[("time", &time)]);
    if let Some(release) = &status.release {
        let file = if release.download_url.is_some() {
            Message::CeterisUpdateStatusAvailableInstaller
        } else {
            Message::CeterisUpdateStatusAvailablePage
        };
        return language.format(file, &[("version", &release.version), ("current", current)]);
    }
    match &status.error {
        Some(error) => {
            format!(
                "{} {last}",
                language.format(Message::CeterisUpdateStatusFailed, &[("error", error)])
            )
        },
        None => format!(
            "{} {last}",
            language.format(Message::CeterisUpdateStatusCurrent, &[("current", current)])
        ),
    }
}

/// Check now, plus Download while an update is known.
pub(crate) fn action_buttons(id: &'static str, cx: &App) -> AnyElement {
    let language = crate::gpui_shell::config::ui_language(cx);
    let status = status(cx);
    let download =
        status.release.as_ref().map(|release| {
            let url = Status::download_url(release).to_owned();
            Button::new(gpui::ElementId::Name(format!("{id}-download").into()))
                .debug_selector(move || format!("{id}-download"))
                .small()
                .primary()
                .label(language.format(
                    Message::CeterisUpdateDownloadVersion,
                    &[("version", &release.version)],
                ))
                .on_click(move |_, _, cx| cx.open_url(&url))
        });
    h_flex()
        .gap_2()
        .children(download)
        .child(
            Button::new(gpui::ElementId::Name(format!("{id}-check-now").into()))
                .small()
                .outline()
                .loading(status.checking)
                .label(language.text(Message::CeterisUpdateCheckNow))
                .on_click(|_, _, cx| check_now(cx)),
        )
        .into_any_element()
}

/// Settings rows: the check switch, and Check now with the last result.
pub(crate) fn rows(
    pane: &mut crate::gpui_shell::settings_pane::SettingsPane,
    _window: &mut gpui::Window,
    cx: &mut gpui::Context<crate::gpui_shell::settings_pane::SettingsPane>,
) -> Vec<gpui::AnyElement> {
    use pebrel_settings::ceteris::updates::UpdateSettings;
    let language = crate::gpui_shell::config::ui_language(cx);
    let check = pane
        .switch_row(
            UpdateSettings::CHECK_CETERIS_KEY,
            language.text(Message::CeterisUpdateCheckLabel),
            language.text(Message::CeterisUpdateCheckDescription),
            pane.runtime.ceteris.updates.check_ceteris,
            cx,
        )
        .into_any_element();
    // Row descriptions are static text, so the live result sits under the
    // buttons.
    let control = v_flex()
        .items_end()
        .gap_1()
        .child(action_buttons("ceteris-update-row", cx))
        .child(div().text_xs().text_color(cx.theme().muted_foreground).child(status_text(cx)));
    let now = pane
        .row(
            language.text(Message::CeterisUpdateCheckNowLabel),
            language.text(Message::CeterisUpdateCheckNowDescription),
            control,
            cx,
        )
        .into_any_element();
    vec![
        pane.group(language.text(Message::CeterisUpdateRowsTitle), cx)
            .child(check)
            .child(now)
            .into_any_element(),
    ]
}
