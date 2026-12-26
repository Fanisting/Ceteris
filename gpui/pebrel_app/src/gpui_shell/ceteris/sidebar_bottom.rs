//! The bottom of the sidebar (Electron: prompts bubble, skills sparkles,
//! file tree, all 32 px square): the settings button at the left, then one
//! button per registered Ceteris panel
//! (`panels.rs`, for example preset prompts and skills) and the file tree
//! button. A panel button opens that panel as a card above the buttons; only
//! one card is open at a time, as in Electron. The file tree button opens
//! the file tree as such a card (`workspace/file_tree/card.rs`).
//!
//! Key design:
//! - The card's top edge drags to resize it, double click goes back to the
//!   default height (Electron `useResizableHeight`). Each window keeps its own
//!   height while open; the last dragged one is saved
//!   (`ceteris_sidebar_card_height`) for new windows and the next start.
//! - Panel render functions need `&mut NebulaWorkspace`, while the sidebar
//!   renders from `&self`, so [`prepare`] renders the open card during the
//!   workspace's `&mut` sync step and [`render`] takes it in the same frame.
//!
//! Do not add shortcuts for these buttons (red line: mouse first). Do not
//! build panels here; features register them in `panels.rs`.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, Context, DragMoveEvent, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use gpui_component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};

use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::i18n::Message;

pub(crate) const BUTTON_SIZE: f32 = 32.0;
/// Space under the button row: puts its centre on the centre of the tab's
/// bottom row (model, effort, bell, split layout), user, 2026-12-25.
pub(crate) const PAD_BOTTOM: f32 =
    super::look::BAR_INSET_BOTTOM + (super::look::BAR_BUTTON - BUTTON_SIZE) / 2.0;
/// Gap above the button row, and between its buttons (option B: buttons side
/// by side 8 apart).
const ROW_GAP: f32 = 8.0;
/// Default height of an open card; the folder list above shrinks to make room.
const CARD_HEIGHT: f32 = 280.0;
/// What must stay visible above the card, so folders can always be reached
/// (Electron `MIN_ABOVE`), plus the title bar and the sidebar header.
const MIN_ABOVE: f32 = 180.0 + 96.0;
const HANDLE_HEIGHT: f32 = 6.0;
/// A drag settles this long before its height is written to settings.
const SAVE_AFTER: std::time::Duration = std::time::Duration::from_millis(400);

/// Drag payload of the card's resize edge.
#[derive(Clone, Copy)]
struct CardResize;

struct NoPreview;
impl gpui::Render for NoPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// The card height for a pointer at `pointer_y` when the bottom area ends at
/// `bottom` in a window `viewport_h` tall: the button row stays below.
fn dragged_height(bottom: f32, pointer_y: f32, viewport_h: f32) -> f32 {
    use pebrel_settings::ceteris::sidebar::CARD_MIN_HEIGHT;
    let max = (viewport_h - MIN_ABOVE).max(CARD_MIN_HEIGHT);
    (bottom - pointer_y - BUTTON_SIZE - ROW_GAP).clamp(CARD_MIN_HEIGHT, max)
}

/// This window's card height: dragged here, else saved, else the default.
fn card_height(workspace: &NebulaWorkspace, cx: &mut Context<NebulaWorkspace>) -> f32 {
    workspace
        .ceteris_sidebar()
        .card_height
        .or_else(|| super::folder_store::get(cx).settings.card_height)
        .unwrap_or(CARD_HEIGHT)
}

/// Saves `height` (`None` for the default) once the drag has settled.
fn save_later(
    workspace: &mut NebulaWorkspace,
    height: Option<f32>,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) {
    use pebrel_settings::ceteris::sidebar::CARD_HEIGHT_KEY;
    let task = cx.spawn_in(window, async move |_, cx| {
        cx.background_executor().timer(SAVE_AFTER).await;
        let value = height.map(|h| (h.round() as i64).to_string()).unwrap_or_default();
        let saved = cx.update(|window, cx| {
            super::folder_store::set_setting(window, cx, CARD_HEIGHT_KEY, value, |settings| {
                settings.card_height = height;
            });
        });
        if let Err(error) = saved {
            log::warn!("ceteris sidebar: card height not saved, the window closed: {error}");
        }
    });
    workspace.ceteris_sidebar_mut().card_save = Some(task);
}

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
        .rounded(super::look::block_radius())
        .cursor_pointer()
        .text_color(muted)
        .hover(move |s| s.bg(hover).text_color(fg))
        .relative()
        .child(super::switch_motion::lit(
            "bottom-on",
            selected,
            selected_bg,
            super::look::block_radius(),
        ))
        .when(selected, move |b| b.text_color(fg))
}

/// Renders the open card, if any, for [`render`] to place this frame.
pub(crate) fn prepare(
    workspace: &mut NebulaWorkspace,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) {
    workspace.ceteris_sync_files_card(cx);
    let files = workspace.ceteris_files_panel_open();
    let panel = workspace.ceteris_sidebar().bottom_panel;
    let target = if files || panel.is_some() { 1.0 } else { 0.0 };
    let shown = crate::gpui_shell::motion::glide(
        window,
        cx,
        "ceteris-bottom-card-fold",
        target,
        target,
        crate::gpui_shell::motion::FOLD,
    );
    let (id, body) = if files {
        ("files", Some(workspace.ceteris_render_files_card(window, cx)))
    } else if let Some(id) = panel {
        (id.0, Some(super::panels::render(id, workspace, window, cx)))
    } else {
        // Closed: its room folds up empty. The panel itself stops drawing at
        // once, since it may already show in the right drawer.
        ("closing", None)
    };
    // Changing from one card to another fades the new one in.
    let card = (shown > 0.0).then(|| {
        super::look::page_enter(
            gpui::SharedString::from(format!("ceteris-bottom-card-{id}")),
            div().size_full().children(body),
            cx,
        )
    });
    workspace.ceteris_sidebar().card_shown.set(shown);
    workspace.ceteris_sidebar().bottom_card.replace(card);
}

