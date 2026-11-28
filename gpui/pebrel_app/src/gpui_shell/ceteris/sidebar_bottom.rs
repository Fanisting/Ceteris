//! The bottom of the sidebar (Electron: prompts bubble, skills sparkles,
//! file tree, all 32 px square): one button per registered Ceteris panel
//! (`panels.rs`, for example preset prompts and skills) and the file tree
//! button. A panel button opens that panel as a card above the buttons; only
//! one card is open at a time, as in Electron. The file tree button opens
//! Pebrel's own Files drawer, which already follows the active tab.
//!
//! Key design:
//! - Panel render functions need `&mut NebulaWorkspace`, while the sidebar
//!   renders from `&self`, so [`prepare`] renders the open card during the
//!   workspace's `&mut` sync step and [`render`] takes it in the same frame.
//!
//! Do not add shortcuts for these buttons (red line: mouse first). Do not
//! build panels here; features register them in `panels.rs`.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use gpui_component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};

use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::i18n::Message;

pub(crate) const BUTTON_SIZE: f32 = 32.0;
/// Height of an open card; the folder list above shrinks to make room.
const CARD_HEIGHT: f32 = 280.0;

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

/// Renders the open card, if any, for [`render`] to place this frame.
pub(crate) fn prepare(
    workspace: &mut NebulaWorkspace,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) {
    let Some(id) = workspace.ceteris_sidebar().bottom_panel else {
        workspace.ceteris_sidebar().bottom_card.replace(None);
        return;
    };
    let card = super::panels::render(id, workspace, window, cx);
    workspace.ceteris_sidebar().bottom_card.replace(Some(card));
}

pub(crate) fn render(workspace: &NebulaWorkspace, cx: &mut Context<NebulaWorkspace>) -> AnyElement {
    let language = crate::gpui_shell::config::ui_language(cx);
    let open = workspace.ceteris_sidebar().bottom_panel;
    let card = workspace.ceteris_sidebar().bottom_card.borrow_mut().take();
    let mut row = h_flex().w_full().pt_1().gap_1().justify_end();
    for spec in super::panels::specs() {
        let id = spec.id;
        let tip = language.text(spec.title);
        row = row.child(
            square(
                gpui::SharedString::from(format!("ceteris-bottom-{}", id.0)),
                open == Some(id),
                cx,
            )
            .debug_selector(move || format!("ceteris-bottom-{}", id.0))
            .tooltip(move |window, cx| gpui_component::tooltip::Tooltip::new(tip).build(window, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                let state = this.ceteris_sidebar_mut();
                state.bottom_panel = (state.bottom_panel != Some(id)).then_some(id);
                cx.notify();
            }))
            .child(Icon::new(spec.icon.clone()).small()),
        );
    }
    let files_open = workspace.ceteris_files_panel_open();
    let tip = language.text(Message::CeterisSidebarFiles);
    row = row.child(
        square("ceteris-bottom-files", files_open, cx)
            .debug_selector(|| "ceteris-bottom-files".into())
            .tooltip(move |window, cx| gpui_component::tooltip::Tooltip::new(tip).build(window, cx))
            .on_click(cx.listener(|this, _, _, cx| this.ceteris_toggle_files_panel(cx)))
            .child(Icon::new(IconName::FolderClosed).small()),
    );
    let border = cx.theme().border;
    v_flex()
        .w_full()
        .flex_shrink_0()
        .when_some(card, |column, card| {
            column.child(
                div()
                    .id("ceteris-bottom-card")
                    .debug_selector(|| "ceteris-bottom-card".into())
                    .w_full()
                    .h(px(CARD_HEIGHT))
                    .overflow_hidden()
                    .border_t_1()
                    .border_color(border)
                    .child(card),
            )
        })
        .child(row)
        .into_any_element()
}
