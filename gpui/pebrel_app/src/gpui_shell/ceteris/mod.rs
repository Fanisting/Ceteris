//! GPUI home for Ceteris-only features. Domain code sits in `crate::ceteris`.
//!
//! Extension points (add files, do not grow Pebrel hotspots):
//! - `settings.rs`: settings rows shown on the Ceteris settings page and their
//!   reset markers. Settings fields live in `pebrel_settings/src/ceteris/`.
//! - `panels.rs`: right drawer side panels (`PanelView::Ceteris`).
//! - Cross thread work that must reach the UI thread sends
//!   `GpuiShellEvent::Ceteris(Box<dyn FnOnce(&mut App) + Send>)`, so features
//!   never add `GpuiShellEvent` variants.
//!
//! Put each feature's view code in its own submodule here, declared below.

pub(crate) mod about;
mod archive;
pub(crate) mod behavior;
mod data_bundle;
mod electron_import;
pub(crate) mod panels;
pub(crate) mod quit;
pub(crate) mod settings;

/// Hooks Ceteris features into the running app. Called once from
/// `gpui_shell::init` after the settings global exists.
pub(crate) fn init(cx: &mut gpui::App) {
    // The log level setting applies at once, like every other setting.
    let mut level = crate::gpui_shell::config::ceteris(cx).log_level;
    cx.observe_global::<crate::gpui_shell::config::Settings>(move |cx| {
        let current = crate::gpui_shell::config::ceteris(cx).log_level;
        if current != level {
            level = current;
            crate::logging::set_ceteris_level(current);
        }
    })
    .detach();
}
