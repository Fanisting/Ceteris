//! Header of the Ceteris file viewer: the file name (or one pill per listed
//! file), copy buttons, download for server files, zoom buttons for pictures and the close button
//! (Electron `PdfOverlay` header and `FilePills`, ADR-059).
//!
//! Key design:
//! - One file: the name is a button that copies the name. Two or more: pills,
//!   the shown one filled. A click on another pill shows it; a click on the
//!   shown pill copies its name; the small x or a middle click takes a pill
//!   off the list.
//! - Pills that do not fit fold into a "+N" pill with a menu. The width left
//!   for pills is the header width of the last frame minus the fixed
//!   buttons; pill widths are estimated from the name length, capped like the
//!   Electron CSS, so nothing is laid out twice.
//!
//! Do not read files here and do not add keyboard shortcuts.

use std::path::PathBuf;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use gpui_component::menu::PopupMenuItem;

use super::{CopyContents, FileViewer, file_name, message};
use crate::gpui_shell::motion;
use crate::gpui_shell::prelude::*;
use crate::i18n::Message;

/// Header height: a 32 px row on the option B grid (Electron
/// `.pdf-overlay-header` was 30), with 24 px buttons and pills 4 from its
/// top and bottom.
const HEADER_H: f32 = 32.0;
/// Padding at the header's ends: 12 before the name, 8 after the close
/// button, so the close icon sits about as far in as the name.
const HEADER_PAD_L: f32 = 12.0;
const HEADER_PAD_R: f32 = 8.0;
/// Longest drawn name in a pill before it is cut.
const NAME_MAX_PX: f32 = 160.0;
/// Pill height, and the x inside it, 4 from the pill's end so it sits
/// concentric in the round end.
const PILL_H: f32 = 24.0;
const PILL_X: f32 = 16.0;
const PILL_INNER: f32 = 4.0;
/// Pill padding (8 before the name, 4 after the x), the gap before the x,
/// the x and the 1 px border on both sides.
const PILL_EXTRA_PX: f32 = 8.0 + PILL_INNER + PILL_X + PILL_INNER + 2.0;
const PILL_GAP_PX: f32 = 4.0;
/// "+N" pill and its chevron.
const MORE_PX: f32 = 46.0;
/// Width of one header button.
const BUTTON_PX: f32 = 24.0;
/// Rough advance of one UI character at the header size.
const CHAR_PX: f32 = 7.0;

fn pill_width(name: &str) -> f32 {
    (name.chars().count() as f32 * CHAR_PX).min(NAME_MAX_PX) + PILL_EXTRA_PX
}

pub(super) fn icon_button(id: impl Into<SharedString>, icon: IconName) -> Button {
    Button::new(id.into())
        .icon(Icon::new(icon).size(px(14.0)))
        .ghost()
        .size(px(BUTTON_PX))
        .cursor_pointer()
}

