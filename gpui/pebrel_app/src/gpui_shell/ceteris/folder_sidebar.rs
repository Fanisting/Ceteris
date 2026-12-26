//! The Ceteris FOLDERS section at the top of Pebrel's sidebar: status and tag
//! filters with the back chip, then the folder list (list or blocks) whose
//! folders expand to their tabs, with the quick launch ghost row.
//! Behaviour follows the Electron `Sidebar.tsx` (ADR-015, 023, 049); the look
//! follows Pebrel's TABS section (same row height, radius, colours, header).
//!
//! Key design:
//! - Per window state lives in [`SidebarState`], one field on the workspace.
//!   The folder list itself is app wide (`folder_store.rs`).
//! - The selected folder is the new tab page's folder when that page is open,
//!   else the active tab's folder. No separate selection to keep in sync.
//! - [`sync`] runs once per workspace render with `&mut` access: it assigns
//!   folders to tabs the sidebar did not open (first reported cwd), adds those
//!   folders to the list (ADR-015), remembers the back chip history and
//!   closes the new tab page when another tab becomes active.
//! - Pebrel's TABS list below shows the selected folder's tabs, like the
//!   Electron tab strip ([`tab_shown`]); with no folder selected it shows
//!   them all. The top tab strip follows the same rule ([`strip_tabs`]). This section never reorders it.
//!
//! Do not add keyboard shortcuts here (red line: mouse first). Do not put file
//! writes here; go through `folder_store::mutate`.

use std::collections::HashSet;

use gpui::{AnyElement, App, Context, Entity, Pixels, Point, SharedString, Subscription, Window};
use gpui_component::input::InputState;
use gpui_component::menu::PopupMenu;

use super::folder_store;
use super::status_filter::{StatusFilter, status_of};
use crate::ceteris::folders::FolderId;
use crate::ceteris::recent_sessions::RecentTabs;
use crate::gpui_shell::workspace::NebulaWorkspace;

mod menus;
mod render;
pub(crate) mod rows;

pub(crate) use render::render_section;
#[cfg(all(test, feature = "gpui-test-support"))]
pub(crate) use rows::select_folder;

/// The new tab page of a folder, shown in the main area of this window.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LaunchPage {
    pub folder: FolderId,
    /// The tab that was active when the page opened; another tab becoming
    /// active closes the page.
    pub over: Option<u64>,
}

/// An inline text field in the sidebar and what Enter commits.
pub(crate) enum EditTarget {
    RenameFolder(FolderId),
    AddTag(FolderId),
    RenameTag(String),
}

pub(crate) struct InlineEdit {
    pub target: EditTarget,
    pub input: Entity<InputState>,
    pub _subscription: Subscription,
}

pub(crate) struct SidebarMenu {
    pub menu: Entity<PopupMenu>,
    pub position: Point<Pixels>,
    pub _subscription: Subscription,
}

#[derive(Default)]
pub(crate) struct SidebarState {
    pub(crate) launch_page: Option<LaunchPage>,
    pub(crate) expanded: HashSet<FolderId>,
    pub(crate) status_filter: Option<StatusFilter>,
    pub(crate) tag_filter: Vec<String>,
    pub(crate) recent: RecentTabs,
    pub(crate) last_active: Option<u64>,
    /// Blocks layout: the folder whose tabs are open under the back row.
    pub(crate) block_open: Option<FolderId>,
    pub(crate) menu: Option<SidebarMenu>,
    pub(crate) edit: Option<InlineEdit>,
    pub(crate) section_collapsed: bool,
    /// The panel open as a card at the sidebar bottom (`sidebar_bottom.rs`).
    pub(crate) bottom_panel: Option<crate::ceteris::PanelId>,
    /// The file tree is open as the bottom card (`workspace/file_tree/card.rs`).
    pub(crate) files_card: bool,
    /// How much of the bottom card shows while it unfolds or folds up.
    pub(crate) card_shown: std::cell::Cell<f32>,
    /// That card, rendered in [`sync`] and taken by the sidebar render.
    pub(crate) bottom_card: std::cell::RefCell<Option<AnyElement>>,
    /// Local or remote folders (`remote_folders.rs`).
    pub(crate) segment: super::remote_folders::Segment,
    /// What the other windows last saw of this window's tabs ([`TabSignature`]).
    pub(crate) published: Vec<TabSignature>,
    /// This window's dragged card height; `None` follows the saved setting.
    pub(crate) card_height: Option<f32>,
    /// The pending save of a dragged height (`sidebar_bottom.rs`).
    pub(crate) card_save: Option<gpui::Task<()>>,
}

