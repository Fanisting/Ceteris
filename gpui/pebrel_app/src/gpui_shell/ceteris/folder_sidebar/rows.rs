//! Rows of the FOLDERS section: folder rows (list), pebbles (blocks), the
//! tab rows under an open folder, and the dashed quick launch strip the tab
//! row uses. The sidebar has no quick launch row: new tabs come from the tab
//! row's + and the strip beside it. List rows match Pebrel's TABS rows; an
//! opened pebble lists its tabs as Electron does (state dot, name, a ring
//! around the chosen one).
//!
//! Do not mutate folder data here except through `folder_store` and the
//! workspace bridge; do not add shortcuts (mouse first).

use std::sync::Arc;

use crate::gpui_shell::motion::{self, DRIFT};
use crate::gpui_shell::ceteris::switch_motion::{Fold, arrive, fold_arrow, lit, ring};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, Context, FontWeight, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, ParentElement as _, Render, RenderImage, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, img, px,
};
use gpui_component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};

use super::super::folder_store;
use super::super::status_filter::{StatusFilter, status_of};
use super::render::Frame;
use super::{EditTarget, VisibleFolder, launch_template, menus, open_new_tab_page};
use crate::ceteris::folder_tags;
use crate::gpui_shell::ceteris::look;
use crate::gpui_shell::workspace::{CeterisTab, NebulaWorkspace};
use crate::i18n::Message;

const STATUS_DOTS_MAX: usize = 5;

/// A row another feature draws with the selected folder's tabs; for example the model-effort feature's per folder agent
/// defaults row (`CC [Opus] [high]`). Append one entry per feature.
pub(crate) type FolderExtraFn =
    fn(&NebulaWorkspace, &str, &mut Context<NebulaWorkspace>) -> Option<AnyElement>;

static FOLDER_EXTRAS: &[FolderExtraFn] = &[model_effort_row];

/// The model-effort feature's folder row (`CC [Opus] [high]`) for the Claude
/// Code and Codex agents that have tabs in this folder in this window.
fn model_effort_row(
    workspace: &NebulaWorkspace,
    folder: &str,
    cx: &mut Context<NebulaWorkspace>,
) -> Option<AnyElement> {
    let tabs: Vec<usize> = workspace
        .ceteris_terminal_keys()
        .into_iter()
        .filter(|(_, key)| crate::ceteris::tab_folders::folder(*key).as_deref() == Some(folder))
        .map(|(ix, _)| ix)
        .collect();
    let mut agents = Vec::new();
    for (ix, view) in workspace.ceteris_terminal_views() {
        if !tabs.contains(&ix) {
            continue;
        }
        if let Some(agent) = view.read(cx).ceteris_model_agent()
            && !agents.contains(&agent)
        {
            agents.push(agent);
        }
    }
    if agents.is_empty() {
        return None;
    }
    agents.sort_by_key(|agent| *agent != crate::ceteris::agent_model::ModelAgent::Claude);
    let columns = crate::gpui_shell::ceteris::model_effort::RowColumns {
        tag_center: PEBBLE_TAB_PAD + PEBBLE_RING + PEBBLE_DOT / 2.0,
        buttons_start: PEBBLE_TAB_PAD + PEBBLE_RING + PEBBLE_DOT + PEBBLE_DOT_GAP,
    };
    Some(crate::gpui_shell::ceteris::model_effort::folder_row(folder, &agents, &columns, cx))
}
const TAB_INDENT: f32 = 26.0;

/// Drag payload of a folder row, for reordering the list and for opening a
/// tab when dropped on the tab area ([`folder_drop_target`]).
#[derive(Clone)]
pub(crate) struct FolderDrag {
    pub id: String,
    pub name: SharedString,
}

struct FolderDragPreview(SharedString);

impl Render for FolderDragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .rounded(crate::gpui_shell::ceteris::look::block_radius())
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .shadow_md()
            .child(self.0.clone())
    }
}

fn tooltip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView {
    let text = text.into();
    move |window, cx| gpui_component::tooltip::Tooltip::new(text.clone()).build(window, cx)
}

