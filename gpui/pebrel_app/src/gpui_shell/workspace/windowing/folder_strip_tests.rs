//! The top tab strip shows one folder's tabs: entering a folder is a new page
//! of tabs, and closing a tab never throws the user into another folder.

use super::transfer_tests::{initialize_test, open_test_window};
use super::*;
use crate::gpui_shell::workspace::{TabDrag, TabDragAxis};
use crate::gpui_shell::ceteris::folder_sidebar::{
    open_new_tab_page, select_folder, strip_folder, strip_tabs,
};
use gpui::TestAppContext;

/// A window with one tab per entry of `folders`, the first one active.
fn window_with(folders: &[&str], cx: &mut App) -> (u64, Entity<NebulaWorkspace>) {
    let (id, workspace) = open_test_window(cx, folders.len());
    workspace.update(cx, |workspace, _| {
        for ((_, key), folder) in workspace.ceteris_terminal_keys().into_iter().zip(folders) {
            crate::ceteris::tab_folders::set_folder(key, (*folder).to_owned());
        }
        workspace.active = 0;
    });
    (id, workspace)
}

fn close(id: u64, ix: usize, workspace: &Entity<NebulaWorkspace>, cx: &mut App) {
    entry_by_id(id, cx)
        .unwrap()
        .handle
        .update(cx, |_, window, cx| {
            workspace.update(cx, |workspace, cx| workspace.finish_close_tab(ix, window, cx));
        })
        .unwrap();
}

#[gpui::test]
fn the_strip_follows_the_folder(cx: &mut TestAppContext) {
    initialize_test(cx);
    cx.update(|cx| {
        let (_, workspace) = window_with(&["a", "b", "a"], cx);
        workspace.update(cx, |workspace, cx| {
            assert_eq!(strip_tabs(workspace), [0, 2]);
            workspace.active = 1;
            assert_eq!(strip_tabs(workspace), [1]);
            // The new tab page of a folder without tabs starts empty; the tab
            // the user came from is still active below it but not shown.
            open_new_tab_page(workspace, "c".into(), cx);
            assert!(strip_tabs(workspace).is_empty());
        });
    });
}

#[gpui::test]
fn entering_a_folder_shows_its_only_tab_or_the_new_tab_page(cx: &mut TestAppContext) {
    initialize_test(cx);
    cx.update(|cx| {
        let (id, workspace) = window_with(&["a", "b", "a"], cx);
        let handle = entry_by_id(id, cx).unwrap().handle;
        // (folder, active tab after the click, on the new tab page)
        for (folder, active, page) in
            [("a", 0, false), ("b", 1, false), ("a", 1, true), ("c", 1, true), ("b", 1, false)]
        {
            handle
                .update(cx, |_, window, cx| {
                    workspace.update(cx, |workspace, cx| {
                        select_folder(workspace, folder, window, cx);
                        assert_eq!(workspace.active, active, "{folder}");
                        assert_eq!(workspace.ceteris_sidebar().launch_page.is_some(), page);
                        assert_eq!(strip_folder(workspace).as_deref(), Some(folder));
                    });
                })
                .unwrap();
        }
    });
}

#[gpui::test]
fn closing_a_tab_stays_in_its_folder(cx: &mut TestAppContext) {
    initialize_test(cx);
    cx.update(|cx| {
        let (id, workspace) = window_with(&["a", "b", "a"], cx);
        close(id, 0, &workspace, cx);
        workspace.read_with(cx, |workspace, _| {
            assert_eq!(workspace.active, 1, "the other tab of folder a, not b's");
            assert_eq!(strip_tabs(workspace), [1]);
        });
        // The last tab of the folder: its new tab page, not folder b.
        close(id, 1, &workspace, cx);
        workspace.read_with(cx, |workspace, _| {
            assert_eq!(strip_folder(workspace).as_deref(), Some("a"));
            assert!(strip_tabs(workspace).is_empty());
        });
    });
}

#[gpui::test]
fn dragging_counts_only_the_tabs_shown(cx: &mut TestAppContext) {
    initialize_test(cx);
    cx.update(|cx| {
        let (_, workspace) = window_with(&["a", "b", "a"], cx);
        workspace.read_with(cx, |workspace, _| {
            let mut drag = TabDrag {
                source: 0,
                cross_window: None,
                cross_window_target: None,
                press_x: 0.0,
                press_y: 0.0,
                axis: TabDragAxis::Horizontal,
                pitch: 100.0,
                offset: 100.0,
                active: true,
                force_tear_out: false,
                dock: None,
            };
            let order = workspace.drag_order(drag.axis);
            assert_eq!(NebulaWorkspace::drag_slot(&drag, &order), 2, "one place right");
            drag.offset = 900.0;
            assert_eq!(NebulaWorkspace::drag_slot(&drag, &order), 2, "stops at the end");
            drag.offset = 20.0;
            assert_eq!(NebulaWorkspace::drag_slot(&drag, &order), 0);
        });
    });
}
