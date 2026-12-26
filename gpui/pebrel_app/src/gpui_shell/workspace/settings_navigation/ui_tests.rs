use super::super::*;
use gpui::{Modifiers, TestAppContext, VisualTestContext};

fn open_workspace(
    count: usize,
    cx: &mut TestAppContext,
) -> (tempfile::TempDir, Entity<NebulaWorkspace>, VisualTestContext) {
    let directory = tempfile::tempdir().unwrap();
    let hub = crate::runtime_api::RuntimeHub::new();
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_global(crate::gpui_shell::config::Settings::load(pebrel_settings::ThemeName::Nord));
        crate::gpui_shell::math_view::register(cx);
        crate::gpui_shell::file_editor::init(cx);
        init(cx);
        windowing::initialize(cx, hub.clone());
    });
    let mut workspace_out = None;
    let (_, window) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| {
            NebulaWorkspace::new(
                window,
                None,
                None,
                1,
                hub,
                windowing::WorkspaceStartup::Empty,
                windowing::WindowRole::Regular,
                cx,
            )
        });
        workspace.update(cx, |workspace, cx| {
            workspace.tabs_position = pebrel_settings::TabsPositionName::Top;
            for index in 0..count {
                let path = directory.path().join(format!("tab-{index}.txt"));
                std::fs::write(&path, "fixture\n").unwrap();
                let view =
                    cx.new(|cx| crate::gpui_shell::code_tab::CodeTabView::new(path, window, cx));
                let subscription = cx.subscribe(&view, |_, _, _, _| {});
                workspace.insert_tab_at(
                    workspace.tabs.len(),
                    WorkspaceTab::Code { view, _subscription: subscription },
                    TabMeta::default(),
                );
            }
            workspace.open_settings(window, cx);
        });
        workspace_out = Some(workspace.clone());
        Root::new(workspace, window, cx)
    });
    window.run_until_parked();
    window.simulate_resize(gpui::size(px(1280.0), px(900.0)));
    workspace_out.as_ref().unwrap().update(window, |workspace, cx| {
        workspace.tabs_position = pebrel_settings::TabsPositionName::Top;
        workspace.sync_settings_layout(false);
        cx.notify();
    });
    window.run_until_parked();
    (directory, workspace_out.unwrap(), window.clone())
}

fn click_tab(selector: &'static str, cx: &mut VisualTestContext) {
    let bounds = tab_bounds(selector, cx);
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.run_until_parked();
}

fn tab_bounds(selector: &'static str, cx: &mut VisualTestContext) -> gpui::Bounds<gpui::Pixels> {
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    cx.debug_bounds(selector).expect("visible tab bounds")
}

fn numbered_tab_shortcuts() -> [&'static str; 2] {
    if crate::platform::Platform::current() == crate::platform::Platform::MacOS {
        ["cmd-1", "cmd-3"]
    } else {
        ["ctrl-1", "ctrl-3"]
    }
}

fn tab_row_shown(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    cx.debug_bounds("top-tab-0").is_some()
}

