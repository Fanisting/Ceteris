//! Process-wide `GpuiShellEvent` pump: tray, notifications, mux attach,
//! Runtime API commands, SSH prompts, directory opens and elevated launches.
//! Moved out of `windowing.rs`, which sits at its line budget. New variants
//! get one arm here; long handlers belong in their own module.

use super::*;

pub(crate) fn dispatch_shell_events(events: Vec<GpuiShellEvent>, cx: &mut App) {
    for event in events {
        match event {
            GpuiShellEvent::NotificationFocus(pane_id) => focus_notification(pane_id, cx),
            GpuiShellEvent::NotificationChoice { pane_id, request_id, choice } => {
                let feedback = entry_with_pane(pane_id, cx).map(|entry| entry.handle);
                crate::gpui_shell::toast::reply_to_choice(
                    pane_id, request_id, choice, feedback, cx,
                );
            },
            GpuiShellEvent::TrayFocus(pane_id) => {
                let target =
                    pane_id.and_then(|pane_id| entry_with_pane(pane_id, cx)).or_else(|| {
                        select_mru_window(
                            pebrel_settings::RuntimeSettings::load().windowing_behavior,
                            cx,
                        )
                    });
                if let Some(entry) = target {
                    focus_entry(&entry, pane_id, cx);
                }
            },
            GpuiShellEvent::TrayQuit => {
                quit_all(cx);
                return;
            },
            GpuiShellEvent::MuxAttach => {
                if let Some(entry) = entries_by_mru(cx).into_iter().next() {
                    focus_entry(&entry, None, cx);
                }
            },
            GpuiShellEvent::RuntimeControl(dispatch) => dispatch_runtime(dispatch, cx),
            GpuiShellEvent::ElevatedLaunch(request) => elevated_launch::dispatch(request, cx),
            GpuiShellEvent::SshPrompt(request) => {
                // The window that started the connection answers; another
                // window only when that one has closed meanwhile.
                let entries = entries_by_mru(cx);
                let owner = entries.iter().position(|entry| {
                    request.origin.window == Some(entry.handle.window_id().as_u64())
                });
                let Some(entry) = entries.into_iter().nth(owner.unwrap_or(0)) else {
                    request.respond(crate::ssh_prompt::PromptResponse::Cancel);
                    continue;
                };
                let pending = request.clone();
                if entry
                    .handle
                    .update(cx, move |_, window, cx| {
                        super::super::ssh_dialog::show(pending, window, cx);
                    })
                    .is_err()
                {
                    request.respond(crate::ssh_prompt::PromptResponse::Cancel);
                }
            },
            GpuiShellEvent::Ceteris(run) => run(cx),
            GpuiShellEvent::OpenDirectories(urls) => {
                for url in urls {
                    let Some(path) = crate::file_uri::file_uri_to_local_path(&url) else {
                        continue;
                    };
                    if let Err(error) = open_new_window(cx, Some(path)) {
                        log::warn!("Could not open a desktop folder: {error}");
                    }
                }
            },
        }
    }
    publish_runtime_snapshot(cx);
}