pub(super) fn list(
    workspace: &NebulaWorkspace,
    frame: &Frame,
    shown: &[VisibleFolder],
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) -> AnyElement {
    // Folders glide to new places when they are reordered, fade in when added
    // and fold shut when removed.
    let flow = folder_flow("ceteris-folder-list-flow", frame, shown, window, cx);
    let mut rows: Vec<AnyElement> = removed_rows(&flow, None, frame, cx);
    let status_on = workspace.ceteris_sidebar().status_filter.is_some();
    for (position, folder) in shown.iter().enumerate() {
        let expanded =
            folder.forced_open || workspace.ceteris_sidebar().expanded.contains(&folder.id);
        let mut group =
            v_flex().w_full().child(folder_row(workspace, frame, folder, position, expanded, cx));
        let fold = Fold::new(&folder.id, expanded, window, cx);
        if fold.moving() {
            flow.follow();
        }
        if fold.visible() {
            let mut inside: Vec<AnyElement> = Vec::new();
            for key in &folder.tabs {
                if let Some(tab) = frame.tabs.iter().find(|t| t.key == *key) {
                    inside.push(tab_row(workspace, frame, tab, TAB_INDENT, window, cx));
                }
            }
            if !status_on && frame.selected.as_ref() == Some(&folder.id) {
                for extra in FOLDER_EXTRAS {
                    inside.extend(extra(workspace, &folder.id, cx));
                }
            }
            if !inside.is_empty() {
                let gap = px(frame.metrics.row_gap);
                group = group.child(fold.wrap(v_flex().w_full().pt(gap).gap(gap).children(inside)));
            }
        }
        let key = motion::key(&folder.id);
        let arrival = flow.arrival(key);
        let slot = flow.slot(key, group.opacity(arrival)).lift(DRIFT * (1.0 - arrival));
        rows.push(slot.into_any_element());
        rows.extend(removed_rows(&flow, Some(key), frame, cx));
    }
    if shown.is_empty() && status_on {
        rows.push(
            div()
                .px_3()
                .py_1()
                .text_size(px(12.0))
                .text_color(cx.theme().muted_foreground)
                .child(frame.language.text(Message::CeterisSidebarNoMatch))
                .into_any_element(),
        );
    }
    v_flex()
        .id("ceteris-folder-list")
        .w_full()
        .min_h_0()
        .overflow_y_scroll()
        .child(flow.anchor(
            v_flex().w_full().flex_shrink_0().gap(px(frame.metrics.row_gap)).children(rows),
            None,
        ))
        .into_any_element()
}

/// The motion state of the folder rows or blocks, told which are shown now.
fn folder_flow(
    id: &'static str,
    frame: &Frame,
    shown: &[VisibleFolder],
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) -> motion::Flow {
    let flow = motion::flow(window, cx, id);
    let folders: Vec<(u64, SharedString)> = shown
        .iter()
        .map(|folder| {
            let name = frame.names.get(&folder.id).unwrap_or(&folder.id);
            (motion::key(&folder.id), name.clone().into())
        })
        .collect();
    let revision = motion::key(folders.iter().map(|(key, _)| *key).collect::<Vec<_>>());
    flow.sync(revision, true, || folders);
    flow
}

/// Copies of the folder rows removed from behind row `after`, folding shut.
fn removed_rows(
    flow: &motion::Flow,
    after: Option<u64>,
    frame: &Frame,
    cx: &Context<NebulaWorkspace>,
) -> Vec<AnyElement> {
    let m = frame.metrics;
    flow.leaving::<SharedString>()
        .into_iter()
        .filter(|(key, ..)| flow.after(*key) == after)
        .filter_map(|(key, name, share)| {
            // Laid out like `folder_row`.
            let copy = h_flex()
                .w_full()
                .h(px(m.row_height))
                .px_2()
                .gap_2()
                .items_center()
                .text_color(cx.theme().muted_foreground)
                .child(div().w(px(16.0)).flex_shrink_0())
                .child(Icon::new(IconName::Folder).small().flex_shrink_0())
                .child(div().min_w_0().truncate().text_size(px(m.label_px)).child(name));
            flow.collapse(key, share, m.row_gap, copy)
        })
        .collect()
}

fn status_color(status: Option<StatusFilter>, cx: &Context<NebulaWorkspace>) -> gpui::Hsla {
    match status {
        Some(StatusFilter::Running) => cx.theme().success,
        Some(StatusFilter::NeedsYou) => cx.theme().warning,
        // A quiet tab keeps a coloured dot too (user, 2026-12-07): the
        // theme's accent, so running and needs-you still stand out.
        None => cx.theme().primary,
    }
}

/// One dot per tab of the folder in this window, up to five, then +N.
fn status_dots(frame: &Frame, folder: &str, cx: &Context<NebulaWorkspace>) -> Option<AnyElement> {
    let tabs: Vec<&CeterisTab> =
        frame.tabs.iter().filter(|t| t.folder.as_deref() == Some(folder)).collect();
    if tabs.is_empty() {
        return None;
    }
    let extra = tabs.len().saturating_sub(STATUS_DOTS_MAX);
    Some(
        // 3 px between 5 px dots: a group of marks, tighter than the grid.
        h_flex()
            .gap(px(3.0))
            .flex_shrink_0()
            .items_center()
            .children(tabs.iter().take(STATUS_DOTS_MAX).map(|tab| {
                div()
                    .size(px(5.0))
                    .rounded_full()
                    .bg(status_color(status_of(tab.activity, tab.active), cx))
            }))
            .when(extra > 0, |dots| {
                dots.child(
                    div()
                        .text_size(px(10.0))
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("+{extra}")),
                )
            })
            .into_any_element(),
    )
}