/// Settings is a page of its own (Electron): no tab row over it. Leaving it
/// keeps its tab, which opens it again; a middle click closes it.
#[gpui::test]
fn settings_hides_the_tab_row_and_its_tab_reopens_it(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx) = open_workspace(2, cx);
    let settings_id = workspace.read_with(&cx, |workspace, _| {
        assert_eq!(workspace.tabs_position, pebrel_settings::TabsPositionName::Top);
        assert_eq!(workspace.top_tab_count(), 3);
        workspace.settings_surface.as_ref().unwrap().0.entity_id()
    });
    assert!(!tab_row_shown(&mut cx), "no tab row while Settings is open");
    for index in [0, 1] {
        workspace.update_in(&mut cx, |workspace, window, cx| workspace.leave_settings(window, cx));
        cx.run_until_parked();
        assert!(tab_row_shown(&mut cx));
        click_tab(["top-tab-0", "top-tab-1"][index], &mut cx);
        workspace.read_with(&cx, |workspace, _| {
            assert!(!workspace.settings_open);
            assert_eq!(workspace.active, index);
            assert_eq!(workspace.top_tab_count(), 3, "switching must retain the settings tab");
        });
        click_tab("top-tab-2", &mut cx);
        workspace.read_with(&cx, |workspace, _| {
            assert!(workspace.settings_open);
            assert_eq!(workspace.settings_surface.as_ref().unwrap().0.entity_id(), settings_id);
        });
        assert!(!tab_row_shown(&mut cx));
    }
    workspace.update_in(&mut cx, |workspace, window, cx| workspace.leave_settings(window, cx));
    cx.run_until_parked();
    let bounds = tab_bounds("top-tab-2", &mut cx);
    cx.simulate_mouse_down(bounds.center(), gpui::MouseButton::Middle, Modifiers::default());
    cx.simulate_mouse_up(bounds.center(), gpui::MouseButton::Middle, Modifiers::default());
    cx.run_until_parked();
    workspace.read_with(&cx, |workspace, _| {
        assert!(!workspace.settings_open);
        assert_eq!(workspace.top_tab_count(), 2);
    });
}

#[gpui::test]
fn keyboard_navigation_can_return_to_background_settings(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx) = open_workspace(2, cx);
    // Pebrel's shortcuts; Ceteris turns them off by default (shortcut_policy).
    workspace.update(&mut cx, |workspace, cx| {
        crate::gpui_shell::ceteris::shortcut_policy::set_for_test(true, cx);
        workspace.apply_custom_keybinds(cx);
    });
    let [first_tab, third_tab] = numbered_tab_shortcuts();
    for shortcut in [first_tab, "alt-1"] {
        cx.simulate_keystrokes(shortcut);
        assert!(!workspace.read_with(&cx, |workspace, _| workspace.settings_open));
        cx.simulate_keystrokes(third_tab);
        assert!(workspace.read_with(&cx, |workspace, _| workspace.settings_open));
        cx.simulate_keystrokes("ctrl-tab");
        assert!(!workspace.read_with(&cx, |workspace, _| workspace.settings_open));
        cx.simulate_keystrokes("ctrl-shift-tab");
        assert!(workspace.read_with(&cx, |workspace, _| workspace.settings_open));
    }
    cx.simulate_keystrokes("ctrl-shift-w");
    assert_eq!(workspace.read_with(&cx, |workspace, _| workspace.top_tab_count()), 2);
    cx.simulate_keystrokes(third_tab);
    assert!(!workspace.read_with(&cx, |workspace, _| workspace.settings_open));
}

#[gpui::test]
fn settings_survives_overflow_and_layout_changes(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx) = open_workspace(12, cx);
    cx.simulate_resize(gpui::size(px(760.0), px(900.0)));
    cx.simulate_keystrokes(numbered_tab_shortcuts()[0]);
    for position in
        [pebrel_settings::TabsPositionName::Sidebar, pebrel_settings::TabsPositionName::Top]
    {
        workspace.update(&mut cx, |workspace, cx| {
            workspace.tabs_position = position;
            workspace.sync_settings_layout(false);
            cx.notify();
        });
        assert_eq!(workspace.read_with(&cx, |workspace, _| workspace.top_tab_count()), 13);
    }
    cx.simulate_keystrokes("ctrl-shift-tab");
    workspace.read_with(&cx, |workspace, _| assert!(workspace.settings_open));
    assert!(!tab_row_shown(&mut cx), "Settings shows no tab row");
    workspace.update_in(&mut cx, |workspace, window, cx| workspace.leave_settings(window, cx));
    cx.run_until_parked();
    assert!(tab_row_shown(&mut cx));
    assert_eq!(workspace.read_with(&cx, |workspace, _| workspace.top_tab_count()), 13);
}

