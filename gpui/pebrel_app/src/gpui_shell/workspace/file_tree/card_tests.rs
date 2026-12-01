use gpui::{AppContext as _, TestAppContext, VisualTestContext};
use gpui_component::Root;

use super::*;
use crate::gpui_shell::workspace::windowing;

fn open(cx: &mut TestAppContext) -> (Entity<NebulaWorkspace>, VisualTestContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::gpui_shell::math_view::register(cx);
        crate::gpui_shell::file_editor::init(cx);
        crate::gpui_shell::workspace::init(cx);
        cx.set_reduce_motion(true);
        windowing::initialize(cx, crate::runtime_api::RuntimeHub::new());
    });
    let mut workspace = None;
    let (_, window) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| {
            NebulaWorkspace::new(
                window,
                None,
                None,
                1,
                crate::runtime_api::RuntimeHub::new(),
                windowing::WorkspaceStartup::Empty,
                windowing::WindowRole::Regular,
                cx,
            )
        });
        workspace = Some(view.clone());
        Root::new(view, window, cx)
    });
    window.update(|window, _| window.activate_window());
    window.run_until_parked();
    (workspace.unwrap(), window.clone())
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| {
        let _ = window.draw(cx);
    });
}

fn card_open(workspace: &Entity<NebulaWorkspace>, cx: &mut VisualTestContext) -> bool {
    workspace.read_with(cx, |view, _| view.ceteris_files_panel_open())
}

fn model_open(workspace: &Entity<NebulaWorkspace>, cx: &mut VisualTestContext) -> bool {
    workspace.read_with(cx, |view, _| view.side_panel.open)
}

#[gpui::test]
fn files_card_draws_the_tree_in_the_sidebar_not_the_drawer(cx: &mut TestAppContext) {
    let (workspace, mut cx) = open(cx);
    workspace.update(&mut cx, |view, cx| view.ceteris_toggle_files_panel(cx));
    draw(&mut cx);
    assert!(card_open(&workspace, &mut cx));
    assert!(model_open(&workspace, &mut cx), "the card keeps the tree model reading");
    assert!(cx.debug_bounds("ceteris-bottom-card").is_some());
    assert!(cx.debug_bounds("file-tree-content").is_some());
    assert!(cx.debug_bounds("workspace-details-slot").is_none(), "no second tree on the right");

    workspace.update(&mut cx, |view, cx| view.ceteris_toggle_files_panel(cx));
    draw(&mut cx);
    assert!(!card_open(&workspace, &mut cx));
    assert!(!model_open(&workspace, &mut cx), "closing the card stops the model");
    assert!(cx.debug_bounds("ceteris-bottom-card").is_none());
}

#[gpui::test]
fn another_drawer_view_takes_the_model_and_closes_the_card(cx: &mut TestAppContext) {
    let (workspace, mut cx) = open(cx);
    workspace.update(&mut cx, |view, cx| view.ceteris_toggle_files_panel(cx));
    draw(&mut cx);
    workspace.update(&mut cx, |view, cx| view.toggle_git_tree(cx));
    draw(&mut cx);
    assert!(!card_open(&workspace, &mut cx));
    assert!(model_open(&workspace, &mut cx));
    assert!(cx.debug_bounds("workspace-details-slot").is_some(), "Git shows on the right");
}

#[gpui::test]
fn a_panel_card_replaces_the_files_card(cx: &mut TestAppContext) {
    let (workspace, mut cx) = open(cx);
    workspace.update(&mut cx, |view, cx| view.ceteris_toggle_files_panel(cx));
    draw(&mut cx);
    let id = crate::gpui_shell::ceteris::panels::specs()[0].id;
    let selector: &'static str = format!("ceteris-bottom-{}", id.0).leak();
    let button = cx.debug_bounds(selector).unwrap().center();
    cx.simulate_click(button, gpui::Modifiers::default());
    draw(&mut cx);
    assert!(!card_open(&workspace, &mut cx));
    assert!(!model_open(&workspace, &mut cx));
    assert_eq!(workspace.read_with(&cx, |view, _| view.ceteris_sidebar().bottom_panel), Some(id));
}

#[gpui::test]
fn drawer_button_moves_the_tree_to_the_right(cx: &mut TestAppContext) {
    let (workspace, mut cx) = open(cx);
    workspace.update(&mut cx, |view, cx| view.ceteris_toggle_files_panel(cx));
    draw(&mut cx);
    let moved = workspace.update(&mut cx, |view, cx| view.ceteris_files_card_to_drawer(cx));
    draw(&mut cx);
    assert!(moved);
    assert!(!card_open(&workspace, &mut cx));
    assert!(model_open(&workspace, &mut cx));
    assert!(cx.debug_bounds("workspace-details-slot").is_some());
}
