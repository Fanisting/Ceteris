//! The button row at the bottom of the sidebar (Electron: prompts bubble,
//! skills sparkles, file tree), all 32 px square. In this build the cards
//! open in the right drawer, so each button toggles a drawer panel and only
//! one is open at a time (the drawer shows one panel).
//!
//! Extension point: a feature with a drawer panel (skills, preset prompts)
//! appends a [`BottomButton`] to [`BUTTONS`]; the file tree button is built
//! in because it maps to Pebrel's own Files panel.
//!
//! Do not add shortcuts for these buttons (red line: mouse first).

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, px,
};
use gpui_component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex};

use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::i18n::Message;

pub(crate) const BUTTON_SIZE: f32 = 32.0;

/// A drawer panel button of another feature.
pub(crate) struct BottomButton {
    pub panel: crate::ceteris::PanelId,
    pub icon: IconName,
    pub tooltip: Message,
}

/// Feature buttons, left of the file tree button. Append one per feature.
static BUTTONS: &[BottomButton] = &[];

fn square(
    id: impl Into<gpui::ElementId>,
    selected: bool,
    cx: &Context<NebulaWorkspace>,
) -> gpui::Stateful<gpui::Div> {
    let theme = cx.theme();
    let (muted, hover, fg, selected_bg) =
        (theme.muted_foreground, theme.list_hover, theme.foreground, theme.secondary);
    h_flex()
        .id(id.into())
        .size(px(BUTTON_SIZE))
        .items_center()
        .justify_center()
        .rounded(px(crate::display::UI_CORNER_RADIUS_LOGICAL))
        .cursor_pointer()
        .text_color(muted)
        .hover(move |s| s.bg(hover).text_color(fg))
        .when(selected, move |b| b.bg(selected_bg).text_color(fg))
}

pub(crate) fn render(workspace: &NebulaWorkspace, cx: &mut Context<NebulaWorkspace>) -> AnyElement {
    let language = crate::gpui_shell::config::ui_language(cx);
    let mut row = h_flex().w_full().pt_1().gap_1().justify_end();
    for button in BUTTONS {
        let panel = button.panel;
        let tip = language.text(button.tooltip);
        row = row.child(
            square(panel.0, false, cx)
                .tooltip(move |window, cx| {
                    gpui_component::tooltip::Tooltip::new(tip).build(window, cx)
                })
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_ceteris_panel(panel, cx)))
                .child(Icon::new(button.icon.clone()).small()),
        );
    }
    let files_open = workspace.ceteris_files_panel_open();
    let tip = language.text(Message::CeterisSidebarFiles);
    row.child(
        square("ceteris-bottom-files", files_open, cx)
            .debug_selector(|| "ceteris-bottom-files".into())
            .tooltip(move |window, cx| gpui_component::tooltip::Tooltip::new(tip).build(window, cx))
            .on_click(cx.listener(|this, _, _, cx| this.ceteris_toggle_files_panel(cx)))
            .child(Icon::new(IconName::FolderClosed).small()),
    )
    .into_any_element()
}