/// The folder's tag dots, `None` without tags: an empty box would still take
/// its row's gap and push the name off centre in a pebble.
fn tag_dots(tags: &[String], colors: &folder_tags::TagColors) -> Option<AnyElement> {
    if tags.is_empty() {
        return None;
    }
    // 2 px between 6 px dots: a group of marks, tighter than the grid.
    let dots = h_flex().gap(px(2.0)).flex_shrink_0().children(tags.iter().take(4).map(|tag| {
        div().size(px(6.0)).rounded_full().bg(gpui::rgb(folder_tags::tag_color_rgb(tag, colors)))
    }));
    Some(dots.into_any_element())
}

/// Click on a folder: its tab when it has exactly one, else its new tab page,
/// where the strip above lists the tabs (user, 2026-12-26). A click on the
/// folder already shown changes nothing.
pub(crate) fn select_folder(
    workspace: &mut NebulaWorkspace,
    folder: &str,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) {
    workspace.ceteris_sidebar_mut().expanded.insert(folder.to_owned());
    let tabs = workspace.ceteris_tabs(cx);
    let in_folder: Vec<&CeterisTab> =
        tabs.iter().filter(|t| t.folder.as_deref() == Some(folder)).collect();
    let current = workspace.ceteris_active_key();
    let page_open = workspace.ceteris_sidebar().launch_page.is_some();
    if page_open || !in_folder.iter().any(|t| Some(t.key) == current) {
        match in_folder[..] {
            [only] => workspace.ceteris_activate_tab(only.ix, window, cx),
            _ => open_new_tab_page(workspace, folder.to_owned(), cx),
        }
    }
    cx.notify();
}

/// Wraps the tab area so a folder row dropped on it opens a tab in that
/// folder with its launch template (Electron `MainPane` path drop). Explorer
/// drops are the terminal's own (they type the paths) and pass through.
pub(crate) fn folder_drop_target(
    content: AnyElement,
    cx: &mut Context<NebulaWorkspace>,
) -> AnyElement {
    let ring = cx.theme().ring;
    div()
        .id("ceteris-folder-drop-target")
        .size_full()
        .drag_over::<FolderDrag>(move |style, _, _, _| style.border_2().border_color(ring))
        .on_drop(cx.listener(|this, drag: &FolderDrag, window, cx| {
            cx.stop_propagation();
            log::info!("ceteris folder dropped on the tab area folder={}", drag.id);
            launch_default(this, &drag.id, window, cx);
        }))
        .child(content)
        .into_any_element()
}

/// Double click: launch the folder's template, else the default template.
pub(super) fn launch_default(
    workspace: &mut NebulaWorkspace,
    folder: &str,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) {
    let store = folder_store::get(cx);
    let template = store
        .folders
        .get(folder)
        .and_then(|b| b.default_template_id.clone())
        .unwrap_or_else(|| store.templates.default_template_id.clone());
    launch_template(workspace, &folder.to_owned(), &template, window, cx);
}

