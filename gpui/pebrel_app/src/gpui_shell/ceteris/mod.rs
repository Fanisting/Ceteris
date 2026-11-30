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

pub(crate) mod agent_notices_settings;
pub(crate) mod agent_wave;
pub(crate) mod celebration;
pub(crate) mod choice_notice;
pub(crate) mod drop_rules;
pub(crate) mod folder_sidebar;
pub(crate) mod folder_store;
pub(crate) mod grammars;
pub(crate) mod extensions;
pub(crate) mod large_text;
pub(crate) mod new_tab_page;
pub(crate) mod onepage;
pub(crate) mod panels;
pub(crate) mod pdf;
pub(crate) mod sessions_settings;
pub(crate) mod settings;
pub(crate) mod sidebar_bottom;
pub(crate) mod status_filter;
pub(crate) mod viewer;

pub(crate) mod agent_reload;
pub(crate) mod agent_titles;
pub(crate) mod agent_updates;
pub(crate) mod cost_chart;
pub(crate) mod model_effort;
pub(crate) mod name_commands;
pub(crate) mod next_prompt;
pub(crate) mod openrouter;
pub(crate) mod profile;
pub(crate) mod prompts;
pub(crate) mod shortcut_policy;
pub(crate) mod skills;
pub(crate) mod update_notice;

pub(crate) mod look;
pub(crate) mod shape_loader;
pub(crate) mod titlebar;
pub(crate) mod template_editor;
pub(crate) mod new_tab_extras;