/// The parts of a tab row the other windows draw (they list this window's
/// tabs under their folders). A change makes them redraw.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TabSignature {
    key: u64,
    folder: Option<FolderId>,
    title: SharedString,
    activity: crate::gpui_shell::terminal::view::SidebarActivity,
    glyph: Option<&'static str>,
    logo: bool,
    cwd_drift: Option<SharedString>,
}

impl SidebarState {
    pub(crate) fn close_launch_page(&mut self) {
        self.launch_page = None;
    }

    pub(crate) fn open_launch_page(&mut self, folder: FolderId, over: Option<u64>) {
        self.expanded.insert(folder.clone());
        self.launch_page = Some(LaunchPage { folder, over });
    }

    pub(crate) fn toggle_tag(&mut self, tag: &str) {
        if let Some(at) = self.tag_filter.iter().position(|t| t == tag) {
            self.tag_filter.remove(at);
        } else {
            self.tag_filter.push(tag.to_owned());
        }
    }

    pub(crate) fn toggle_status(&mut self, filter: StatusFilter) {
        self.status_filter = (self.status_filter != Some(filter)).then_some(filter);
    }
}

/// One tab as the filter rules see it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TabFacts {
    pub key: u64,
    pub folder: Option<FolderId>,
    pub status: Option<StatusFilter>,
}

/// A folder the list shows, with the tabs shown under it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct VisibleFolder {
    pub id: FolderId,
    pub temporary: bool,
    pub tabs: Vec<u64>,
    /// A status filter is on: the folder shows expanded with matching tabs.
    pub forced_open: bool,
}

/// Which folders and tabs the list shows.
///
/// `listed` is the folder list in order with each folder's tags. Folders that
/// only have open tabs (removed from the list while tabs run) follow as
/// temporary folders. Tag filters narrow by folder; a status filter keeps
/// only folders with a matching tab and shows only those tabs.
pub(crate) fn visible_folders(
    listed: &[(FolderId, Vec<String>)],
    tabs: &[TabFacts],
    tag_filter: &[String],
    status_filter: Option<StatusFilter>,
) -> Vec<VisibleFolder> {
    let mut folders: Vec<(FolderId, bool, &[String])> =
        listed.iter().map(|(id, tags)| (id.clone(), false, tags.as_slice())).collect();
    for tab in tabs {
        if let Some(folder) = &tab.folder
            && !folders.iter().any(|(id, ..)| id == folder)
        {
            folders.push((folder.clone(), true, &[]));
        }
    }
    folders
        .into_iter()
        .filter(|(_, _, tags)| crate::ceteris::folder_tags::matches_tags(tags, tag_filter))
        .filter_map(|(id, temporary, _)| {
            let tabs: Vec<u64> = tabs
                .iter()
                .filter(|tab| tab.folder.as_ref() == Some(&id))
                .filter(|tab| status_filter.is_none_or(|filter| tab.status == Some(filter)))
                .map(|tab| tab.key)
                .collect();
            if status_filter.is_some() && tabs.is_empty() {
                return None;
            }
            Some(VisibleFolder { id, temporary, tabs, forced_open: status_filter.is_some() })
        })
        .collect()
}