fn folder_row(
    workspace: &NebulaWorkspace,
    frame: &Frame,
    folder: &VisibleFolder,
    position: usize,
    expanded: bool,
    cx: &mut Context<NebulaWorkspace>,
) -> AnyElement {
    let store = folder_store::get(cx);
    let bookmark = store.folders.get(&folder.id);
    let tags = bookmark.map(|b| b.tags.clone()).unwrap_or_default();
    let colors = store.folders.tag_colors().clone();
    let unreachable = store.unreachable.contains(&folder.id);
    let theme = cx.theme();
    let (muted, hover, active_bg, active_fg, drop_bg, warning) = (
        theme.muted_foreground,
        theme.list_hover,
        theme.sidebar_accent,
        theme.sidebar_accent_foreground,
        theme.drop_target,
        theme.warning,
    );
    let m = frame.metrics;
    let selected = frame.selected.as_ref() == Some(&folder.id);
    // One filled row at a time: an open folder leaves the fill to its chosen
    // tab, which shows right below it.
    let filled = selected
        && !(expanded
            && frame.tabs.iter().any(|tab| tab.active && folder.tabs.contains(&tab.key)));
    let name: SharedString =
        frame.names.get(&folder.id).cloned().unwrap_or_else(|| folder.id.clone()).into();
    let id = folder.id.clone();
    let editing = workspace
        .ceteris_sidebar()
        .edit
        .as_ref()
        .filter(|edit| matches!(&edit.target, EditTarget::RenameFolder(f) | EditTarget::AddTag(f) if *f == folder.id))
        .map(|edit| edit.input.clone());
    let path_tip: SharedString = if unreachable {
        format!("{}\n{}", folder.id, frame.language.text(Message::CeterisSidebarUnreachable)).into()
    } else if folder.temporary {
        format!("{}\n{}", folder.id, frame.language.text(Message::CeterisSidebarTemporary)).into()
    } else {
        folder.id.clone().into()
    };
    let (click_id, dbl_id, menu_id, toggle_id, drop_id) =
        (id.clone(), id.clone(), id.clone(), id.clone(), id.clone());
    let row = h_flex()
        .id(("ceteris-folder", position))
        .debug_selector(move || format!("ceteris-folder-{position}"))
        .w_full()
        .h(px(m.row_height))
        .px_2()
        .gap_2()
        .items_center()
        .overflow_hidden()
        .rounded(crate::gpui_shell::ceteris::look::block_radius())
        .font_weight(FontWeight::NORMAL)
        .cursor_pointer()
        .tooltip(tooltip(path_tip))
        .relative()
        .child(lit("folder-on", filled, active_bg, look::block_radius()))
        .when(selected, |row| row.text_color(active_fg))
        .when(!selected, |row| row.text_color(muted))
        .when(!filled, move |row| row.hover(move |s| s.bg(hover)))
        .when(unreachable || folder.temporary, |row| row.opacity(0.6))
        .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
            if event.click_count() >= 2 {
                launch_default(this, &dbl_id, window, cx);
            } else {
                select_folder(this, &click_id, window, cx);
            }
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                menus::open_folder_menu(this, menu_id.clone(), event.position, window, cx);
            }),
        )
        .when(!folder.temporary, |row| {
            row.on_drag(FolderDrag { id: id.clone(), name: name.clone() }, |drag, _, _, cx| {
                cx.new(|_| FolderDragPreview(drag.name.clone()))
            })
            .drag_over::<FolderDrag>(move |style, _, _, _| style.bg(drop_bg))
            .on_drop(cx.listener(move |_, drag: &FolderDrag, window, cx| {
                let target = drop_id.clone();
                let moving = drag.id.clone();
                folder_store::mutate(window, cx, move |folders| {
                    let to = folders
                        .bookmarks()
                        .iter()
                        .position(|b| b.folder_id() == target)
                        .unwrap_or(usize::MAX);
                    folders.move_to(&moving, to)
                });
            }))
        })
        .child(
            h_flex()
                .id(("ceteris-folder-chevron", position))
                .w(px(16.0))
                .h_full()
                .flex_shrink_0()
                .items_center()
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    let state = this.ceteris_sidebar_mut();
                    if !state.expanded.remove(&toggle_id) {
                        state.expanded.insert(toggle_id.clone());
                    }
                    cx.notify();
                }))
                .child(fold_arrow("folder-arrow", expanded, |icon| icon.size(px(look::ROW_ICON)))),
        )
        .child(
            look::row_icon(if selected { IconName::FolderOpen } else { IconName::Folder })
                .flex_shrink_0(),
        );
    let row = match editing {
        Some(input) => row.child(
            div().flex_1().min_w_0().child(gpui_component::input::Input::new(&input).xsmall()),
        ),
        None => {
            row.child(div().flex_1().min_w_0().truncate().text_size(px(m.label_px)).child(name))
        },
    };
    row.when(unreachable, |row| {
        row.child(look::row_icon(IconName::TriangleAlert).text_color(warning))
    })
    .children(tag_dots(&tags, &colors))
    .children(status_dots(frame, &folder.id, cx))
    .into_any_element()
}

pub(super) fn tab_icon(tab: &CeterisTab, cx: &Context<NebulaWorkspace>) -> AnyElement {
    if let Some(logo) = &tab.logo {
        return img(logo.clone()).size(px(16.0)).flex_shrink_0().into_any_element();
    }
    match tab.glyph {
        Some(glyph) => div()
            .w(px(16.0))
            .flex_shrink_0()
            .font_family(SharedString::from(crate::font_install::SYMBOL_FONT_FAMILY))
            .text_color(cx.theme().muted_foreground)
            .child(glyph)
            .into_any_element(),
        None => look::row_icon(IconName::SquareTerminal).flex_shrink_0().into_any_element(),
    }
}

