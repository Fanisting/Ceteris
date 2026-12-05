//! Live Windows accent for the "Windows Accent" themes (legado-live, ADR-030):
//! when the accent colour changes in Windows settings and such a theme is
//! selected, every window recolours, as in the Electron build.
//!
//! Why a poll: Windows tells top-level windows through
//! WM_DWMCOLORIZATIONCOLORCHANGED, which GPUI does not surface. Reading one
//! DWORD from the registry every two seconds on a background thread costs
//! nothing visible and needs no window hook.
//!
//! Hook: `workspace::init` calls [`init`] once. Do not resolve themes here;
//! `apply_runtime_settings` re-reads the accent through `ceteris_themes`.

use std::time::Duration;

use gpui::{App, Global, Task};

use super::NebulaWorkspace;

const POLL: Duration = Duration::from_secs(2);

struct AccentWatch {
    _poll: Task<()>,
}
impl Global for AccentWatch {}

pub(super) fn init(cx: &mut App) {
    // Unit tests build many apps; a poll per test adds nothing there.
    if cfg!(test) || cx.has_global::<AccentWatch>() {
        return;
    }
    let poll = cx.spawn(async move |cx| {
        let read = || crate::platform::accent_color::system_accent().ok().flatten();
        let mut last = cx.background_executor().spawn(async move { read() }).await;
        loop {
            cx.background_executor().timer(POLL).await;
            let now = cx.background_executor().spawn(async move { read() }).await;
            if now == last {
                continue;
            }
            last = now;
            let follows = cx
                .background_executor()
                .spawn(async {
                    let settings = pebrel_settings::RuntimeSettings::load();
                    crate::ceteris_themes::accent_follow::follows_accent(
                        settings.custom_theme.as_deref(),
                    )
                })
                .await;
            if !follows {
                continue;
            }
            log::info!("ceteris accent: Windows accent changed to {now:?}; recolouring");
            cx.update(|cx| {
                for (_, workspace) in NebulaWorkspace::ceteris_all(cx) {
                    workspace.update(cx, |workspace, cx| workspace.apply_runtime_settings(cx));
                }
            });
        }
    });
    cx.set_global(AccentWatch { _poll: poll });
}