#[gpui::test]
fn instant_slide_animation_keeps_the_side_panel_static(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx) = open_workspace(1, cx);
    // With the slide animation off, folding the main sidebar for the settings
    // page must not arm the fold animation: the column snaps into place.
    workspace.update(&mut cx, |workspace, cx| {
        workspace.tabs_position = pebrel_settings::TabsPositionName::Sidebar;
        workspace.settings_open = true;
        workspace.sidebar_collapsed = false;
        workspace.sync_settings_layout(true);
    });
    workspace.read_with(&cx, |workspace, _| {
        assert!(workspace.sidebar_collapsed, "sidebar mode folds for settings");
        assert!(!workspace.sidebar_fold_armed, "instant: fold animation not armed");
    });
    // The default slide mode keeps arming the fold as before.
    workspace.update(&mut cx, |workspace, _| {
        workspace.sidebar_collapsed = false;
        workspace.sync_settings_layout(false);
    });
    workspace.read_with(&cx, |workspace, _| {
        assert!(workspace.sidebar_fold_armed, "slide: fold animation armed");
    });
    workspace.update(&mut cx, |workspace, _| workspace.sync_settings_layout(true));
    workspace.read_with(&cx, |workspace, _| {
        assert!(workspace.sidebar_collapsed);
        assert!(!workspace.sidebar_fold_armed, "mode switch must clear an unchanged fold");
    });
}