pub(super) fn tab_row(
    workspace: &NebulaWorkspace,
    frame: &Frame,
    tab: &CeterisTab,
    indent: f32,
    _window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) -> AnyElement {
    let m = frame.metrics;
    let theme = cx.theme();
    let (muted, hover, active_bg, active_fg) = (
        theme.muted_foreground,
        theme.list_hover,
        theme.sidebar_accent,
        theme.sidebar_accent_foreground,
    );
    let ix = tab.ix;
    let key = tab.key;
    let status = workspace.ceteris_status_glyph(tab.activity, tab.active, m.label_px, cx);
    let icon = tab_icon(tab, cx);
    let drift = tab
        .cwd_drift
        .clone()
        .filter(|_| tab.renaming.is_none())
        .map(|cwd| cwd_drift_icon(key, &cwd, frame.language, cx));
    let title: AnyElement = match &tab.renaming {
        Some(input) => div()
            .flex_1()
            .min_w_0()
            .child(gpui_component::input::Input::new(input).xsmall())
            .into_any_element(),
        None => div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_size(px(m.label_px))
            .child(tab.title.clone())
            .into_any_element(),
    };
    h_flex()
        .id(("ceteris-tab", key as usize))
        .debug_selector(move || format!("ceteris-tab-{key}"))
        .w_full()
        .h(px(m.row_height))
        .pl(px(indent))
        .pr_2()
        .gap_2()
        .items_center()
        .overflow_hidden()
        .rounded(crate::gpui_shell::ceteris::look::block_radius())
        .font_weight(FontWeight::NORMAL)
        .cursor_pointer()
        .relative()
        .child(lit("tab-on", tab.active, active_bg, look::block_radius()))
        .when(tab.active, |row| row.text_color(active_fg))
        .when(!tab.active, move |row| row.text_color(muted).hover(move |s| s.bg(hover)))
        .map(|row| {
            if tab.foreign {
                // Held by another window: one owner per tab, so a click
                // brings that window and pane forward instead of moving it.
                return row.opacity(0.55).on_click(move |_, _, cx| {
                    crate::gpui_shell::workspace::windowing::focus_notification(Some(key), cx);
                });
            }
            row.on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                if event.click_count() >= 2 {
                    this.ceteris_rename_tab(ix, window, cx);
                } else {
                    this.ceteris_activate_tab(ix, window, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.ceteris_open_tab_menu(ix, event.position, window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.ceteris_close_tab(ix, window, cx);
                }),
            )
        })
        .child(h_flex().w(px(14.0)).flex_shrink_0().justify_center().children(status))
        .child(icon)
        .child(title)
        .children(drift)
        .when(tab.foreign, |row| row.child(look::row_icon(IconName::ExternalLink)))
        .into_any_element()
}

/// ADR-008: the tab stays in its folder after a `cd`; this icon says the
/// shell is elsewhere and its tooltip names the real cwd.
fn cwd_drift_icon(
    key: u64,
    cwd: &str,
    language: crate::display::UiLanguage,
    cx: &Context<NebulaWorkspace>,
) -> AnyElement {
    let text = language.format(Message::CeterisWindowsCwdDrift, &[("cwd", cwd)]);
    div()
        .id(("ceteris-tab-cwd-drift", key as usize))
        .debug_selector(move || format!("ceteris-tab-cwd-drift-{key}"))
        .flex_shrink_0()
        .child(look::row_icon(IconName::TriangleAlert).text_color(cx.theme().warning))
        .tooltip(tooltip(text))
        .into_any_element()
}

/// Logo image of a template's agent, if Pebrel ships one.
fn template_logo(
    workspace: &NebulaWorkspace,
    command: &str,
    cx: &Context<NebulaWorkspace>,
) -> Option<Arc<RenderImage>> {
    let logo = crate::display::ai_logo_for_program(command)?;
    workspace.ceteris_logo(logo, cx.theme().is_dark())
}

/// A template's icon: the agent logo when there is one, else its emoji.
pub(crate) fn template_icon(
    workspace: &NebulaWorkspace,
    template: &crate::ceteris::templates::Template,
    size: f32,
    cx: &Context<NebulaWorkspace>,
) -> AnyElement {
    match template_logo(workspace, &template.command, cx) {
        Some(logo) => img(logo).size(px(size)).flex_shrink_0().into_any_element(),
        None if template.is_shell() => Icon::new(IconName::SquareTerminal)
            .with_size(px(size))
            .flex_shrink_0()
            .into_any_element(),
        None => div()
            .flex_shrink_0()
            .text_size(px(size * 0.85))
            .child(template.icon.clone())
            .into_any_element(),
    }
}

/// The dashed quick launch strip for `folder` in the tab row: one icon per
/// quick launch agent (the filled + beside it opens the new tab page); right
/// click picks the agents. Returns the strip and how many icons it shows.
fn ghost_strip(
    workspace: &NebulaWorkspace,
    folder: &str,
    height: f32,
    cx: &mut Context<NebulaWorkspace>,
) -> (gpui::Stateful<gpui::Div>, usize) {
    let templates = quick_launch_templates(cx);
    let theme = cx.theme();
    let (border, hover) = (theme.border, theme.list_hover);
    let mut row = h_flex()
        .id("ceteris-ghost-tab")
        .debug_selector(|| "ceteris-ghost-tab".into())
        .h(px(height))
        .px_1()
        .gap_1()
        .items_center()
        .border_1()
        .border_dashed()
        .border_color(border)
        .rounded(crate::gpui_shell::ceteris::look::block_radius())
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                menus::open_quick_launch_menu(this, event.position, window, cx);
            }),
        );
    for template in &templates {
        let icon = template_icon(workspace, template, 16.0, cx);
        let id = template.id.clone();
        let folder_id = folder.to_owned();
        row = row.child(
            h_flex()
                .id(SharedString::from(format!("ceteris-ghost-{}", template.id)))
                .size(px(24.0))
                .items_center()
                .justify_center()
                .rounded(crate::gpui_shell::ceteris::look::small_radius())
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .tooltip(tooltip(template.name.clone()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    launch_template(this, &folder_id, &id, window, cx);
                }))
                .child(icon),
        );
    }
    let shown = templates.len();
    (row, shown)
}

