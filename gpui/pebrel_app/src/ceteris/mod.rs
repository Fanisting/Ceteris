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

pub(crate) mod archive;
pub(crate) mod channel;
pub(crate) mod data_bundle;
pub(crate) mod electron_import;
pub(crate) mod electron_secrets;
pub(crate) mod logs;
pub(crate) mod stores;

/// Stable identity of a Ceteris side panel in the right drawer
/// (`display::side_panel::PanelView::Ceteris`). Each feature defines one
/// `pub(crate) const` id next to its panel and registers it in
/// `gpui_shell/ceteris/panels.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PanelId(pub &'static str);
