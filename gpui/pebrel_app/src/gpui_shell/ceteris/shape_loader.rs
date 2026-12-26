//! The Ceteris waiting animation as a GPUI element (ADR-054): a filled shape
//! morphing through seven Material shapes while it turns, optionally inside a
//! filled circle, with an optional label. Shape math lives in
//! `crate::ceteris::shape_loader`.
//!
//! Use it for every wait a person can see: opening a file, a new tab before its
//! first output, connecting to a remote, the file tree reading a folder and the
//! model switch veil. Render it only while waiting; drop it when done.
//!
//! ```ignore
//! ShapeLoader::new("pdf-opening", 48.0).contained().label(text)
//! ShapeLoader::new("tree-loading", 16.0).label(text)           // beside text
//! ShapeLoader::new("link-connect", 16.0).delay(Duration::ZERO) // shows at once
//! ```
//!
//! Key design:
//! - One process wide clock: every loader on screen draws the same frame, in
//!   every window. The clock restarts when no loader was drawn for a while, so
//!   a new wait starts from the first shape.
//! - Nothing shows during the first [`DEFAULT_DELAY`] (300 ms) of a wait, so
//!   fast loads never flash a loader. The wait starts when the element with
//!   this id is first rendered and ends when it is not rendered in a frame.
//! - Frames are requested only while a loader is drawn. Reduced motion draws
//!   one still shape and no fade, and requests no frames after the delay.
//! - Colours follow Material's ContainedLoadingIndicator: the circle is the
//!   primary colour mixed into the surface, the shape is the primary colour,
//!   the label is muted text. Theme changes need no code here.
//!
//! Do not decide here when something is loading, and do not use sizes under
//! 14 px: the shapes stop reading as shapes.

use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, ElementId, Global, InteractiveElement as _,
    IntoElement,
    ParentElement as _, RenderOnce, SharedString, Styled as _, Window, canvas, div, point, px,
};
use gpui_component::ActiveTheme as _;

use crate::ceteris::shape_loader::{BARE_SCALE, CONTAINED_SCALE, FADE_IN, frame};
use crate::gpui_shell::motion::{DECOR_FRAME, frame_after};
pub(crate) use crate::ceteris::shape_loader::DEFAULT_DELAY;

/// A clock unused for this long restarts at the first shape.
const CLOCK_IDLE_RESET: Duration = Duration::from_millis(250);

/// Share of the primary colour in the circle behind the shape.
const CONTAINER_TINT: f32 = 0.22;

struct LoaderClock {
    start: Instant,
    last_drawn: Instant,
}
impl Global for LoaderClock {}

/// Time since the shared loader clock started, restarting it after a pause.
fn clock_elapsed(now: Instant, cx: &mut App) -> Duration {
    let restart = cx
        .try_global::<LoaderClock>()
        .is_none_or(|clock| now.saturating_duration_since(clock.last_drawn) > CLOCK_IDLE_RESET);
    if restart {
        cx.set_global(LoaderClock { start: now, last_drawn: now });
    }
    let clock = cx.global_mut::<LoaderClock>();
    clock.last_drawn = now;
    now.saturating_duration_since(clock.start)
}

/// When this loader's wait began (first frame it was rendered in).
struct Wait {
    since: Instant,
}

/// The waiting animation. See the module docs for when to use it.
#[derive(IntoElement)]
pub(crate) struct ShapeLoader {
    id: ElementId,
    size: f32,
    contained: bool,
    label: Option<SharedString>,
    delay: Duration,
}

impl ShapeLoader {
    /// `size` is the width and height of the mark in logical pixels: 48 for
    /// the contained form, 16 to 20 next to text. `id` must be unique among
    /// loaders shown at the same time in one window.
    pub(crate) fn new(id: impl Into<ElementId>, size: f32) -> Self {
        Self { id: id.into(), size, contained: false, label: None, delay: DEFAULT_DELAY }
    }

    /// Draw the filled circle behind the shape; a label then goes under it.
    pub(crate) fn contained(mut self) -> Self {
        self.contained = true;
        self
    }

    /// Text shown with the loader: under it when contained, beside it otherwise.
    pub(crate) fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Wait this long before showing anything. `Duration::ZERO` for waits that
    /// always take a while (remote connects), so the loader shows at once.
    pub(crate) fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }
}

impl RenderOnce for ShapeLoader {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = cx.background_executor().now();
        let reduced = cx.reduce_motion();
        let wait = window.use_keyed_state(self.id.clone(), cx, |_, _| Wait { since: now });
        let waited = now.saturating_duration_since(wait.read(cx).since);
        if waited < self.delay {
            // One frame when the delay ends, so the loader appears.
            frame_after(window, cx, (self.id.clone(), "frame"), self.delay - waited);
            return div().into_any_element();
        }
        if !reduced {
            frame_after(window, cx, (self.id.clone(), "frame"), DECOR_FRAME);
        }
        let elapsed = clock_elapsed(now, cx);
        let scale = if self.contained { CONTAINED_SCALE } else { BARE_SCALE };
        let points = frame(elapsed, scale, reduced);
        let theme = cx.theme();
        let shape_color = theme.primary;
        let circle =
            self.contained.then(|| theme.background.blend(theme.primary.opacity(CONTAINER_TINT)));
        let size = self.size;
        let mark = div().flex_none().size(px(size)).relative().children(circle.map(|color| {
            div().absolute().inset_0().rounded_full().bg(color).into_any_element()
        }));
        let mark = mark.child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let side = f32::from(bounds.size.width.min(bounds.size.height));
                    let mut path = gpui::PathBuilder::fill();
                    for (ix, &(x, y)) in points.iter().enumerate() {
                        let at =
                            point(bounds.origin.x + px(x * side), bounds.origin.y + px(y * side));
                        if ix == 0 { path.move_to(at) } else { path.line_to(at) }
                    }
                    path.close();
                    match path.build() {
                        Ok(path) => window.paint_path(path, shape_color),
                        Err(error) => {
                            log::warn!("shape loader: cannot build the outline path: {error}")
                        },
                    }
                },
            )
            .absolute()
            .inset_0(),
        );
        let mut root = div()
            .debug_selector(|| "shape-loader".to_owned())
            .flex()
            .items_center()
            .text_color(theme.muted_foreground);
        root = if self.contained && self.label.is_some() {
            root.flex_col().gap(px(super::look::TITLE_GAP))
        } else {
            root.flex_row().gap(px(8.0))
        };
        let root = root
            .child(mark)
            .children(self.label.map(|label| div().min_w_0().child(label).into_any_element()));
        if reduced {
            return root.into_any_element();
        }
        // The fade element first exists on the first visible frame, so the fade
        // starts there; a new wait mounts it again and fades in again.
        root.with_animation(
            ElementId::NamedChild(std::sync::Arc::new(self.id), "fade".into()),
            Animation::new(FADE_IN).with_easing(crate::gpui_shell::motion::silk),
            |root, t| root.opacity(t),
        )
        .into_any_element()
    }
}

/// The loader centred over an area, not taking clicks and not taking layout
/// (taking layout would resize a terminal's PTY). For a new tab before its
/// first output and a file that is opening.
pub(crate) fn centered_overlay(loader: ShapeLoader) -> AnyElement {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.0))
        .child(loader)
        .into_any_element()
}

#[cfg(all(test, feature = "gpui-test-support"))]
#[path = "shape_loader_tests.rs"]
mod tests;
