//! Layout of the FOLDERS section: quick back rows, filter bar (back chip,
//! Running, Needs you, tag chips), the header (title, count, layout switch, add), and the list.
//! Rows are drawn in `rows.rs`; menus and inline fields in `menus.rs`.
//!
//! Do not change folder data here; every action calls `folder_store` or the
//! workspace bridge.

use crate::gpui_shell::ceteris::switch_motion::{Fold, fold_arrow, lit, ring};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, ExternalPaths, FontWeight, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, px, relative,
};
use gpui_component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use pebrel_settings::ceteris::sidebar::FolderLayout;

use super::super::folder_store;
use super::super::status_filter::StatusFilter;
use super::{folder_names, menus, rows, selected_folder, tab_facts, visible_folders};
use crate::ceteris::folder_tags;
use crate::gpui_shell::ceteris::look;
use crate::gpui_shell::workspace::{CeterisTab, NebulaWorkspace};
use crate::i18n::Message;

/// Everything a row needs, computed once per render.
pub(super) struct Frame {
    pub tabs: Vec<CeterisTab>,
    pub names: std::collections::HashMap<String, String>,
    pub selected: Option<String>,
    pub metrics: crate::gpui_shell::workspace::SidebarMetrics,
    pub language: crate::display::UiLanguage,
}

/// The section, placed by `workspace/sidebar.rs` above Pebrel's TABS header.
/// With `filters_below` (the Ceteris layout, tabs on top) the section fills
/// the sidebar and the status filters and back chip come back separately, for
/// the sidebar to place just above its bottom cards, as in Electron.
pub(crate) fn render_section(
    workspace: &NebulaWorkspace,
    filters_below: bool,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) -> (AnyElement, Option<AnyElement>) {
    folder_store::ensure(cx);
    let mut tabs = workspace.ceteris_tabs(cx);
    // Tabs of the other windows, so a folder lists all its tabs (ADR-005).
    let me = cx.entity().entity_id();
    for other in crate::gpui_shell::workspace::windowing::ceteris_windows::other_workspaces(cx, me)
    {
        tabs.extend(other.read(cx).ceteris_tabs(cx).into_iter().map(|mut tab| {
            tab.foreign = true;
            tab.active = false;
            tab.renaming = None;
            tab
        }));
    }
    let extra: Vec<String> = tabs.iter().filter_map(|t| t.folder.clone()).collect();
    let names = folder_names(cx, &extra);
    let frame = Frame {
        selected: selected_folder(workspace),
        metrics: workspace.ceteris_metrics(cx),
        language: crate::gpui_shell::config::ui_language(cx),
        tabs,
        names,
    };
    let state = workspace.ceteris_sidebar();
    let store = folder_store::get(cx);
    let listed: Vec<(String, Vec<String>)> =
        store.folders.bookmarks().iter().map(|b| (b.folder_id(), b.tags.clone())).collect();
    let tag_counts =
        folder_tags::count_tags(store.folders.bookmarks().iter().map(|b| b.tags.as_slice()));
    let tag_colors = store.folders.tag_colors().clone();
    let layout = store.settings.folder_layout;
    let facts = tab_facts(&frame.tabs);
    let shown = super::super::remote_folders::by_segment(
        visible_folders(&listed, &facts, &state.tag_filter, state.status_filter),
        state.segment,
    );
    let running = facts.iter().filter(|f| f.status == Some(StatusFilter::Running)).count();
    let needs_you = facts.iter().filter(|f| f.status == Some(StatusFilter::NeedsYou)).count();

    let filter_bar =
        filter_bar(workspace, &frame, running, needs_you, &tag_counts, &tag_colors, cx);
    let header = header(workspace, &frame, listed.len(), layout, cx);
    let fold =
        Fold::new("ceteris-folders", !workspace.ceteris_sidebar().section_collapsed, window, cx)
            .scrolls();
    let body: AnyElement = if fold.visible() {
        let body = match layout {
            FolderLayout::List => rows::list(workspace, &frame, &shown, window, cx),
            FolderLayout::Blocks => rows::blocks(workspace, &frame, &shown, window, cx),
        };
        fold.wrap(body).into_any_element()
    } else {
        div().into_any_element()
    };
    let state = workspace.ceteris_sidebar();
    let drop_bg = cx.theme().drop_target;

    let (filter_bar, filters) =
        if filters_below { (None, Some(filter_bar)) } else { (Some(filter_bar), None) };
    let section = v_flex()
        .id("ceteris-folders")
        .debug_selector(|| "ceteris-folders".into())
        .w_full()
        .min_h_0()
        .map(|section| if filters_below { section.flex_1() } else { section.max_h(relative(0.62)) })
        .gap(px(frame.metrics.row_gap))
        .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(drop_bg))
        .on_drop(cx.listener(|_, paths: &ExternalPaths, window, cx| {
            cx.stop_propagation();
            add_folders(paths.paths().to_vec(), window, cx);
        }))
        .children(filter_bar)
        .child(header)
        .child(body)
        .children(menus::render_menu(state))
        .into_any_element();
    (section, filters)
}

