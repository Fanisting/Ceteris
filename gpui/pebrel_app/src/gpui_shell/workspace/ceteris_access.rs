//! Narrow read access to workspace state for Ceteris features in
//! `gpui_shell/ceteris/`, which cannot see `NebulaWorkspace`'s private
//! fields. Add accessors here instead of making fields public.
//!
//! Do not put feature logic here.

use gpui::{
    AnyElement, Context, Entity, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Styled as _, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{Icon, Selectable as _};

use crate::display::side_panel::PanelView;

use super::NebulaWorkspace;
use crate::gpui_shell::terminal::view::TerminalView;

impl NebulaWorkspace {
    /// The focused pane of the active tab, when that tab is a terminal.
    pub(crate) fn active_terminal_view(&self) -> Option<Entity<TerminalView>> {
        self.tabs.get(self.active).and_then(|tab| tab.focused_view()).cloned()
    }
}

impl NebulaWorkspace {
    /// Drawer header buttons of the registered Ceteris panels
    /// (`gpui_shell/ceteris/panels.rs`); a click toggles the panel.
    pub(super) fn ceteris_panel_buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let language = crate::gpui_shell::config::ui_language(cx);
        crate::gpui_shell::ceteris::panels::specs()
            .iter()
            .map(|spec| {
                let id = spec.id;
                let selected =
                    self.side_panel.open && self.side_panel.view == PanelView::Ceteris(id);
                Button::new(gpui::ElementId::Name(format!("ceteris-panel-{}", id.0).into()))
                    .ghost()
                    .h(px(28.0))
                    .w(px(28.0))
                    .tooltip(language.text(spec.title))
                    .selected(selected)
                    .debug_selector(move || format!("ceteris-panel-{}", id.0))
                    .child(Icon::new(spec.icon.clone()).size(px(16.0)))
                    .on_click(cx.listener(move |view, _, _, cx| view.toggle_ceteris_panel(id, cx)))
                    .into_any_element()
            })
            .collect()
    }
}
