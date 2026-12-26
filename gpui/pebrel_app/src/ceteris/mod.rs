//! Home of Ceteris-only domain code in the GPUI port: models, persistence and
//! protocols that Pebrel does not have. UI for these features lives in
//! `gpui_shell/ceteris/`.
//!
//! Extension point: add one submodule per feature (`ceteris/<feature>.rs`)
//! and declare it below. Keep GPUI types out of this tree so features stay
//! testable without a window, the same split Pebrel keeps between `display`
//! models and `gpui_shell` views.
//!
//! Do not edit Pebrel modules from here to add behaviour; hook into the
//! registries in `gpui_shell/ceteris/` instead.

pub(crate) mod agent_phase;
pub(crate) mod agent_wave;
pub(crate) mod archive;
pub(crate) mod brick_snake;
pub(crate) mod celebration;
pub(crate) mod channel;
pub(crate) mod data_bundle;
pub(crate) mod done_notify;
pub(crate) mod electron_import;
pub(crate) mod electron_secrets;
pub(crate) mod folder_tags;
pub(crate) mod folders;
pub(crate) mod logs;
pub(crate) mod push_voice;
pub(crate) mod push_voice_client;
pub(crate) mod recent_sessions;
pub(crate) mod stores;
pub(crate) mod session_restore;
pub(crate) mod shelf;
pub(crate) mod tab_folders;
pub(crate) mod tab_state;
pub(crate) mod template_edits;
pub(crate) mod template_env;
pub(crate) mod template_launch;
pub(crate) mod template_usage;
pub(crate) mod templates;

/// Stable identity of a Ceteris side panel in the right drawer
/// (`display::side_panel::PanelView::Ceteris`). Each feature defines one
/// `pub(crate) const` id next to its panel and registers it in
/// `gpui_shell/ceteris/panels.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PanelId(pub &'static str);

pub mod code_lint;
pub mod file_tree_ops;
pub mod file_tree_pins;
pub mod file_viewer;
pub mod large_text;
pub(crate) mod next_prompt;
pub(crate) mod openrouter_connect;
pub(crate) mod pdf;

pub(crate) mod name_commands;

pub(crate) mod agent_model;
pub(crate) mod agent_model_options;
pub(crate) mod agent_model_switch;
pub(crate) mod agent_reload;
pub(crate) mod agent_skills;
pub(crate) mod agent_titles;
pub(crate) mod agent_usage;
pub(crate) mod auto_compact;
pub(crate) mod agent_versions;
pub(crate) mod extensions;
pub(crate) mod folder_models;
pub mod text_drafts;
pub(crate) mod update_check;
pub mod stata_highlight;

pub(crate) mod known_hosts_history;
pub(crate) mod remote_access;
pub(crate) mod remote_launch;
pub(crate) mod remote_paste;
pub(crate) mod remote_profile;
pub(crate) mod remote_tabs;
pub(crate) mod sftp_policy;
pub(crate) mod choice_prompt;
pub(crate) mod coordinator_tour;
pub(crate) mod cwd_drift;
pub(crate) mod link_policy;
pub(crate) mod recommended_fonts;
pub(crate) mod pebble;
pub(crate) mod shape_loader;
pub(crate) mod link;

pub(crate) mod last_answer;
pub(crate) mod last_answer_lookup;
pub(crate) mod push_voice_cards;
pub(crate) mod main_agent;
pub mod remote_entry;