pub(crate) fn render(workspace: &NebulaWorkspace, cx: &mut Context<NebulaWorkspace>) -> AnyElement {
    let language = crate::gpui_shell::config::ui_language(cx);
    let open = workspace.ceteris_sidebar().bottom_panel;
    let card = workspace.ceteris_sidebar().bottom_card.borrow_mut().take();
    let mut row = h_flex().w_full().pt(px(ROW_GAP)).gap(px(ROW_GAP));
    // Settings sits alone at the left; the panel buttons stay at the right.
    // The title bar shows its own settings button only while the sidebar is
    // hidden (`render_sidebar_title_bar`).
    let settings_tip = language.text(Message::ChromeSettingsShortcut);
    row = row
        .child(
            div()
                .relative()
                .child(
                    square("ceteris-bottom-settings", workspace.ceteris_settings_open(), cx)
                        .debug_selector(|| "ceteris-bottom-settings".into())
                        .tooltip(move |window, cx| {
                            gpui_component::tooltip::Tooltip::new(settings_tip).build(window, cx)
                        })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.ceteris_toggle_settings(window, cx);
                        }))
                        .child(Icon::new(IconName::Settings).with_size(px(super::look::BUTTON_ICON))),
                )
                .children(super::update_notice::settings_dot(cx)),
        )
        .child(div().flex_1());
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
                this.ceteris_close_files_card(cx);
                let state = this.ceteris_sidebar_mut();
                state.bottom_panel = (state.bottom_panel != Some(id)).then_some(id);
                cx.notify();
            }))
            .child(Icon::new(spec.icon.clone()).with_size(px(super::look::BUTTON_ICON))),
        );
    }
    let files_open = workspace.ceteris_files_panel_open();
    let tip = language.text(Message::CeterisSidebarFiles);
    row = row.child(
        square("ceteris-bottom-files", files_open, cx)
            .debug_selector(|| "ceteris-bottom-files".into())
            .tooltip(move |window, cx| gpui_component::tooltip::Tooltip::new(tip).build(window, cx))
            .on_click(cx.listener(|this, _, _, cx| this.ceteris_toggle_files_panel(cx)))
            .child(Icon::new(IconName::FolderClosed).with_size(px(super::look::BUTTON_ICON))),
    );
    let height = card_height(workspace, cx);
    let shown = workspace.ceteris_sidebar().card_shown.get();
    let (border, ring) = (cx.theme().border, cx.theme().ring);
    let handle = div()
        .id("ceteris-bottom-card-handle")
        .debug_selector(|| "ceteris-bottom-card-handle".into())
        .w_full()
        .h(px(HANDLE_HEIGHT))
        .flex()
        .items_center()
        .cursor_row_resize()
        .group("ceteris-bottom-card-handle")
        .child(
            div()
                .w_full()
                .h(px(1.0))
                .bg(border)
                .group_hover("ceteris-bottom-card-handle", move |line| line.bg(ring)),
        )
        .on_drag(CardResize, |_, _, _, cx| cx.new(|_| NoPreview))
        .on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| {
            if event.click_count() == 2 {
                this.ceteris_sidebar_mut().card_height = None;
                save_later(this, None, window, cx);
                cx.notify();
            }
        }));
    v_flex()
        .id("ceteris-bottom-area")
        .w_full()
        .flex_shrink_0()
        .on_drag_move::<CardResize>(cx.listener(
            |this, event: &DragMoveEvent<CardResize>, window, cx| {
                let next = dragged_height(
                    f32::from(event.bounds.bottom()),
                    f32::from(event.event.position.y),
                    f32::from(window.viewport_size().height),
                );
                if this.ceteris_sidebar().card_height != Some(next) {
                    this.ceteris_sidebar_mut().card_height = Some(next);
                    save_later(this, Some(next), window, cx);
                    cx.notify();
                }
            },
        ))
        .when_some(card, |column, card| {
            column.child(handle).child(
                div()
                    .id("ceteris-bottom-card")
                    .debug_selector(|| "ceteris-bottom-card".into())
                    .w_full()
                    .h(px(height * shown))
                    .overflow_hidden()
                    .child(div().w_full().h(px(height)).child(card)),
            )
        })
        .child(row)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragged_height_keeps_the_minimum_and_room_above() {
        // Pointer 300 px above the bottom: the button row takes 40 of them.
        assert_eq!(dragged_height(900.0, 600.0, 900.0), 260.0);
        assert_eq!(dragged_height(900.0, 880.0, 900.0), 120.0, "never below the minimum");
        assert_eq!(dragged_height(900.0, 0.0, 900.0), 900.0 - MIN_ABOVE, "folders stay visible");
        assert_eq!(dragged_height(300.0, 0.0, 300.0), 120.0, "tiny windows keep the minimum");
    }
}
