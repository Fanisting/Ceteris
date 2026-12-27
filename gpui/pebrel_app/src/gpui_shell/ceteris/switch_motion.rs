//! Small shared pieces that make a switch move instead of jump (user,
//! 2026-12-26), all on the Silk curve and timings of `gpui_shell/motion.rs`:
//!
//! - [`fade`], [`lit`], [`ring`]: a highlight that fades in and out behind an
//!   item, so the chosen folder, tab, chip or button changes softly.
//! - [`turn`], [`fold_arrow`]: an arrow that turns when its group opens.
//! - [`Fold`]: a group whose rows unfold and fold up.
//! - [`arrive`]: something new that fades in while drifting into place.
//!
//! They keep their own state by element id, so a caller only says which state
//! it is in now. A first draw is at rest: nothing plays when a window opens.
//! Reduced motion and the "instant" tab motion setting skip all of it.
//!
//! Do not use these on the terminal: its output and focus never wait for
//! motion. Drop-down menus are in `silk_menu.rs`.

use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Div, ElementId, Hsla, IntoElement,
    ParentElement as _, Pixels, RenderOnce, Styled as _, Window, div, px, radians,
};
use gpui_component::{ElementExt as _, Icon, IconName};

use crate::gpui_shell::motion::{ENTER, EXIT, FOLD, glide, silk};

fn share(on: bool) -> f32 {
    if on { 1.0 } else { 0.0 }
}

/// Covers its parent (which must be `relative`) with `content` while `on`,
/// fading at each change. Takes no room and no clicks.
#[derive(IntoElement)]
pub(crate) struct Fade {
    id: ElementId,
    on: bool,
    /// How far it reaches outside the parent's inner box (over its border).
    outset: f32,
    content: AnyElement,
}

pub(crate) fn fade(id: impl Into<ElementId>, on: bool, content: impl IntoElement) -> Fade {
    Fade { id: id.into(), on, outset: 0.0, content: content.into_any_element() }
}

/// A fill behind an item while it is chosen. Add it as the first child.
pub(crate) fn lit(id: impl Into<ElementId>, on: bool, color: Hsla, radius: Pixels) -> Fade {
    fade(id, on, div().size_full().rounded(radius).bg(color))
}

/// An outline on an item while it is chosen. The item keeps a transparent
/// border of the same `width`, so the outline moves nothing.
pub(crate) fn ring(
    id: impl Into<ElementId>,
    on: bool,
    color: Hsla,
    width: f32,
    radius: Pixels,
) -> Fade {
    let line = div().size_full().rounded(radius).border(px(width)).border_color(color);
    Fade { outset: width, ..fade(id, on, line) }
}

impl RenderOnce for Fade {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let target = share(self.on);
        let duration = if self.on { ENTER } else { EXIT };
        let shown = glide(window, cx, self.id, target, target, duration);
        div()
            .absolute()
            .inset(px(-self.outset))
            .opacity(shown)
            .when(shown > 0.0, |cover| cover.child(self.content))
    }
}

/// `icon` turned by `angle` radians while `on`.
#[derive(IntoElement)]
pub(crate) struct Turn {
    id: ElementId,
    icon: Icon,
    on: bool,
    angle: f32,
}

/// The arrow of a group: points right while closed and down while open.
/// `style` sets its size and colour.
pub(crate) fn fold_arrow(
    id: impl Into<ElementId>,
    open: bool,
    style: impl FnOnce(Icon) -> Icon,
) -> Turn {
    let icon = style(Icon::new(IconName::ChevronRight));
    Turn { id: id.into(), icon, on: open, angle: std::f32::consts::FRAC_PI_2 }
}

/// The arrow of a field with a list below: points down, and up while open.
pub(crate) fn turn(
    id: impl Into<ElementId>,
    open: bool,
    style: impl FnOnce(Icon) -> Icon,
) -> Turn {
    let icon = style(Icon::new(IconName::ChevronDown));
    Turn { id: id.into(), icon, on: open, angle: std::f32::consts::PI }
}

impl RenderOnce for Turn {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let target = share(self.on);
        let turned = glide(window, cx, self.id, target, target, ENTER);
        self.icon.rotate(radians(self.angle * turned))
    }
}

/// How much of a folding group shows now. Ask on every draw, also while it is
/// closed, and build the rows only while [`Fold::visible`].
pub(crate) struct Fold {
    shown: f32,
    height: Rc<Cell<f32>>,
    scrolls: bool,
}