/// Adds dropped or picked folders to the list; files are skipped.
pub(super) fn add_folders(paths: Vec<std::path::PathBuf>, window: &mut Window, cx: &mut gpui::App) {
    let dirs: Vec<_> = paths.into_iter().filter(|p| p.is_dir()).collect();
    if dirs.is_empty() {
        return;
    }
    let now = crate::ceteris::folders::now_ms();
    folder_store::mutate(window, cx, |folders| {
        for dir in &dirs {
            folders.ensure_local(dir, now)?;
        }
        Ok(())
    });
}

/// Height of a filter chip and of the back button.
const CHIP_H: f32 = look::CHIP;

fn chip(
    id: impl Into<gpui::ElementId>,
    selected: bool,
    cx: &mut Context<NebulaWorkspace>,
) -> gpui::Stateful<gpui::Div> {
    let theme = cx.theme();
    let (fg, muted, bg, hover) =
        (theme.foreground, theme.muted_foreground, theme.muted, theme.list_hover);
    // A chip is a control (option B): 28 high on the 4 px grid, the block
    // radius like the pebbles and buttons beside it. The 4 px gap is between
    // a 6 px dot and its label, a mark rather than an icon.
    h_flex()
        .id(id.into())
        .relative()
        .child(lit("chip-on", selected, bg, look::block_radius()))
        .h(px(CHIP_H))
        .px_2()
        .gap_1()
        .items_center()
        .flex_shrink_0()
        .rounded(crate::gpui_shell::ceteris::look::block_radius())
        .cursor_pointer()
        .text_size(px(look::BLOCK_TEXT))
        .when(selected, |chip| chip.text_color(fg))
        .when(!selected, |chip| chip.text_color(muted).hover(move |s| s.bg(hover)))
}

fn tooltip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView {
    let text = text.into();
    move |window, cx| gpui_component::tooltip::Tooltip::new(text.clone()).build(window, cx)
}

/// The tabs the user goes back and forth between (`RecentTabs::quick_tabs`),
/// one row each, above the filters: icon, name and folder. A click goes there.
fn quick_tabs(
    workspace: &NebulaWorkspace,
    frame: &Frame,
    cx: &mut Context<NebulaWorkspace>,
) -> Option<AnyElement> {
    let own = |key: u64| frame.tabs.iter().find(|tab| tab.key == key && !tab.foreign);
    let keys = workspace.ceteris_sidebar().recent.quick_tabs(|key| own(key).is_some());
    if keys.is_empty() {
        return None;
    }
    let theme = cx.theme();
    let (fg, bg, border, faint) =
        (theme.foreground, theme.muted, theme.primary, theme.muted_foreground);
    let rows = keys.into_iter().filter_map(own).map(|tab| {
        let folder: SharedString = tab
            .folder
            .as_ref()
            .and_then(|folder| frame.names.get(folder))
            // A plain shell is named after its folder; once is enough.
            .filter(|folder| tab.title.as_ref() != folder.as_str())
            .cloned()
            .unwrap_or_default()
            .into();
        let hint: SharedString = if folder.is_empty() {
            tab.title.clone()
        } else {
            format!("{} · {folder}", tab.title).into()
        };
        let (key, ix) = (tab.key, tab.ix);
        chip(("ceteris-quick-tab", key as usize), false, cx)
            .debug_selector(move || format!("ceteris-quick-tab-{key}"))
            .w_full()
            .gap_2()
            // Every row has the border, so the outline moves no text.
            .border_1()
            .border_color(gpui::transparent_black())
            .child(lit("quick-tab-on", tab.active, bg, look::block_radius()))
            .child(ring("quick-tab-ring", tab.active, border, 1.0, look::block_radius()))
            .when(tab.active, |row| row.text_color(fg))
            .tooltip(tooltip(hint))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.ceteris_activate_tab(ix, window, cx);
            }))
            .child(rows::tab_icon(tab, cx))
            .child(div().flex_1().min_w_0().truncate().child(tab.title.clone()))
            .child(div().max_w(relative(0.4)).flex_shrink_0().truncate().text_color(faint).child(folder))
            .into_any_element()
    });
    let rows: Vec<AnyElement> = rows.collect();
    Some(
        v_flex()
            .debug_selector(|| "ceteris-quick-tabs".into())
            .w_full()
            .gap(px(2.0))
            .children(rows)
            .into_any_element(),
    )
}

