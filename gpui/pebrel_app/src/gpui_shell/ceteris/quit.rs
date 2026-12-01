//! "Ask before quitting" (Electron `behavior.confirmOnQuit`): quitting the app
//! (tray Quit, last resident window) asks first while terminals still run.
//! Closing a window never asks; that is a Ceteris red line.

use crate::i18n::Message;

/// Ask in `handle` whether to quit while `running` terminals are alive.
/// Returns true when the user chose Quit.
pub(crate) async fn confirm(
    handle: gpui::AnyWindowHandle,
    running: usize,
    cx: &mut gpui::AsyncApp,
) -> bool {
    let prompt = handle.update(cx, |_, window, cx| {
        let language = crate::gpui_shell::config::ui_language(cx);
        window.activate_window();
        window.prompt(
            gpui::PromptLevel::Warning,
            language.text(Message::CeterisQuitTitle),
            Some(&language.format(Message::CeterisQuitBody, &[("count", &running.to_string())])),
            &[
                language.text(Message::CeterisQuitCancel),
                language.text(Message::CeterisQuitConfirm),
            ],
            cx,
        )
    });
    let Ok(prompt) = prompt else { return false };
    matches!(prompt.await, Ok(1))
}