/// Per render bookkeeping that needs `&mut` workspace access. Called from the
/// workspace render before anything draws.
pub(crate) fn sync(
    workspace: &mut NebulaWorkspace,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) {
    folder_store::ensure(cx);
    // Folders for tabs opened outside the sidebar: the first cwd they report.
    let mut new_folders = Vec::new();
    let mut new_remote = Vec::new();
    // Tabs given a folder in this pass. A new tab is already active before its
    // shell reports a cwd, so the expand on activation below would miss it.
    let mut assigned = Vec::new();
    for (ix, key) in workspace.ceteris_terminal_keys() {
        if crate::ceteris::tab_folders::folder(key).is_some() {
            continue;
        }
        match super::remote_folders::folder_of_tab(workspace, ix, cx) {
            Some(Ok((profile, cwd))) => {
                let id = crate::ceteris::folders::ssh_folder_id(&profile, &cwd);
                crate::ceteris::tab_folders::set_folder(key, id);
                assigned.push(key);
                new_remote.push((profile, cwd));
                continue;
            },
            Some(Err(())) => continue,
            None => {},
        }
        let Some(cwd) = workspace.ceteris_first_pane_cwd(ix, cx) else { continue };
        match crate::ceteris::folders::local_folder_id(&cwd) {
            Ok(id) => {
                crate::ceteris::tab_folders::set_folder(key, id.clone());
                assigned.push(key);
                new_folders.push(id);
            },
            Err(error) => log::warn!("ceteris sidebar: tab {key} cwd {cwd:?}: {error}"),
        }
    }
    if !new_folders.is_empty() || !new_remote.is_empty() {
        let now = crate::ceteris::folders::now_ms();
        folder_store::mutate(window, cx, |folders| {
            for id in &new_folders {
                folders.ensure_local(std::path::Path::new(id), now)?;
            }
            for (profile, cwd) in &new_remote {
                folders.ensure_remote(profile, cwd, now)?;
            }
            Ok(())
        });
    }
    // Panes split off later share their tab's folder, so the agent tab tools
    // (`tab_control::folder_key`) group them with the tab.
    for panes in workspace.ceteris_tab_panes() {
        let Some(folder) =
            panes.first().and_then(|first| crate::ceteris::tab_folders::folder(*first))
        else {
            continue;
        };
        for pane in &panes[1..] {
            crate::ceteris::tab_folders::set_folder(*pane, folder.clone());
        }
    }
    let active = workspace.ceteris_active_key();
    let keys = workspace.ceteris_terminal_keys();
    let state = workspace.ceteris_sidebar_mut();
    if active != state.last_active {
        state.last_active = active;
        state.recent.keep(|key| keys.iter().any(|(_, k)| *k == key));
        if let Some(key) = active {
            state.recent.remember(key);
            if let Some(folder) = crate::ceteris::tab_folders::folder(key) {
                state.expanded.insert(folder);
            }
        }
        if state.launch_page.as_ref().is_some_and(|page| page.over != active) {
            state.launch_page = None;
        }
    } else if let Some(key) = active.filter(|key| assigned.contains(key))
        && let Some(folder) = crate::ceteris::tab_folders::folder(key)
    {
        state.expanded.insert(folder);
    }
    super::sidebar_bottom::prepare(workspace, window, cx);
    notify_other_windows(workspace, cx);
}

/// Other windows draw this window's tabs as faded rows, but a change here does
/// not invalidate them. When the rows they draw changed, notify them.
fn notify_other_windows(workspace: &mut NebulaWorkspace, cx: &mut Context<NebulaWorkspace>) {
    let me = cx.entity().entity_id();
    // Runs on every draw: with one window there is nobody to tell.
    if crate::gpui_shell::workspace::windowing::ceteris_windows::other_workspaces(cx, me).is_empty()
    {
        return;
    }
    let signature: Vec<TabSignature> = workspace
        .ceteris_tabs(cx)
        .into_iter()
        .map(|tab| TabSignature {
            key: tab.key,
            folder: tab.folder,
            title: tab.title,
            activity: tab.activity,
            glyph: tab.glyph,
            logo: tab.logo.is_some(),
            cwd_drift: tab.cwd_drift,
        })
        .collect();
    let state = workspace.ceteris_sidebar_mut();
    if state.published == signature {
        return;
    }
    state.published = signature;
    // Deferred: this runs inside the workspace render.
    cx.defer(move |cx| {
        for other in
            crate::gpui_shell::workspace::windowing::ceteris_windows::other_workspaces(cx, me)
        {
            other.update(cx, |_, cx| cx.notify());
        }
    });
}

/// The folder this window has selected: the new tab page's, else the active
/// tab's.
pub(crate) fn selected_folder(workspace: &NebulaWorkspace) -> Option<FolderId> {
    let state = workspace.ceteris_sidebar();
    if let Some(page) = &state.launch_page {
        return Some(page.folder.clone());
    }
    workspace.ceteris_active_key().and_then(crate::ceteris::tab_folders::folder)
}

/// Which tab indexes the TABS list shows: those of the selected folder, plus
/// tabs without a folder (documents, settings, tabs whose shell has not
/// reported a folder yet). `None` shows every tab.
///
/// The active tab gets no exception: under the new tab page of another folder
/// it is still active, but it belongs to the folder the user just left.
pub(crate) fn shown_tabs(workspace: &NebulaWorkspace) -> Option<HashSet<usize>> {
    let selected = selected_folder(workspace)?;
    Some(tabs_of(workspace, &selected).into_iter().collect())
}

fn tabs_of(workspace: &NebulaWorkspace, selected: &str) -> Vec<usize> {
    let keys = workspace.ceteris_terminal_keys();
    (0..workspace.ceteris_tab_count())
        .filter(|ix| {
            let Some((_, key)) = keys.iter().find(|(tab, _)| tab == ix) else { return true };
            in_strip_folder(*key, Some(selected))
        })
        .collect()
}