/// The installed quick launch agents, in the user's order.
fn quick_launch_templates(cx: &mut gpui::App) -> Vec<crate::ceteris::templates::Template> {
    let store = folder_store::get(cx);
    let installed = store.installed.clone();
    store
        .settings
        .quick_launch
        .iter()
        .filter_map(|id| store.templates.get(id).cloned())
        .filter(|t| installed.as_ref().is_none_or(|ids| ids.contains(&t.id)))
        .collect()
}

/// Logical width [`top_ghost`] takes in the title bar (0 when it is not
/// drawn), so the tab strip can leave room for it. Each item is a 24 px
/// button plus the 4 px gap; the rest is the dashed border, the padding and
/// the outer margin. Rounded up: an estimate a little wide only narrows the
/// tabs, a short one pushes the window buttons out of the window.
pub(crate) fn top_ghost_width(workspace: &NebulaWorkspace, cx: &mut gpui::App) -> f32 {
    let agents = quick_launch_templates(cx).len();
    if super::selected_folder(workspace).is_none() || agents == 0 {
        return 0.0;
    }
    ghost_width(agents)
}

/// The tab row's box holds the agents only (no + of its own).
fn ghost_width(agents: usize) -> f32 {
    26.0 + 28.0 * agents as f32
}

/// The ghost tab at the end of the top tab strip. It launches in the
/// selected folder: the open new tab page's, else the active tab's. `None`
/// when no folder is selected. While the sidebar is hidden it carries the
/// sidebar's menus; while the sidebar shows (the Ceteris layout) the sidebar
/// draws them. Drawing the open menu in both places paints its focused
/// element twice in one frame, which GPUI's accessibility tree rejects (a
/// panic in debug builds).
pub(crate) fn top_ghost(
    workspace: &NebulaWorkspace,
    height: f32,
    cx: &mut Context<NebulaWorkspace>,
) -> Option<AnyElement> {
    let folder = super::selected_folder(workspace)?;
    let (strip, shown) = ghost_strip(workspace, &folder, height, cx);
    if shown == 0 {
        return None;
    }
    Some(
        strip
            .debug_selector(|| "ceteris-top-ghost-tab".into())
            .mx_1()
            .when(!workspace.ceteris_top_sidebar(cx), |strip| {
                strip.children(menus::render_menu(workspace.ceteris_sidebar()))
            })
            .into_any_element(),
    )
}