fn filter_bar(
    workspace: &NebulaWorkspace,
    frame: &Frame,
    running: usize,
    needs_you: usize,
    tags: &[(String, usize)],
    colors: &folder_tags::TagColors,
    cx: &mut Context<NebulaWorkspace>,
) -> AnyElement {
    let state = workspace.ceteris_sidebar();
    let language = frame.language;
    let current = workspace.ceteris_active_key().filter(|_| state.launch_page.is_none());
    let back = state.recent.back_target(current, |key| frame.tabs.iter().any(|t| t.key == key));
    // The shelf's grey box leads the row, like the left end of Electron's tab row.
    // It, the back button and the status filters form one line that never
    // wraps: the back button is an icon of fixed width (the tab it returns to
    // is in its tooltip), so no tab name can push the filters to a second
    // line. Tags wrap after it.
    let mut lead = h_flex()
        .max_w(relative(1.0))
        .min_w_0()
        .gap_1()
        .children(crate::gpui_shell::ceteris::shelf_box::render(
            crate::gpui_shell::ceteris::shelf_box::SIDEBAR_ID,
            cx,
        ));

    // Always there, dimmed while there is nothing to go back to, so it does
    // not appear and shift the filters when a second tab is opened.
    let target = back.and_then(|key| frame.tabs.iter().find(|t| t.key == key));
    let back_button = chip("ceteris-back-chip", false, cx)
        .debug_selector(|| "ceteris-back-chip".into())
        // Square: an icon alone, so its box is as wide as it is high.
        .w(px(CHIP_H))
        .px_0()
        .justify_center()
        .child(look::row_icon(IconName::Undo2));
    lead = lead.child(match target {
        Some(target) => {
            let folder = target
                .folder
                .as_ref()
                .and_then(|f| frame.names.get(f))
                .cloned()
                .unwrap_or_default();
            let label: SharedString = if folder.is_empty() {
                target.title.clone()
            } else {
                format!("{} · {folder}", target.title).into()
            };
            let ix = target.ix;
            let hint = language.format(Message::CeterisSidebarBack, &[("name", &label)]);
            back_button.tooltip(tooltip(hint)).on_click(cx.listener(move |this, _, window, cx| {
                this.ceteris_activate_tab(ix, window, cx);
            }))
        },
        None => back_button.opacity(0.35).cursor_default(),
    });

    for (filter, count, label, hint, id) in [
        (
            StatusFilter::Running,
            running,
            Message::CeterisSidebarRunning,
            Message::CeterisSidebarRunningHint,
            "ceteris-filter-running",
        ),
        (
            StatusFilter::NeedsYou,
            needs_you,
            Message::CeterisSidebarNeedsYou,
            Message::CeterisSidebarNeedsYouHint,
            "ceteris-filter-needs-you",
        ),
    ] {
        let selected = state.status_filter == Some(filter);
        let dot = match filter {
            StatusFilter::Running => cx.theme().success,
            StatusFilter::NeedsYou => cx.theme().warning,
        };
        lead = lead.child(
            chip(id, selected, cx)
                .debug_selector(move || id.into())
                .tooltip(tooltip(language.text(hint)))
                .child(div().size(px(6.0)).rounded_full().bg(dot))
                .child(language.text(label))
                .when(count > 0, |chip| chip.child(div().opacity(0.7).child(count.to_string())))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.ceteris_sidebar_mut().toggle_status(filter);
                    cx.notify();
                })),
        );
    }

    // No side padding: the first chip starts at the sidebar's inset, in line
    // with the header chevron, the pebbles and the settings button.
    let mut bar = h_flex().w_full().flex_wrap().gap_1().pt_1().child(lead);
    for (ix, (tag, _count)) in tags.iter().enumerate() {
        let selected = state.tag_filter.contains(tag);
        let rgb = folder_tags::tag_color_rgb(tag, colors);
        let toggle = tag.clone();
        let menu_tag = tag.clone();
        bar = bar.child(
            chip(("ceteris-tag", ix), selected, cx)
                .tooltip(tooltip(language.text(Message::CeterisSidebarTagHint)))
                .child(
                    div()
                        .size(px(8.0))
                        .rounded_full()
                        .bg(gpui::rgb(rgb)),
                )
                .child(div().max_w(px(90.0)).truncate().child(tag.clone()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.ceteris_sidebar_mut().toggle_tag(&toggle);
                    cx.notify();
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        menus::open_tag_menu(this, menu_tag.clone(), event.position, window, cx);
                    }),
                ),
        );
    }
    if let Some(edit) =
        state.edit.as_ref().filter(|e| matches!(e.target, super::EditTarget::RenameTag(_)))
    {
        bar =
            bar.child(div().w_full().child(gpui_component::input::Input::new(&edit.input).small()));
    }
    v_flex().w_full().gap_1().children(quick_tabs(workspace, frame, cx)).child(bar).into_any_element()
}

