//! About page additions (Electron "About and data"): version with commit
//! and build date, license and acknowledgments, the data folder path and
//! buttons that open the data and logs folders, and the update card (status,
//! Download, Release notes, Check now; `ceteris-update-check`).

use gpui::{
    AnyElement, App, InteractiveElement as _, IntoElement as _, ParentElement as _, Styled as _,
    div, px,
};

use crate::gpui_shell::prelude::*;

use crate::i18n::Message;

/// `v0.5.0 (abc1234) · built 2026-11-28`.
pub(crate) fn version_line(cx: &App) -> String {
    let language = crate::gpui_shell::config::ui_language(cx);
    let built = option_env!("CETERIS_BUILD_UNIX")
        .and_then(|seconds| seconds.parse::<i64>().ok())
        .and_then(|seconds| chrono::DateTime::from_timestamp(seconds, 0))
        .map(|time| time.format("%Y-%m-%d").to_string());
    match built {
        Some(date) => format!(
            "v{} · {}",
            env!("VERSION"),
            language.format(Message::CeterisAboutBuilt, &[("date", &date)])
        ),
        None => format!("v{}", env!("VERSION")),
    }
}

/// Card with license, acknowledgments, the data folder and open buttons.
pub(crate) fn data_card(cx: &App) -> AnyElement {
    let language = crate::gpui_shell::config::ui_language(cx);
    let muted = cx.theme().muted_foreground;
    let data_dir = crate::platform::dirs::data_dir().to_owned();
    let logs_dir = crate::ceteris::logs::dir(&data_dir);
    let open = |id: &'static str, label: &'static str, path: std::path::PathBuf| {
        Button::new(id).debug_selector(move || id.to_owned()).label(label).small().on_click(
            move |_, _, _| {
                if let Err(error) = std::fs::create_dir_all(&path)
                    .and_then(|()| crate::platform::file_manager::open(&path))
                {
                    log::warn!("about: could not open {}: {error}", path.display());
                }
            },
        )
    };
    crate::gpui_shell::theme::settings_card(v_flex(), cx)
        .flex_1()
        .min_w(px(280.0))
        .gap_2()
        .child(
            div()
                .text_size(px(12.0))
                .text_color(muted)
                .child(language.text(Message::CeterisAboutDataTitle)),
        )
        .child(div().text_color(muted).child(language.text(Message::CeterisAboutLicense)))
        .child(div().text_color(muted).child(language.text(Message::CeterisAboutAcknowledgments)))
        .child(
            div()
                .id("about-data-dir")
                .debug_selector(|| "about-data-dir".to_owned())
                .text_size(px(12.0))
                .child(data_dir.display().to_string()),
        )
        .child(
            h_flex()
                .gap_2()
                .child(open(
                    "about-open-data-dir",
                    language.text(Message::CeterisAboutOpenData),
                    data_dir.clone(),
                ))
                .child(
                    open(
                        "about-open-logs-dir",
                        language.text(Message::CeterisAboutOpenLogs),
                        logs_dir,
                    )
                    .ghost(),
                ),
        )
        .into_any_element()
}

/// Card with the update status, Download and Release notes while an update
/// is known, and Check now. The check itself lives in `update_notice.rs`.
pub(crate) fn update_card(cx: &App) -> AnyElement {
    let language = crate::gpui_shell::config::ui_language(cx);
    let muted = cx.theme().muted_foreground;
    let notes = super::update_notice::available(cx).map(|release| {
        let url = release.html_url.clone();
        Button::new("about-update-notes")
            .debug_selector(|| "about-update-notes".to_owned())
            .label(language.text(Message::CeterisUpdateReleaseNotes))
            .small()
            .ghost()
            .on_click(move |_, _, cx| cx.open_url(&url))
    });
    crate::gpui_shell::theme::settings_card(v_flex(), cx)
        .flex_1()
        .min_w(px(280.0))
        .gap_2()
        .child(
            div()
                .text_size(px(12.0))
                .text_color(muted)
                .child(language.text(Message::CeterisUpdateAboutTitle)),
        )
        .child(
            div()
                .id("about-update-status")
                .debug_selector(|| "about-update-status".to_owned())
                .child(super::update_notice::status_text(cx)),
        )
        .child(
            h_flex()
                .gap_2()
                .child(super::update_notice::action_buttons("about-update", cx))
                .children(notes),
        )
        .into_any_element()
}