/// Whether the tab with first pane `key` belongs in the strip of `folder`.
/// Tabs without a folder and strips without a folder match everything.
pub(crate) fn in_strip_folder(key: u64, folder: Option<&str>) -> bool {
    let Some(folder) = folder else { return true };
    crate::ceteris::tab_folders::folder(key).is_none_or(|own| own == folder)
}

/// The folder whose tabs the top strip shows: the selected one, else (on the
/// settings page or a document tab) the folder of the last terminal tab, so
/// the strip does not fill with every folder's tabs there.
pub(crate) fn strip_folder(workspace: &NebulaWorkspace) -> Option<FolderId> {
    selected_folder(workspace).or_else(|| {
        workspace
            .ceteris_sidebar()
            .recent
            .back_target(None, |_| true)
            .and_then(crate::ceteris::tab_folders::folder)
    })
}

/// Tab indexes the top strip shows, in order, without the settings tab.
pub(crate) fn strip_tabs(workspace: &NebulaWorkspace) -> Vec<usize> {
    match strip_folder(workspace) {
        Some(folder) => tabs_of(workspace, &folder),
        None => (0..workspace.ceteris_tab_count()).collect(),
    }
}

/// Whether the TABS list shows tab `ix` (see [`shown_tabs`]).
pub(crate) fn tab_shown(shown: Option<&HashSet<usize>>, ix: usize) -> bool {
    shown.is_none_or(|shown| shown.contains(&ix))
}

/// Tab facts for the filters, from the workspace's tab snapshots.
pub(crate) fn tab_facts(tabs: &[crate::gpui_shell::workspace::CeterisTab]) -> Vec<TabFacts> {
    tabs.iter()
        .map(|tab| TabFacts {
            key: tab.key,
            folder: tab.folder.clone(),
            status: status_of(tab.activity, tab.active),
        })
        .collect()
}

/// Shows the new tab page for `folder` in this window.
pub(crate) fn open_new_tab_page(
    workspace: &mut NebulaWorkspace,
    folder: FolderId,
    cx: &mut Context<NebulaWorkspace>,
) {
    let over = workspace.ceteris_active_key();
    workspace.ceteris_sidebar_mut().open_launch_page(folder, over);
    cx.notify();
}

/// Opens a tab from a template in `folder`, counting the click.
pub(crate) fn launch_template(
    workspace: &mut NebulaWorkspace,
    folder: &FolderId,
    template_id: &str,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) {
    if folder.starts_with("ssh:") {
        super::remote_folders::launch(workspace, folder, template_id, window, cx);
        return;
    }
    let store = folder_store::get(cx);
    let Some(template) = store.templates.get(template_id).cloned() else {
        crate::gpui_shell::toast::toast(
            window,
            cx,
            crate::gpui_shell::toast::ToastKind::Warning,
            format!(
                "Template \"{template_id}\" no longer exists; pick another one on the new tab page"
            ),
        );
        return;
    };
    folder_store::record_usage(cx, template_id);
    log::info!("ceteris launch template={template_id} folder={folder}");
    // ADR-015: a folder where a tab opens stays in the list.
    let now = crate::ceteris::folders::now_ms();
    let path = std::path::PathBuf::from(folder);
    folder_store::mutate(window, cx, move |folders| folders.ensure_local(&path, now).map(|_| ()));
    let plan = crate::ceteris::template_launch::plan(&template);
    let pane_id = match open_planned(workspace, folder, &template, &plan, window, cx) {
        Ok(pane_id) => pane_id,
        Err(error) => {
            log::warn!("ceteris launch template={template_id}: {error}");
            crate::gpui_shell::toast::toast(
                window,
                cx,
                crate::gpui_shell::toast::ToastKind::Warning,
                error,
            );
            return;
        },
    };
    if plan.hold {
        crate::ceteris::template_launch::hold_on_exit(pane_id);
    }
    crate::tab_control::set_template(pane_id, template_id);
}