/// Pebble view: folders as filled blocks that wrap like words, each as wide
/// as its name (cut only at the sidebar width), drawn as Electron's
/// `.path-block-card` (folder-blocks.css): block radius, a container fill, no
/// outline; the chosen folder gets a 1.5 px primary ring and no other fill. A click opens that
/// folder's tabs under a back row; a drag onto another pebble reorders the
/// list (saved in bookmarks.json), like dragging folder rows.
pub(super) fn blocks(
    workspace: &NebulaWorkspace,
    frame: &Frame,
    shown: &[VisibleFolder],
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) -> AnyElement {
    let open = workspace.ceteris_sidebar().block_open.clone();
    if let Some(open) = open.filter(|id| shown.iter().any(|f| &f.id == id)) {
        return open_block(workspace, frame, shown, &open, cx);
    }
    // Pebbles glide to new places, also from line to line, and fade in and out.
    let flow = folder_flow("ceteris-folder-block-flow", frame, shown, window, cx);
    let theme = cx.theme();
    let (fill, primary, fg, hover, drop_bg) =
        (theme.secondary, theme.primary, theme.foreground, theme.list_hover, theme.drop_target);
    let colors = folder_store::get(cx).folders.tag_colors().clone();
    // Pebbles fill each line like words, 4 apart both ways. 16 from the header
    // row (the section's 8 px gap plus 8), the same as from the status filters
    // to the bottom buttons.
    let mut wrap = h_flex()
        .relative()
        .w_full()
        .flex_shrink_0()
        .flex_wrap()
        .items_center()
        .gap(px(PEBBLE_GAP));
    for (position, folder) in shown.iter().enumerate() {
        let selected = frame.selected.as_ref() == Some(&folder.id);
        let name: SharedString =
            frame.names.get(&folder.id).cloned().unwrap_or_else(|| folder.id.clone()).into();
        let tags = folder_store::get(cx)
            .folders
            .get(&folder.id)
            .map(|b| b.tags.clone())
            .unwrap_or_default();
        let (open_id, menu_id, drop_id) = (folder.id.clone(), folder.id.clone(), folder.id.clone());
        let drag = FolderDrag { id: folder.id.clone(), name: name.clone() };
        let dots = status_dots(frame, &folder.id, cx);
        let pebble = h_flex()
            .id(("ceteris-pebble", position))
            .debug_selector(move || format!("ceteris-pebble-{position}"))
            .h(px(PEBBLE_H))
            .max_w_full()
            .min_w_0()
            .px(px(PEBBLE_PAD_X))
            .gap(px(PEBBLE_GAP))
            .items_center()
            .rounded(crate::gpui_shell::ceteris::look::block_radius())
            .bg(fill)
            // Every pebble has the ring's width so the choice moving does
            // not resize pebbles and reflow the rows (Electron uses an
            // inset shadow for the same reason).
            .border(px(PEBBLE_RING))
            .border_color(gpui::transparent_black())
            .relative()
            .child(ring("pebble-on", selected, primary, PEBBLE_RING, look::block_radius()))
            .text_color(fg)
            .text_size(px(12.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .cursor_pointer()
            .hover(move |s| s.bg(fill.blend(hover)))
            .when(folder.temporary, |p| p.opacity(0.6))
            .when(!folder.temporary, |pebble| {
                pebble
                    .on_drag(drag, |drag, _, _, cx| {
                        cx.new(|_| FolderDragPreview(drag.name.clone()))
                    })
                    .drag_over::<FolderDrag>(move |style, _, _, _| style.bg(drop_bg))
                    .on_drop(cx.listener(move |_, drag: &FolderDrag, window, cx| {
                        let (moving, target) = (drag.id.clone(), drop_id.clone());
                        log::info!("ceteris pebble dropped folder={moving} onto={target}");
                        folder_store::mutate(window, cx, move |folders| {
                            folders.move_onto(&moving, &target)
                        });
                    }))
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.ceteris_sidebar_mut().block_open = Some(open_id.clone());
                select_folder(this, &open_id, window, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    menus::open_folder_menu(this, menu_id.clone(), event.position, window, cx);
                }),
            )
            .children(tag_dots(&tags, &colors))
            .child(div().min_w_0().truncate().child(name))
            .children(dots);
        let key = motion::key(&folder.id);
        let arrival = flow.arrival(key);
        let pebble = div().max_w_full().min_w_0().opacity(arrival).child(pebble);
        wrap = wrap.child(flow.slot(key, pebble).lift(DRIFT * (1.0 - arrival)));
    }
    // Coming back from an opened folder, the pebbles fade in. No drift: they
    // start at the sidebar's edge, which would cut the chosen one's ring. An
    // opened folder comes from the right.
    let ghosts: Vec<AnyElement> = flow
        .leaving::<SharedString>()
        .into_iter()
        .filter_map(|(key, name, opacity)| {
            let copy = h_flex()
                .size_full()
                .px(px(PEBBLE_PAD_X + PEBBLE_RING))
                .items_center()
                .rounded(look::block_radius())
                .bg(fill)
                .text_color(fg)
                .text_size(px(12.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(div().min_w_0().truncate().child(name));
            flow.ghost(key, opacity, copy)
        })
        .collect();
    let list = div()
        .id("ceteris-folder-blocks")
        .w_full()
        .min_h_0()
        .mt_2()
        .overflow_y_scroll()
        .child(flow.anchor(wrap.children(ghosts), None));
    let page = v_flex().w_full().min_h_0().child(list);
    arrive("ceteris-folder-page-all", page, 0.0, 0.0, cx)
}

fn open_block(
    workspace: &NebulaWorkspace,
    frame: &Frame,
    shown: &[VisibleFolder],
    open: &str,
    cx: &mut Context<NebulaWorkspace>,
) -> AnyElement {
    let folder = shown.iter().find(|f| f.id == open).expect("caller checked the folder is shown");
    let theme = cx.theme();
    // The head reads as the page title of the opened folder (Electron
    // `.path-open-folder-head`, on-surface colour).
    let (fg, hover) = (theme.foreground, theme.list_hover);
    let colors = folder_store::get(cx).folders.tag_colors().clone();
    let tags = folder_store::get(cx).folders.get(open).map(|b| b.tags.clone()).unwrap_or_default();
    let name: SharedString =
        frame.names.get(open).cloned().unwrap_or_else(|| open.to_owned()).into();
    let new_folder = open.to_owned();
    let mut column = v_flex().w_full().gap(px(frame.metrics.row_gap)).child(
        h_flex()
            .id("ceteris-pebble-back")
            .h(px(frame.metrics.row_height))
            .px_2()
            .gap_2()
            .items_center()
            .rounded(crate::gpui_shell::ceteris::look::block_radius())
            .text_color(fg)
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .tooltip(tooltip(frame.language.text(Message::CeterisSidebarBackToAll)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.ceteris_sidebar_mut().block_open = None;
                cx.notify();
            }))
            .child(look::row_icon(IconName::ChevronLeft))
            .child(div().flex_1().min_w_0().truncate().child(name))
            .children(tag_dots(&tags, &colors))
            .child(
                h_flex()
                    .id("ceteris-pebble-new")
                    .size(px(look::CHIP))
                    .items_center()
                    .justify_center()
                    .rounded(crate::gpui_shell::ceteris::look::item_radius())
                    .hover(move |s| s.bg(hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        open_new_tab_page(this, new_folder.clone(), cx);
                    }))
                    .child(Icon::new(IconName::SquareTerminal).with_size(px(look::BUTTON_ICON))),
            ),
    );
    // Electron's opened folder: the model line (ADR-038), then the tabs.
    if workspace.ceteris_sidebar().status_filter.is_none() {
        for extra in FOLDER_EXTRAS {
            column = column.children(extra(workspace, open, cx));
        }
    }
    for key in &folder.tabs {
        if let Some(tab) = frame.tabs.iter().find(|t| t.key == *key) {
            column = column.child(pebble_tab_row(frame, tab, cx));
        }
    }
    arrive(SharedString::from(format!("ceteris-folder-page-{open}")), column, DRIFT, 0.0, cx)
}

/// Width of the ring around the chosen pebble and the chosen tab of an
/// opened pebble: a thin outline, not on the spacing grid.
const PEBBLE_RING: f32 = 1.5;
/// A pebble: 28 high on the 4 px grid and as wide as its name, 8 from its
/// ends to the text, 4 from its dots to the name and to the next pebble. Kept
/// tight on purpose: with 12 and 8 only two common names fit a line, so the
/// folders read as a table of two columns instead of words filling a line.
const PEBBLE_H: f32 = 28.0;
const PEBBLE_PAD_X: f32 = 8.0;
const PEBBLE_GAP: f32 = 4.0;
/// Padding of an opened pebble's tab row inside its ring, the same at both
/// ends.
const PEBBLE_TAB_PAD: f32 = 16.0;
/// The state dot of an opened pebble's tab row, and its gap to the name
/// (8, the small icon to label gap).
const PEBBLE_DOT: f32 = 9.0;
const PEBBLE_DOT_GAP: f32 = 8.0;

/// A tab under an opened pebble, as Electron draws it there
/// (`.path-open-folder .session-item`): a status dot and the name, no icon.
/// The chosen tab is outlined like the pebbles (a ring, no fill). Clicks and
/// menus are those of [`tab_row`].
fn pebble_tab_row(
    frame: &Frame,
    tab: &CeterisTab,
    cx: &mut Context<NebulaWorkspace>,
) -> AnyElement {
    let theme = cx.theme();
    let (fg, muted, hover, primary) =
        (theme.foreground, theme.muted_foreground, theme.list_hover, theme.primary);
    let dot = status_color(status_of(tab.activity, tab.active), cx);
    let key = tab.key;
    let ix = tab.ix;
    let drift = tab
        .cwd_drift
        .clone()
        .filter(|_| tab.renaming.is_none())
        .map(|cwd| cwd_drift_icon(key, &cwd, frame.language, cx));
    let title: AnyElement = match &tab.renaming {
        Some(input) => div()
            .flex_1()
            .min_w_0()
            .child(gpui_component::input::Input::new(input).xsmall())
            .into_any_element(),
        None => div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_size(px(13.0))
            .child(tab.title.clone())
            .into_any_element(),
    };
    h_flex()
        .id(("ceteris-pebble-tab", key as usize))
        .debug_selector(move || format!("ceteris-tab-{key}"))
        .w_full()
        .min_h(px(32.0))
        .px(px(PEBBLE_TAB_PAD))
        .gap(px(PEBBLE_DOT_GAP))
        .items_center()
        .rounded(crate::gpui_shell::ceteris::look::block_radius())
        .border(px(PEBBLE_RING))
        .border_color(gpui::transparent_black())
        .relative()
        .child(ring("pebble-tab-on", tab.active, primary, PEBBLE_RING, look::block_radius()))
        .text_color(if tab.active { fg } else { muted })
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .map(|row| {
            if tab.foreign {
                return row.opacity(0.55).on_click(move |_, _, cx| {
                    crate::gpui_shell::workspace::windowing::focus_notification(Some(key), cx);
                });
            }
            row.on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                if event.click_count() >= 2 {
                    this.ceteris_rename_tab(ix, window, cx);
                } else {
                    this.ceteris_activate_tab(ix, window, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.ceteris_open_tab_menu(ix, event.position, window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.ceteris_close_tab(ix, window, cx);
                }),
            )
        })
        .child(
            div()
                .size(px(PEBBLE_DOT))
                .flex_shrink_0()
                .rounded_full()
                .bg(dot),
        )
        .child(title)
        .children(drift)
        .when(tab.foreign, |row| row.child(look::row_icon(IconName::ExternalLink)))
        .into_any_element()
}