#[gpui::test]
fn closing_last_regular_tab_keeps_settings_until_it_is_closed(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx) = open_workspace(1, cx);
    // Pebrel's shortcuts; Ceteris turns them off by default (shortcut_policy).
    workspace.update(&mut cx, |workspace, cx| {
        crate::gpui_shell::ceteris::shortcut_policy::set_for_test(true, cx);
        workspace.apply_custom_keybinds(cx);
    });
    cx.update(|window, cx| {
        workspace.update(cx, |workspace, cx| workspace.activate_top_tab(0, window, cx))
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-shift-w");
    workspace.read_with(&cx, |workspace, _| {
        assert!(workspace.tabs.is_empty());
        assert!(workspace.settings_open);
        assert_eq!(workspace.top_tab_count(), 1);
    });
    cx.simulate_keystrokes("ctrl-shift-w");
    assert!(cx.read(|cx| cx.windows().is_empty()));
}

#[gpui::test]
fn density_changes_real_tab_bounds_and_sidebar_drag_pitch(cx: &mut TestAppContext) {
    use pebrel_settings::{DensityName, TabsPositionName};

    let (_directory, workspace, mut cx) = open_workspace(8, cx);
    // Leave settings for the first tab. Not a click: with the Settings tab
    // revealed at the strip's end, tab 0 can be scrolled out of view.
    cx.update(|window, cx| workspace.update(cx, |workspace, cx| workspace.activate_top_tab(0, window, cx)));
    cx.run_until_parked();
    assert!(!workspace.read_with(&cx, |workspace, _| workspace.settings_open));
    for position in [TabsPositionName::Sidebar, TabsPositionName::Top] {
        for (density, height, gap, title_height) in [
            (DensityName::Standard, 34.0, 8.0, 48.0),
            (DensityName::Compact, 32.0, 4.0, 48.0),
            (DensityName::Standard, 34.0, 8.0, 48.0),
        ] {
            workspace.update(&mut cx, |workspace, cx| {
                workspace.tabs_position = position;
                workspace.density = density;
                workspace.sync_settings_layout(tab_reveal_instant(cx));
                workspace.reveal_active_tab();
                cx.notify();
            });
            cx.run_until_parked();
            let sidebar = position == TabsPositionName::Sidebar;
            let first = tab_bounds(if sidebar { "sidebar-tab-0" } else { "top-tab-0" }, &mut cx);
            let second = tab_bounds(if sidebar { "sidebar-tab-1" } else { "top-tab-1" }, &mut cx);
            let native = cx.update(|window, _| crate::platform::window_chrome::layout(window));
            let title = tab_bounds("workspace-titlebar", &mut cx);
            if !sidebar {
                // Ceteris: top tabs are blocks like the quick launch box beside
                // them, one fixed pill height (option B), in their own row under
                // the title bar (Electron's `.tab-bar` in the main panel).
                let strip = tab_bounds("top-tab-strip", &mut cx);
                assert!(strip.top() >= title.bottom(), "{strip:?} under {title:?}");
                for tab in [first, second] {
                    assert_eq!(
                        f32::from(tab.size.height),
                        crate::gpui_shell::workspace::top_tabs::TOP_PILL_H
                    );
                    assert!(tab.top() >= strip.top() && tab.bottom() <= strip.bottom());
                }
            } else {
                assert_eq!(f32::from(first.size.height), height);
                assert_eq!(f32::from(second.size.height), height);
            }
            if sidebar {
                assert_eq!(f32::from(second.top() - first.top()), height + gap);
            }
            assert_eq!(
                f32::from(title.size.height),
                native.map_or(title_height, |layout| layout.height)
            );

            // Padding belongs to the tab's actual click target in either density.
            let point = gpui::point(second.left() + px(8.0), second.bottom() - px(2.0));
            cx.simulate_click(point, Modifiers::default());
            workspace.read_with(&cx, |workspace, _| assert_eq!(workspace.active, 1));
            if sidebar {
                cx.simulate_mouse_down(point, gpui::MouseButton::Left, Modifiers::default());
                workspace.read_with(&cx, |workspace, _| {
                    assert_eq!(workspace.tab_drag.as_ref().unwrap().pitch, height + gap);
                });
                cx.simulate_mouse_up(point, gpui::MouseButton::Left, Modifiers::default());
            }
        }
    }
}

/// `ceteris-update-check`: a known update puts a dot on the settings
/// button, and the button then opens About, wherever Settings was left.
#[gpui::test]
fn a_known_update_marks_settings_and_opens_about(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx) = open_workspace(1, cx);
    click_tab("settings-nav-1", &mut cx);
    assert!(cx.debug_bounds("about-data-dir").is_none(), "Appearance is shown, not About");
    workspace.update_in(&mut cx, |workspace, window, cx| workspace.close_settings(window, cx));
    cx.run_until_parked();
    let _ = tab_bounds("top-tab-0", &mut cx);
    assert!(cx.debug_bounds("ceteris-update-dot").is_none(), "no update, no dot");

    cx.update(|_, cx| {
        crate::gpui_shell::ceteris::update_notice::set_found_for_test(
            crate::ceteris::update_check::Release {
                version: "9.9.9".to_owned(),
                name: "v9.9.9".to_owned(),
                html_url: "https://github.com/Fanisting/Ceteris/releases/tag/v9.9.9".to_owned(),
                download_url: "https://github.com/Fanisting/Ceteris/releases/download/v9.9.9/Ceteris-v9.9.9-windows-x64-setup.exe".to_owned(),
            },
            cx,
        );
    });
    let _ = tab_bounds("top-tab-0", &mut cx);
    assert!(cx.debug_bounds("ceteris-update-dot").is_some(), "a known update shows the dot");

    workspace.update_in(&mut cx, |workspace, window, cx| {
        workspace.ceteris_toggle_settings(window, cx);
    });
    cx.run_until_parked();
    assert!(!tab_row_shown(&mut cx));
    workspace.read_with(&cx, |workspace, _| assert!(workspace.ceteris_settings_open()));
    assert!(cx.debug_bounds("about-data-dir").is_some(), "the button opens About");
    assert!(cx.debug_bounds("about-update-status").is_some());
    assert!(cx.debug_bounds("about-update-download").is_some(), "About offers the download");
    assert!(cx.debug_bounds("about-update-notes").is_some());
}