impl Fold {
    pub(crate) fn new(id: impl AsRef<str>, open: bool, window: &mut Window, cx: &mut App) -> Self {
        let id = id.as_ref();
        let target = share(open);
        let shown = glide(window, cx, format!("{id}-fold"), target, target, FOLD);
        let height = window
            .use_keyed_state(format!("{id}-fold-height"), cx, |_, _| Rc::new(Cell::new(0.0_f32)))
            .read(cx)
            .clone();
        Self { shown, height, scrolls: false }
    }

    /// The content scrolls inside a limited height: fold that height, not the
    /// full length of the list.
    pub(crate) fn scrolls(mut self) -> Self {
        self.scrolls = true;
        self
    }

    pub(crate) fn visible(&self) -> bool {
        self.shown > 0.0
    }

    /// On its way open or shut, so what comes after it moves with it.
    pub(crate) fn moving(&self) -> bool {
        self.shown > 0.0 && self.shown < 1.0
    }

    /// The group at its height of this moment, measured from the content as
    /// it was last drawn. A group never drawn before has no height in its
    /// first frame, which is where it starts anyway.
    pub(crate) fn wrap(self, content: impl IntoElement) -> Div {
        let full = self.height.get();
        let resting = self.shown >= 1.0;
        let height = self.height;
        let keep = !resting && self.scrolls && full > 0.0;
        let measure = move |bounds: gpui::Bounds<Pixels>, _: &mut Window, _: &mut App| {
            if !keep {
                height.set(f32::from(bounds.size.height));
            }
        };
        let column = div().flex().flex_col().w_full().child(content);
        if resting {
            // A plain column, so a scrolling list inside keeps its limits.
            return column.relative().min_h_0().on_prepaint(measure);
        }
        div()
            .relative()
            .w_full()
            .flex_shrink_0()
            .overflow_hidden()
            .h(px(full * self.shown))
            .opacity(self.shown)
            .child(
                column
                    .absolute()
                    .top_0()
                    .left_0()
                    .when(keep, |column| column.max_h(px(full)))
                    .on_prepaint(measure),
            )
    }
}

/// `body` fading in while it drifts `dx`, `dy` pixels into place. Plays each
/// time an element with this `id` appears, so put what changed into the `id`.
pub(crate) fn arrive(
    id: impl Into<ElementId>,
    body: Div,
    dx: f32,
    dy: f32,
    cx: &App,
) -> AnyElement {
    if cx.reduce_motion() || crate::gpui_shell::config::tab_reveal_instant(cx) {
        return body.into_any_element();
    }
    body.relative()
        .with_animation(id, Animation::new(ENTER).with_easing(silk), move |body, t| {
            body.opacity(t).left(px(dx * (1.0 - t))).top(px(dy * (1.0 - t)))
        })
        .into_any_element()
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests {
    use super::*;
    use gpui::{Context, InteractiveElement as _, Render, TestAppContext};

    struct Group(bool);

    impl Render for Group {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let fold = Fold::new("group", self.0, window, cx);
            let rows = fold.visible().then(|| fold.wrap(div().h(px(100.0)).w_full()));
            div().size_full().child(
                div().w_full().debug_selector(|| "group".to_owned()).children(rows),
            )
        }
    }

    #[gpui::test]
    fn a_group_folds_through_its_middle_and_opens_again(cx: &mut TestAppContext) {
        let (group, cx) = cx.add_window_view(|_, _| Group(true));
        let height = |cx: &mut gpui::VisualTestContext| {
            f32::from(cx.debug_bounds("group").expect("the group is drawn").size.height)
        };
        let step = |cx: &mut gpui::VisualTestContext, time| {
            cx.executor().advance_clock(time);
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        };
        step(cx, FOLD);
        assert_eq!(height(cx), 100.0, "a group drawn open does not play");
        for (open, end) in [(false, 0.0), (true, 100.0)] {
            group.update(cx, |group, cx| {
                group.0 = open;
                cx.notify();
            });
            cx.run_until_parked();
            step(cx, FOLD / 3);
            let middle = height(cx);
            assert!(middle > 0.0 && middle < 100.0, "open={open}: {middle}");
            step(cx, FOLD);
            assert_eq!(height(cx), end, "open={open}");
        }
    }
}