fn header(
    workspace: &NebulaWorkspace,
    frame: &Frame,
    count: usize,
    layout: FolderLayout,
    cx: &mut Context<NebulaWorkspace>,
) -> AnyElement {
    let theme = cx.theme();
    let (muted, faint_bg, hover, fg) =
        (theme.muted_foreground, theme.muted, theme.list_hover, theme.foreground);
    let faint = crate::gpui_shell::theme::faint_ink(cx);
    let m = frame.metrics;
    let language = frame.language;
    let collapsed = workspace.ceteris_sidebar().section_collapsed;
    let group: SharedString = "ceteris-folders-header".into();
    let icon_button = |id: &'static str, icon: Icon| {
        h_flex()
            .id(id)
            .debug_selector(move || id.into())
            .size(px(look::CHIP))
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .rounded(crate::gpui_shell::ceteris::look::block_radius())
            .cursor_pointer()
            .text_color(muted)
            .hover(move |b| b.bg(hover).text_color(fg))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(icon.with_size(px(look::BUTTON_ICON)))
    };
    let next_layout = match layout {
        FolderLayout::List => FolderLayout::Blocks,
        FolderLayout::Blocks => FolderLayout::List,
    };
    let layout_hint = match layout {
        FolderLayout::List => Message::CeterisSidebarShowBlocks,
        FolderLayout::Blocks => Message::CeterisSidebarShowList,
    };
    h_flex()
        .id("ceteris-folders-toggle")
        .group(group)
        .w_full()
        .h(px(m.row_height))
        // No left padding: the chevron starts at the sidebar's inset, in line
        // with the pebbles, the back button and the settings button.
        .items_center()
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| {
            let state = this.ceteris_sidebar_mut();
            state.section_collapsed = !state.section_collapsed;
            cx.notify();
        }))
        .child(
            h_flex().w(px(24.0)).h_full().items_center().child(
                fold_arrow("ceteris-folders-arrow", !collapsed, |icon| {
                    icon.size(px(look::ROW_ICON)).text_color(muted)
                }),
            ),
        )
        .child(
            div()
                .text_size(px(m.label_px * m.title_scale))
                .font_weight(FontWeight::NORMAL)
                .text_color(muted)
                .child(language.text(Message::CeterisSidebarFolders)),
        )
        .child(
            h_flex()
                .ml_2()
                .h(px((m.label_px * 1.22 * m.title_scale * 1.18).max(11.0)))
                .min_w(px(m.label_px * 0.62 + 8.0))
                .px_2()
                .justify_center()
                .items_center()
                .rounded_full()
                .bg(faint_bg)
                .text_size(px(m.label_px * m.title_scale))
                .text_color(faint)
                .child(count.to_string()),
        )
        .child(div().flex_1())
        .child(
            h_flex()
                .gap_1()
                .child(
                    icon_button(
                        "ceteris-folder-layout",
                        Icon::new(match layout {
                            FolderLayout::List => IconName::LayoutDashboard,
                            FolderLayout::Blocks => IconName::Menu,
                        }),
                    )
                    .tooltip(tooltip(language.text(layout_hint)))
                    .on_click(cx.listener(move |_, _, window, cx| {
                        cx.stop_propagation();
                        folder_store::set_setting(
                            window,
                            cx,
                            pebrel_settings::ceteris::sidebar::FOLDER_LAYOUT_KEY,
                            next_layout.as_str().to_owned(),
                            |settings| settings.folder_layout = next_layout,
                        );
                    })),
                )
                .child(
                    icon_button("ceteris-add-folder", Icon::new(IconName::Plus))
                        .tooltip(tooltip(language.text(Message::CeterisSidebarAddFolder)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            if this.ceteris_sidebar().segment
                                == super::super::remote_folders::Segment::Remote
                            {
                                super::super::remote_picker::open(window, cx);
                            } else {
                                pick_folders(language, window, cx);
                            }
                        })),
                ),
        )
        .into_any_element()
}

/// The native folder picker (paths are clicked, never typed).
fn pick_folders(
    language: crate::display::UiLanguage,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) {
    let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
        files: false,
        directories: true,
        multiple: true,
        prompt: Some(language.text(Message::CeterisSidebarAddFolder).into()),
    });
    let window_handle = window.window_handle();
    cx.spawn(async move |_, cx| {
        let result = picked.await;
        let _ = window_handle.update(cx, |_, window, cx| match result {
            Ok(Ok(Some(paths))) => add_folders(paths, window, cx),
            Ok(Ok(None)) => {},
            Ok(Err(error)) => log::error!("ceteris sidebar: folder picker failed: {error}"),
            Err(error) => log::error!("ceteris sidebar: folder picker closed: {error}"),
        });
    })
    .detach();
}
