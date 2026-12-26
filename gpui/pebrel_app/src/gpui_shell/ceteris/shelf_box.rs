//! The shelf's grey box (收纳盒, ADR-036; Electron `ShelfBox.tsx`): a small
//! grey box with the number of shelved tabs, at the left end of the folder
//! sidebar's chip row, and at the left end of the tab strip when tabs are on
//! top. A click opens the shelf panel, where a tab comes back.
//!
//! Key design:
//! - The box is only drawn while the shelf holds something, so a user who
//!   never shelves sees no change. The shelf refreshes every window when it
//!   changes, so reading its length while rendering stays current.
//! - The list, restore and forget live in the shelf panel
//!   (`workspace/ceteris_shelf.rs`); this file only draws the entry point.
//!
//! Do not add a shortcut for the box (red line: mouse first) and do not
//! restore tabs from here.

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, px,
};
use gpui_component::{ActiveTheme as _, IconName, h_flex};

use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::gpui_shell::workspace::ceteris_shelf;
use crate::i18n::Message;

/// Id of the box in the folder sidebar's chip row.
pub(crate) const SIDEBAR_ID: &str = "ceteris-shelf-box-sidebar";
/// Id of the box at the left end of the top tab strip.
pub(crate) const TABS_ID: &str = "ceteris-shelf-box-tabs";

/// The grey box, or `None` while the shelf is empty.
///
/// `id` must differ for boxes on screen at the same time. GPUI keys the
/// pressed state by id, so with a shared id the box painted first cleared the
/// press of the other one on mouse up and only the first could be clicked.
pub(crate) fn render(
    id: &'static str,
    cx: &mut Context<NebulaWorkspace>,
) -> Option<AnyElement> {
    let count = ceteris_shelf::shelf_len(cx);
    if count == 0 {
        return None;
    }
    let language = crate::gpui_shell::config::ui_language(cx);
    let tip: SharedString =
        language.format(Message::CeterisShelfBoxTip, &[("count", &count.to_string())]).into();
    let theme = cx.theme();
    let (muted, hover, fg) = (theme.muted_foreground, theme.list_hover, theme.foreground);
    Some(
        h_flex()
            .id(id)
            .debug_selector(move || id.into())
            .h(px(super::look::CHIP))
            .px_1p5()
            .gap_1()
            .flex_shrink_0()
            .items_center()
            .rounded_full()
            .cursor_pointer()
            .text_color(muted)
            .opacity(0.8)
            .hover(move |s| s.bg(hover).text_color(fg).opacity(1.0))
            .tooltip(move |window, cx| {
                gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_ceteris_panel(ceteris_shelf::PANEL_ID, cx);
            }))
            .child(super::look::row_icon(IconName::Inbox))
            .child(div().text_xs().child(count.to_string()))
            .into_any_element(),
    )
}