/// Opens the tab `plan` describes (`crate::ceteris::template_launch`): the
/// command typed into the folder's shell, or run directly as the tab's
/// process; with the template's environment variables either way.
///
/// # Errors
/// A direct command that cannot be found or is a script (localized), or
/// variables the launch refuses.
fn open_planned(
    workspace: &mut NebulaWorkspace,
    folder: &FolderId,
    template: &crate::ceteris::templates::Template,
    plan: &crate::ceteris::template_launch::LaunchPlan,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) -> Result<u64, String> {
    use crate::ceteris::template_launch::{DirectError, resolve_direct};
    if !plan.direct {
        if template.env.is_empty() {
            return Ok(workspace.ceteris_open_tab(folder, plan.typed.clone(), window, cx));
        }
        return workspace.ceteris_open_tab_with_env(
            folder,
            plan.typed.clone(),
            &template.env,
            window,
            cx,
        );
    }
    let language = crate::gpui_shell::config::ui_language(cx);
    let program = resolve_direct(&template.command, &crate::ceteris::templates::search_dirs())
        .map_err(|error| match error {
            DirectError::NotFound(command) => language.format(
                crate::i18n::Message::CeterisTemplatesErrorDirectMissing,
                &[("command", &command)],
            ),
            DirectError::Script(path) => language.format(
                crate::i18n::Message::CeterisTemplatesErrorDirectScript,
                &[("path", &path.display().to_string())],
            ),
        })?;
    let launch = crate::ceteris::template_env::direct(
        &template.name,
        &program,
        &template.args,
        &template.env,
    )?;
    Ok(workspace.ceteris_open_launch(folder, launch, window, cx))
}

/// The display name of every folder the sidebar can show.
pub(crate) fn folder_names(
    cx: &mut App,
    extra: &[FolderId],
) -> std::collections::HashMap<FolderId, String> {
    let store = folder_store::get(cx);
    let mut entries: Vec<(FolderId, String, Option<String>)> = store
        .folders
        .bookmarks()
        .iter()
        .map(|b| (b.folder_id(), b.path.clone(), b.display_name.clone()))
        .collect();
    for id in extra {
        if !entries.iter().any(|(known, ..)| known == id) {
            entries.push((id.clone(), id.clone(), None));
        }
    }
    crate::ceteris::folders::display_names(&entries)
}

pub(crate) fn shared(text: impl Into<SharedString>) -> SharedString {
    text.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(key: u64, folder: &str, status: Option<StatusFilter>) -> TabFacts {
        TabFacts { key, folder: Some(folder.into()), status }
    }

    #[test]
    fn listed_folders_keep_order_and_temporary_folders_follow() {
        let listed = vec![("b".into(), vec![]), ("a".into(), vec![])];
        let tabs = vec![tab(1, "a", None), tab(2, "z", None), tab(3, "a", None)];
        let shown = visible_folders(&listed, &tabs, &[], None);
        let ids: Vec<_> = shown.iter().map(|f| (f.id.as_str(), f.temporary)).collect();
        assert_eq!(ids, [("b", false), ("a", false), ("z", true)]);
        assert_eq!(shown[1].tabs, [1, 3]);
        assert!(!shown[1].forced_open);
    }

    #[test]
    fn tags_narrow_by_folder_and_status_keeps_matching_tabs_only() {
        let listed = vec![
            ("a".into(), vec!["paper".to_owned(), "r".to_owned()]),
            ("b".into(), vec!["paper".to_owned()]),
            ("c".into(), vec![]),
        ];
        let tabs = vec![
            tab(1, "a", Some(StatusFilter::Running)),
            tab(2, "a", None),
            tab(3, "b", Some(StatusFilter::NeedsYou)),
        ];
        let paper = visible_folders(&listed, &tabs, &["paper".into()], None);
        assert_eq!(paper.len(), 2);
        let both = visible_folders(&listed, &tabs, &["paper".into(), "r".into()], None);
        assert_eq!(both.len(), 1);
        let running = visible_folders(&listed, &tabs, &[], Some(StatusFilter::Running));
        assert_eq!(running.len(), 1);
        assert_eq!(running[0].tabs, [1]);
        assert!(running[0].forced_open);
        let combined =
            visible_folders(&listed, &tabs, &["paper".into()], Some(StatusFilter::NeedsYou));
        assert_eq!(combined.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["b"]);
    }

    #[test]
    fn launch_page_and_filter_toggles() {
        let mut state = SidebarState::default();
        state.open_launch_page("a".into(), Some(4));
        assert!(state.expanded.contains("a"));
        state.close_launch_page();
        assert!(state.launch_page.is_none());
        state.toggle_status(StatusFilter::Running);
        assert_eq!(state.status_filter, Some(StatusFilter::Running));
        state.toggle_status(StatusFilter::NeedsYou);
        assert_eq!(state.status_filter, Some(StatusFilter::NeedsYou));
        state.toggle_status(StatusFilter::NeedsYou);
        assert_eq!(state.status_filter, None);
        state.toggle_tag("x");
        state.toggle_tag("y");
        state.toggle_tag("x");
        assert_eq!(state.tag_filter, ["y"]);
    }
}
