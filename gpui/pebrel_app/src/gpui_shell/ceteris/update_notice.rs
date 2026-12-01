//! In-app notice of a new Ceteris release (`ceteris-update-check`, ADR-018).
//! One process-wide loop: first check 20 s after start, then every 6 hours,
//! while `ceteris_auto_check_updates` is on and this is the stable channel
//! (beta and dev never check on their own). A newer release raises one toast
//! in every open window, once per version per run.
//!
//! Never downloads or installs and never raises an OS notification. The
//! network call runs on the background executor (`crate::ceteris::update_check`).

use gpui::{App, Global};

use crate::ceteris::update_check;
use crate::i18n::Message;

#[derive(Default)]
struct Started {
    notified: Option<String>,
}
impl Global for Started {}

fn enabled(cx: &App) -> bool {
    crate::ceteris::channel::current().checks_for_updates()
        && crate::gpui_shell::config::ceteris(cx)
            .is_some_and(|ceteris| ceteris.updates.check_ceteris)
}

fn notify_windows(release: &update_check::Release, cx: &mut App) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let name = crate::gpui_shell::config::ceteris(cx)
        .map(|ceteris| ceteris.profile.user_name.clone())
        .unwrap_or_default();
    let text = language.format(
        Message::CeterisUpdateAvailable,
        &[("version", &release.version), ("url", &release.html_url)],
    );
    let text = if name.is_empty() { text } else { format!("{text} {name}") };
    for handle in cx.windows() {
        let text = text.clone();
        let _ = handle.update(cx, |_, window, cx| {
            crate::gpui_shell::toast::toast(
                window,
                cx,
                crate::gpui_shell::toast::ToastKind::Info,
                text,
            );
        });
    }
}

/// Starts the check loop once per process. Safe to call from every window.
pub(crate) fn start(cx: &mut App) {
    // Agent CLI checks share this once per process start point.
    super::agent_updates::start(cx);
    if !cx.has_global::<Started>() {
        super::profile::start(cx);
    }
    if cx.has_global::<Started>() {
        return;
    }
    cx.set_global(Started::default());
    let executor = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        executor.timer(update_check::FIRST_CHECK_AFTER).await;
        loop {
            if cx.update(|cx| enabled(cx)) {
                match executor.spawn(async { update_check::check() }).await {
                    Ok(Some(release)) => {
                        cx.update(|cx| {
                            let started = cx.global_mut::<Started>();
                            if started.notified.as_deref() != Some(release.version.as_str()) {
                                started.notified = Some(release.version.clone());
                                notify_windows(&release, cx);
                            }
                        });
                    },
                    Ok(None) => {
                        log::info!("update_check: {} is current", update_check::current_version())
                    },
                    Err(error) => log::warn!("update_check: {error}"),
                }
            }
            executor.timer(update_check::CHECK_EVERY).await;
        }
    })
    .detach();
}

/// Settings row: the check switch.
pub(crate) fn rows(
    pane: &mut crate::gpui_shell::settings_pane::SettingsPane,
    _window: &mut gpui::Window,
    cx: &mut gpui::Context<crate::gpui_shell::settings_pane::SettingsPane>,
) -> Vec<gpui::AnyElement> {
    use gpui::{IntoElement as _, ParentElement as _};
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
    vec![
        pane.group(language.text(Message::CeterisUpdateRowsTitle), cx)
            .child(check)
            .into_any_element(),
    ]
}