impl FileViewer {
    pub(super) fn render_header(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let border = theme.border;
        let muted = theme.muted_foreground;
        let copy_contents = self.copy_contents_state(cx);
        let is_image = self.image().is_some();
        let fixed_buttons = 1
            + usize::from(!matches!(copy_contents, CopyContents::None))
            + usize::from(self.shown_remote().is_some())
            + if is_image { 3 } else { 0 };
        let budget = self.header_width.get()
            - HEADER_PAD_L
            - HEADER_PAD_R
            - fixed_buttons as f32 * (BUTTON_PX + 8.0);
        // Pills slide over when one closes and fade in and out, and the copy
        // button after them goes along; a header resize snaps them.
        let flow = motion::flow(window, cx, "viewer-pill-flow");
        let pills = self.files().len() > 1;
        let names = if pills { self.render_pills(budget, &flow, cx) } else { self.render_name(cx) };
        let store = self.header_width.clone();
        let probe = gpui::canvas(
            move |bounds, _, _| store.set(f32::from(bounds.size.width)),
            |_, _, _, _| (),
        )
        .absolute()
        .inset_0();
        h_flex()
            .id("ceteris-viewer-header")
            .relative()
            .flex_shrink_0()
            .h(px(HEADER_H))
            .w_full()
            .pl(px(HEADER_PAD_L))
            .pr(px(HEADER_PAD_R))
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(border)
            .text_size(px(12.0))
            .text_color(muted)
            .child(probe)
            .child(names)
            .when_some(self.render_copy_contents(copy_contents, cx), |header, button| {
                // Placed from the pills' own box, so only with pills.
                if pills {
                    header.child(flow.slot(motion::key("copy-contents"), button))
                } else {
                    header.child(button)
                }
            })
            .when_some(self.render_download(cx), |header, button| {
                if pills {
                    header.child(flow.slot(motion::key("download"), button))
                } else {
                    header.child(button)
                }
            })
            .children(self.render_remote_chip(cx))
            .child(div().flex_1())
            .when(is_image, |header| header.children(self.render_zoom(cx)))
            .child(
                icon_button("ceteris-viewer-close", IconName::Close)
                    .tooltip(message(Message::CeterisFilesClose, cx))
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
            .into_any_element()
    }

    fn render_name(&self, cx: &mut Context<Self>) -> AnyElement {
        let copied = self.name_copied.read(cx).is_copied();
        let name = file_name(self.shown());
        h_flex()
            .id("ceteris-viewer-name")
            .debug_selector(|| "ceteris-viewer-name".to_owned())
            .min_w_0()
            .gap_1()
            .cursor_pointer()
            .text_color(cx.theme().foreground)
            .child(
                div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(name),
            )
            .when(copied, |row| {
                row.child(Icon::new(IconName::Check).size(px(12.0)).text_color(cx.theme().primary))
            })
            .tooltip(|window, cx| {
                gpui_component::tooltip::Tooltip::new(message(Message::CeterisFilesCopyName, cx))
                    .build(window, cx)
            })
            .on_click(cx.listener(|this, _, _, cx| this.copy_name(cx)))
            .into_any_element()
    }

    fn render_pills(&self, budget: f32, flow: &motion::Flow, cx: &mut Context<Self>) -> AnyElement {
        let files: Vec<PathBuf> = self.files().to_vec();
        let shown = self.list.shown_index();
        let widths: Vec<f32> = files.iter().map(|path| pill_width(&file_name(path))).collect();
        let (visible, hidden) = crate::ceteris::file_viewer::split_pills(
            &widths,
            shown,
            PILL_GAP_PX,
            MORE_PX,
            budget.max(0.0),
        );
        let pills: Vec<(u64, SharedString)> = visible
            .iter()
            .map(|&index| (motion::key(&files[index]), file_name(&files[index]).into()))
            .collect();
        let revision = motion::key(pills.iter().map(|(key, _)| *key).collect::<Vec<_>>());
        flow.sync(revision, true, || pills);
        let theme = cx.theme();
        let filled = theme.tab_active;
        let filled_text = theme.foreground;
        let outline = theme.border;
        let copied = self.name_copied.read(cx).is_copied();
        let muted = theme.muted_foreground;
        let ghosts: Vec<AnyElement> = flow
            .leaving::<SharedString>()
            .into_iter()
            .filter_map(|(key, name, opacity)| {
                let copy = h_flex()
                    .size_full()
                    .pl_2()
                    .items_center()
                    .rounded_full()
                    .border_1()
                    .border_color(outline)
                    .text_color(muted)
                    .child(div().overflow_hidden().whitespace_nowrap().child(name));
                flow.ghost(key, opacity, copy)
            })
            .collect();
        let mut row = h_flex().min_w_0().gap(px(PILL_GAP_PX)).items_center().relative();
        for index in visible {
            let path = files[index].clone();
            let current = index == shown;
            let remove_path = path.clone();
            let middle_path = path.clone();
            let group = SharedString::from(format!("ceteris-pill-{index}"));
            let pill_key = motion::key(&path);
            let arrival = flow.arrival(pill_key);
            let pill = h_flex()
                .id(group.clone())
                .group(group.clone())
                .debug_selector(move || format!("ceteris-viewer-pill-{index}"))
                .h(px(PILL_H))
                .pl_2()
                .pr(px(PILL_INNER))
                .gap(px(PILL_INNER))
                .items_center()
                .rounded_full()
                .border_1()
                .border_color(outline)
                .cursor_pointer()
                .relative()
                .child(super::super::switch_motion::lit(
                    "pill-on",
                    current,
                    filled,
                    px(PILL_H / 2.0),
                ))
                .when(current, |pill| pill.text_color(filled_text))
                .child(
                    div()
                        .max_w(px(NAME_MAX_PX))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(file_name(&path)),
                )
                .when(current && copied, |pill| {
                    pill.child(Icon::new(IconName::Check).size(px(11.0)))
                })
                .child(
                    div()
                        .id(SharedString::from(format!("ceteris-pill-remove-{index}")))
                        .debug_selector(move || format!("ceteris-viewer-pill-remove-{index}"))
                        .size(px(PILL_X))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .when(!current, |x| {
                            x.invisible().group_hover(group.clone(), |x| x.visible())
                        })
                        .hover(|x| x.bg(cx.theme().list_hover))
                        .child(Icon::new(IconName::Close).size(px(10.0)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.remove(&remove_path, window, cx);
                        })),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.remove(&middle_path, window, cx);
                    }),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    if current {
                        this.copy_name(cx);
                    } else {
                        this.select(index, window, cx);
                    }
                }))
                .opacity(arrival);
            row = row.child(flow.slot(pill_key, pill).lift(motion::DRIFT * (1.0 - arrival)));
        }
        if !hidden.is_empty() {
            let count = hidden.len().to_string();
            let entity = cx.entity().downgrade();
            let hidden_files: Vec<(usize, String)> =
                hidden.iter().map(|index| (*index, file_name(&files[*index]))).collect();
            let label = crate::gpui_shell::config::ui_language(cx)
                .format(Message::CeterisFilesMore, &[("count", &count)]);
            row = row.child(
                flow.slot(
                    motion::key("more"),
                    Button::new("ceteris-viewer-more")
                        .ghost()
                        .xsmall()
                        .label(label)
                        .icon(Icon::new(IconName::ChevronDown).size(px(10.0)))
                        .dropdown_menu(move |mut menu, _, _| {
                            for (index, name) in hidden_files.clone() {
                                let entity = entity.clone();
                                menu = menu.item(PopupMenuItem::new(name).on_click(
                                    move |_, window, cx| {
                                        let _ = entity.update(cx, |viewer, cx| {
                                            viewer.select(index, window, cx);
                                        });
                                    },
                                ));
                            }
                            menu
                        }),
                ),
            );
        }
        flow.anchor(row.children(ghosts), None).resize_with(budget).into_any_element()
    }

    fn render_copy_contents(
        &self,
        state: CopyContents,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let copied = self.contents_copied.read(cx).is_copied();
        let (enabled, tip) = match state {
            CopyContents::None => return None,
            CopyContents::TooLarge => (false, Message::CeterisFilesTooLargeToCopy),
            CopyContents::Text(_) => (true, Message::CeterisFilesCopyContents),
        };
        Some(
            icon_button(
                "ceteris-viewer-copy-contents",
                if copied { IconName::Check } else { IconName::Copy },
            )
            .disabled(!enabled)
            .tooltip(message(tip, cx))
            .on_click(cx.listener(|this, _, _, cx| this.copy_contents(cx)))
            .into_any_element(),
        )
    }

    fn render_zoom(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(image) = self.image().cloned() else { return Vec::new() };
        let zoom_out = image.clone();
        let zoom_in = image.clone();
        vec![
            icon_button("ceteris-viewer-zoom-out", IconName::Minus)
                .tooltip(message(Message::CeterisFilesZoomOut, cx))
                .on_click(move |_, _, cx| zoom_out.update(cx, |view, cx| view.zoom_step(-1.0, cx)))
                .into_any_element(),
            icon_button("ceteris-viewer-zoom-in", IconName::Plus)
                .tooltip(message(Message::CeterisFilesZoomIn, cx))
                .on_click(move |_, _, cx| zoom_in.update(cx, |view, cx| view.zoom_step(1.0, cx)))
                .into_any_element(),
            icon_button("ceteris-viewer-zoom-fit", IconName::Maximize)
                .tooltip(message(Message::CeterisFilesZoomFit, cx))
                .on_click(move |_, _, cx| image.update(cx, |view, cx| view.fit(cx)))
                .into_any_element(),
        ]
    }
}
