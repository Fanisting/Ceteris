//! The effort level as a line with stops (user, 2026-12-25): the levels run
//! from low to max, so they sit on one line instead of in a menu. A click or
//! a drag along the line picks a level; the arrow keys and Enter work too.
//! The row below goes back to the agent's own setting.
//!
//! Used by `model_effort::pick_buttons`. Do not relaunch agents or write
//! settings here: the caller's `on_pick` does that.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Context, FocusHandle, InteractiveElement as _, IntoElement as _,
    KeyDownEvent, MouseButton, MouseMoveEvent, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use gpui_component::button::Button;
use gpui_component::popover::{Popover, PopoverState};
use gpui_component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};

use super::look;
use crate::display::ui::tokens::space;

/// Width of one stop with its label.
const STOP: f32 = 60.0;
const TRACK: f32 = 4.0;
const DOT: f32 = 8.0;
const KNOB: f32 = 16.0;

pub(super) type OnLevel = Rc<dyn Fn(String, &mut Window, &mut App)>;

#[derive(Clone)]
pub(super) struct Levels {
    pub all: Vec<String>,
    /// The level Ceteris sets; empty while it follows the agent.
    pub chosen: String,
    /// The level in use, chosen or not.
    pub shown: String,
    /// Label of the row that follows the agent again.
    pub follow: String,
}

/// Lives while the popover is open.
struct Drag {
    focus: FocusHandle,
    /// Stop under a held pointer or the arrow keys, not picked yet.
    at: Option<usize>,
}

fn index(levels: &[String], name: &str) -> Option<usize> {
    levels.iter().position(|level| level.eq_ignore_ascii_case(name))
}

pub(super) fn popover(
    id: SharedString,
    trigger: Button,
    anchor: gpui::Anchor,
    levels: Levels,
    on_level: OnLevel,
) -> AnyElement {
    Popover::new(SharedString::from(format!("{id}-line")))
        .anchor(anchor)
        .p(px(space::XS))
        .rounded(px(look::MENU_RADIUS))
        .trigger(trigger)
        .content(move |_, window, cx| line(&levels, &on_level, window, cx))
        .into_any_element()
}

fn line(
    levels: &Levels,
    on_level: &OnLevel,
    window: &mut Window,
    cx: &mut Context<'_, PopoverState>,
) -> AnyElement {
    let drag = window.use_keyed_state("effort-line-drag", cx, |window, cx| {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Drag { focus, at: None }
    });
    let count = levels.all.len();
    let set = index(&levels.all, &levels.shown);
    let at = drag.read(cx).at.or(set);
    let commit = {
        let (on_level, levels) = (on_level.clone(), levels.clone());
        Rc::new(
            move |level: String,
                  state: &mut PopoverState,
                  window: &mut Window,
                  cx: &mut Context<'_, PopoverState>| {
                // Close first: it gives the focus back to the terminal.
                state.dismiss(window, cx);
                if level != levels.chosen {
                    on_level(level, window, cx);
                }
            },
        )
    };
    let theme = cx.theme();
    let (primary, rest, fg, muted, hover) =
        (theme.primary, theme.border, theme.foreground, theme.muted_foreground, theme.list_hover);
    let popup = theme.popover;
    let stops = levels.all.iter().enumerate().map(|(ix, level)| {
        let here = at == Some(ix);
        let reached = at.is_some_and(|at| ix <= at);
        let half = |left: bool, on: bool| {
            div()
                .absolute()
                .top(px((KNOB - TRACK) / 2.0))
                .h(px(TRACK))
                .w(px(STOP / 2.0))
                .when(left, |half| half.left_0())
                .when(!left, |half| half.right_0())
                .bg(if on { primary } else { rest })
        };
        let size = if here { KNOB } else { DOT };
        let (press, moved, release) = (drag.clone(), drag.clone(), drag.clone());
        let (commit, level_name) = (commit.clone(), level.clone());
        v_flex()
            .id(("effort-stop", ix))
            .debug_selector({
                let selector = format!("effort-stop-{level}");
                move || selector
            })
            .w(px(STOP))
            .py(px(space::XXS))
            .gap(px(space::XXS))
            .items_center()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_, _, _, cx| {
                    press.update(cx, |drag, _| drag.at = Some(ix));
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(move |_, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(MouseButton::Left)
                    && moved.read(cx).at.is_some_and(|at| at != ix)
                {
                    moved.update(cx, |drag, _| drag.at = Some(ix));
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |state, _, window, cx| {
                    // Only a press that began on the line picks a level.
                    if release.read(cx).at.is_some() {
                        commit(level_name.clone(), state, window, cx);
                    }
                }),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(KNOB))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(ix > 0, |stop| stop.child(half(true, reached)))
                    .when(ix + 1 < count, |stop| {
                        stop.child(half(false, at.is_some_and(|at| ix < at)))
                    })
                    .child(
                        div()
                            .relative()
                            .size(px(size))
                            .rounded(px(size / 2.0))
                            .bg(if here && levels.chosen.is_empty() && drag.read(cx).at.is_none() {
                                popup
                            } else if reached {
                                primary
                            } else {
                                rest
                            })
                            // A ring marks the agent's own level, a full knob a chosen one.
                            .when(here, |knob| knob.border_2().border_color(primary)),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(if here { fg } else { muted })
                    .child(level.clone()),
            )
    });
    let stops: Vec<_> = stops.collect();
    let keys = {
        let (drag, commit, all) = (drag.clone(), commit.clone(), levels.all.clone());
        cx.listener(move |state, event: &KeyDownEvent, window, cx| {
            let step: isize = match event.keystroke.key.as_str() {
                "left" | "down" => -1,
                "right" | "up" => 1,
                "enter" | "space" => {
                    if let Some(level) = drag.read(cx).at.and_then(|at| all.get(at)).cloned() {
                        commit(level, state, window, cx);
                    }
                    cx.stop_propagation();
                    return;
                },
                _ => return,
            };
            let last = all.len() as isize - 1;
            drag.update(cx, |drag, _| {
                let from = drag.at.or(set).map_or(0, |at| at as isize + step);
                drag.at = Some(from.clamp(0, last.max(0)) as usize);
            });
            cx.stop_propagation();
            cx.notify();
        })
    };
    let following = levels.chosen.is_empty();
    v_flex()
        .debug_selector(|| "effort-line".to_owned())
        .track_focus(&drag.read(cx).focus)
        .on_key_down(keys)
        .gap(px(space::XXS))
        .child(h_flex().children(stops))
        .child(
            h_flex()
                .id("effort-follow")
                .debug_selector(|| "effort-follow".to_owned())
                .h(px(look::CHIP))
                .px(px(space::XS))
                .justify_between()
                .items_center()
                .rounded(px(space::XXS))
                .text_size(px(12.0))
                .text_color(if following { fg } else { muted })
                .cursor_pointer()
                .hover(move |row| row.bg(hover))
                .child(levels.follow.clone())
                .when(following, |row| row.child(Icon::new(IconName::Check).small()))
                .on_click(cx.listener(move |state, _, window, cx| {
                    commit(String::new(), state, window, cx);
                })),
        )
        .into_any_element()
}
