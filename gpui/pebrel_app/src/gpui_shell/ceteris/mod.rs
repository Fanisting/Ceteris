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
pub(crate) mod agent_notices_settings;
pub(crate) mod auto_compact;
pub(crate) mod link_badge;
pub(crate) mod link_banner;
pub(crate) mod link_notify;
pub(crate) mod link_service;
pub(crate) mod link_settings;
pub(crate) mod agent_reload;
pub(crate) mod agent_titles;
pub(crate) mod agent_updates;
pub(crate) mod agent_wave;
mod archive;
pub(crate) mod behavior;
mod brick_snake;
pub(crate) mod celebration;
pub(crate) mod choice_notice;
pub(crate) mod cost_chart;
mod data_bundle;
mod electron_import;
pub(crate) mod extensions;
pub(crate) mod drop_rules;
pub(crate) mod folder_sidebar;
pub(crate) mod folder_store;
pub(crate) mod grammars;
mod effort_bar;
pub(crate) mod silk_menu;
pub(crate) mod switch_motion;
pub(crate) mod language_picker;
pub(crate) mod large_text;
pub(crate) mod look;
pub(crate) mod model_effort;
pub(crate) mod name_commands;
pub(crate) mod new_tab_extras;
pub(crate) mod notice;
pub(crate) mod new_tab_page;
pub(crate) mod next_prompt;
pub(crate) mod onepage;
pub(crate) mod openrouter;
pub(crate) mod panels;
pub(crate) mod pdf;
pub(crate) mod profile;
pub(crate) mod prompts;
pub(crate) mod choice_panel;
pub(crate) mod explorer_menu;
pub(crate) mod pebble;
pub(crate) mod quit;
pub(crate) mod sessions_settings;
pub(crate) mod settings;
pub(crate) mod shape_loader;
pub(crate) mod sidebar_bottom;
pub(crate) mod skills;
pub(crate) mod status_filter;
pub(crate) mod template_editor;
pub(crate) mod titlebar;
pub(crate) mod window_bar;
pub(crate) mod update_notice;
pub(crate) mod viewer;
pub(crate) mod windows;

/// Ceteris settings for code that only runs once the shell is up.
///
/// # Panics
/// Before `gpui_shell::init` registers the global `Settings`; every caller
/// runs from a window or an observer installed after that.
pub(crate) fn settings(cx: &gpui::App) -> &pebrel_settings::ceteris::CeterisSettings {
    crate::gpui_shell::config::ceteris(cx)
        .expect("Ceteris settings read before gpui_shell::init registered Settings")
}
pub(crate) mod shortcut_policy;

/// Hooks Ceteris features into the running app. Called once from
/// `gpui_shell::init` after the settings global exists.
pub(crate) fn init(cx: &mut gpui::App) {
    // The log level setting applies at once, like every other setting.
    let mut level = settings(cx).log_level;
    cx.observe_global::<crate::gpui_shell::config::Settings>(move |cx| {
        let current = settings(cx).log_level;
        if current != level {
            level = current;
            crate::logging::set_ceteris_level(current);
        }
    })
    .detach();
    windows::init(cx);
}
pub(crate) mod shelf_box;
pub(crate) mod voice_cards;
pub(crate) mod remote_folders;
pub(crate) mod remote_picker;
pub(crate) mod remote_setup;
pub(crate) mod remote_view;
