//! Settings rows of the Explorer context menu (explorer-menu): its live status
//! with a button to turn it on or off, and where a folder opened from
//! Explorer goes while Ceteris runs. Registry work is in
//! `platform/explorer_menu.rs`; the handover that honours the second row is
//! `main.rs::try_hand_over_to_resident`.
//!
//! The status is read on a background thread when the settings page first
//! shows the row and again after every change, never during render.
//!
//! Do not offer the Windows 11 modern menu here: it needs a COM DLL in an
//! MSIX package (its own package of work).

use gpui::{
    AnyElement, App, Context, Global, IntoElement as _, ParentElement as _, Styled as _, Window,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{Disableable as _, Sizable as _, h_flex};
use pebrel_settings::ceteris::explorer::ExplorerSettings;

use crate::gpui_shell::settings_pane::SettingsPane;
use crate::i18n::Message;
use crate::platform::explorer_menu::{self, ExplorerMenu};

/// The last status read; `None` while a read runs.
#[derive(Default)]
struct Status {
    current: Option<Result<ExplorerMenu, String>>,
    reading: bool,
}
impl Global for Status {}

fn exe() -> Result<std::path::PathBuf, String> {
    std::env::current_exe().map_err(|error| {
        format!("explorer menu: cannot find this program's path: {error}; reinstall Ceteris")
    })
}

/// Reads the registry off the UI thread, then redraws every window.
fn refresh(change: Option<bool>, cx: &mut App) {
    let status = cx.default_global::<Status>();
    if status.reading {
        return;
    }
    status.reading = true;
    let label = crate::gpui_shell::config::ui_language(cx)
        .text(Message::CeterisExplorerMenuVerb)
        .to_owned();
    let task = cx.background_executor().spawn(async move {
        let exe = exe()?;
        if let Some(enabled) = change {
            explorer_menu::set(enabled, &exe, &label)?;
        }
        explorer_menu::status(&exe)
    });
    cx.spawn(async move |cx| {
        let result = task.await;
        if let Err(error) = &result {
            log::warn!("{error}");
        }
        cx.update(|cx| {
            let status = cx.global_mut::<Status>();
            status.reading = false;
            status.current = Some(result);
            cx.refresh_windows();
        });
    })
    .detach();
}

pub(crate) fn rows(
    pane: &mut SettingsPane,
    _window: &mut Window,
    cx: &mut Context<SettingsPane>,
) -> Vec<AnyElement> {
    if !cx.has_global::<Status>() {
        refresh(None, cx);
    }
    let language = crate::gpui_shell::config::ui_language(cx);
    let status = cx.global::<Status>();
    let reading = status.reading;
    let (text, on) = match &status.current {
        None => (language.text(Message::CeterisExplorerMenuChecking).to_owned(), None),
        Some(Ok(ExplorerMenu::Off)) => {
            (language.text(Message::CeterisExplorerMenuOff).to_owned(), Some(false))
        },
        Some(Ok(ExplorerMenu::On { ours: true })) => {
            (language.text(Message::CeterisExplorerMenuOn).to_owned(), Some(true))
        },
        Some(Ok(ExplorerMenu::On { ours: false })) => {
            (language.text(Message::CeterisExplorerMenuOther).to_owned(), Some(true))
        },
        Some(Err(error)) => {
            (language.format(Message::CeterisExplorerMenuFailed, &[("error", error)]), None)
        },
    };
    let text = if explorer_menu::writable() {
        text
    } else {
        format!("{text} {}", language.text(Message::CeterisExplorerMenuDevBuild))
    };
    let button = Button::new("ceteris-explorer-menu-toggle")
        .label(language.text(if on == Some(true) {
            Message::CeterisExplorerMenuTurnOff
        } else {
            Message::CeterisExplorerMenuTurnOn
        }))
        .small()
        .ghost()
        .disabled(!explorer_menu::writable() || reading || on.is_none())
        .on_click(cx.listener(move |_, _, _, cx| refresh(on.map(|on| !on), cx)));
    let status_row = pane
        .row(
            language.text(Message::CeterisExplorerMenuLabel),
            language.text(Message::CeterisExplorerMenuDescription),
            h_flex()
                .gap_2()
                .items_center()
                .child(gpui::div().max_w(gpui::px(280.0)).text_sm().child(text))
                .child(button),
            cx,
        )
        .into_any_element();
    let new_window = pane
        .switch_row(
            ExplorerSettings::NEW_WINDOW_KEY,
            language.text(Message::CeterisExplorerMenuNewWindowLabel),
            language.text(Message::CeterisExplorerMenuNewWindowDescription),
            pane.runtime.ceteris.explorer.open_in_new_window,
            cx,
        )
        .into_any_element();
    vec![
        pane.group(language.text(Message::CeterisExplorerMenuTitle), cx)
            .child(status_row)
            .child(new_window)
            .into_any_element(),
    ]
}
