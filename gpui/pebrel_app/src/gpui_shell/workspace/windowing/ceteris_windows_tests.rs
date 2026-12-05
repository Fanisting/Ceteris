//! GPUI tests for the Ceteris window chrome: the app name with tabs on top.

use gpui::{AppContext as _, TestAppContext, px};
use gpui_component::Root;

use super::super::{WindowRole, WorkspaceStartup};
use crate::gpui_shell::workspace::NebulaWorkspace;

#[gpui::test]
fn app_name_leads_the_title_bar_in_both_tab_layouts(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::gpui_shell::scientific_render::init(cx);
        crate::gpui_shell::workspace::init(cx);
        super::super::initialize(cx, crate::runtime_api::RuntimeHub::new());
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
                WorkspaceStartup::Empty,
                WindowRole::Regular,
                cx,
            )
        });
        workspace = Some(view.clone());
        Root::new(view, window, cx)
    });
    let workspace = workspace.unwrap();
    window.simulate_resize(gpui::size(px(1200.0), px(800.0)));
    for position in
        [pebrel_settings::TabsPositionName::Top, pebrel_settings::TabsPositionName::Sidebar]
    {
        window.update(|window, cx| {
            workspace.update(cx, |workspace, cx| {
                workspace.tabs_position = position;
                cx.notify();
            });
            window.draw(cx).clear(cx);
        });
        let title = window.debug_bounds("workspace-titlebar").unwrap();
        let name = window
            .debug_bounds("ceteris-app-name")
            .unwrap_or_else(|| panic!("no app name in the title bar with tabs {position:?}"));
        assert!(name.top() >= title.top() && name.bottom() <= title.bottom(), "{position:?}");
        assert!(name.size.width > px(0.0), "{position:?}");
        if position == pebrel_settings::TabsPositionName::Top {
            // First thing in the strip, inside the width budgeted for it.
            let budget =
                window.update(|_, cx| crate::gpui_shell::ceteris::titlebar::top_tabs_width(cx));
            assert!(name.left() < title.left() + px(40.0), "{name:?} in {title:?}");
            assert!(name.size.width <= px(budget), "{name:?} wider than {budget}");
        }
    }
}
