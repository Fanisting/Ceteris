//! Rows that move smoothly when the layout changes (option L) and fade in and
//! out when they come and go (option P), picked by the user on 2026-12-13.
//!
//! A [`Flow`] belongs to one list: the folder blocks, the tab strip, the file
//! pills. The file tree has its own unfold motion. Three parts work together:
//!
//! * [`Flow::anchor`] wraps the list's content box (or its scroll container,
//!   with the scroll handle). Positions are measured from there, so scrolling
//!   moves nothing on its own.
//! * [`Flow::slot`] wraps one row under a stable key. It remembers where the
//!   row was painted last frame and, when the layout puts it somewhere else,
//!   paints it there first and springs to the new place (the "FLIP" idea of
//!   web layout animation, done in prepaint so there is no one frame jump).
//! * [`Flow::sync`] diffs the keys a list shows, so callers can fade new rows
//!   in ([`Flow::arrival`]) and draw a short lived copy of a removed row where
//!   it was ([`Flow::leaving`] and [`Flow::ghost`]).
//!
//! When the anchor's width changes (a window or panel resize, a fold) every
//! row snaps, so dragging a divider never drags rows behind it. Reduced motion
//! and the instant setting snap too.

use super::{ENTER, EXIT, silk, silk_exit};
use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId,
    InteractiveElement as _, IntoElement, LayoutId, ParentElement as _, Pixels, Point,
    ScrollHandle, Size, Styled as _, Window, div,
};
use std::{
    any::Any,
    cell::RefCell,
    collections::HashMap,
    hash::{Hash, Hasher},
    rc::Rc,
    time::{Duration, Instant},
};

/// How long a row or tab takes to glide to a new place (layout motion).
const MOVE: Duration = Duration::from_millis(300);

/// A critically damped spring (option S1, picked by the user on 2026-12-13):
/// it never passes its target, and when the target changes mid way it keeps
/// its current speed, so a quick second click turns a fold round smoothly
/// instead of starting it again from rest.
///
/// `response` is SwiftUI's "duration" of a spring with no bounce: the natural
/// period, so a response of 320 ms is visibly done in about 300 ms.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Spring {
    from: f32,
    velocity: f32,
    target: f32,
    start: Instant,
    omega: f32,
    tolerance: f32,
}

impl Spring {
    /// At rest on `value`.
    fn at(value: f32, now: Instant) -> Self {
        Self { from: value, velocity: 0.0, target: value, start: now, omega: 0.0, tolerance: 0.0 }
    }

    /// Head for `target`, keeping the current position and speed. A target it
    /// already heads for changes nothing, so calling this every frame is fine.
    fn aim(&mut self, target: f32, response: Duration, now: Instant) {
        if (target - self.target).abs() <= f32::EPSILON {
            return;
        }
        let (position, velocity) = self.state(now);
        self.omega = std::f32::consts::TAU / response.as_secs_f32().max(0.001);
        self.from = position;
        self.velocity = velocity;
        self.target = target;
        self.start = now;
        // Settled once within 0.2% of the distance travelled: well under a
        // pixel for anything on screen.
        self.tolerance =
            ((position - target).abs() + velocity.abs() / self.omega).max(0.001) * 0.002;
    }

    /// Jump to `to` (reduced motion, the instant setting, a dragged item).
    fn snap(&mut self, to: f32) {
        *self = Self::at(to, self.start);
    }

    fn value(&self, now: Instant) -> f32 {
        self.state(now).0
    }

    fn settled(&self, now: Instant) -> bool {
        self.state(now) == (self.target, 0.0)
    }

    /// Position and speed: x(t) = target + (d + (v0 + w d) t) e^(-w t).
    fn state(&self, now: Instant) -> (f32, f32) {
        if self.omega == 0.0 {
            return (self.target, 0.0);
        }
        let t = now.saturating_duration_since(self.start).as_secs_f32();
        let distance = self.from - self.target;
        let c = self.velocity + self.omega * distance;
        let decay = (-self.omega * t).exp();
        let position = self.target + (distance + c * t) * decay;
        let velocity = (self.velocity - self.omega * c * t) * decay;
        if (position - self.target).abs() <= self.tolerance
            && velocity.abs() <= self.tolerance * self.omega
        {
            (self.target, 0.0)
        } else {
            (position, velocity)
        }
    }
}

/// How long a row's last place is remembered after it stops being drawn, so
/// a removed row's copy can fade out where the row was.
const FORGET: Duration = Duration::from_secs(1);

/// A stable key for a row from anything hashable (a path, an id).
pub(crate) fn key(value: impl Hash) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// The motion state of one list. Cheap to clone; clones share the state.
#[derive(Clone)]
pub(crate) struct Flow(Rc<RefCell<FlowState>>);

struct FlowState {
    now: Instant,
    still: bool,
    /// The content origin this frame, set by the anchor's prepaint.
    anchor: Option<Point<Pixels>>,
    width: Option<Pixels>,
    /// The anchor kept its width since last frame: rows may glide.
    steady: bool,
    slots: HashMap<u64, SlotState>,
    revision: Option<u64>,
    /// The items of the last [`Flow::sync`], a `HashMap<u64, T>`.
    items: Box<dyn Any>,
    /// `now` of the frame before, to tell which rows were painted in it.
    last_frame: Instant,
    born: HashMap<u64, Instant>,
    leaving: Vec<(u64, Box<dyn Any>, Instant)>,
    /// Keys in the order of the last sync, and for each leaving key the key
    /// it followed that is still there (`None`: it was first).
    order: Vec<u64>,
    after: HashMap<u64, Option<u64>>,
    /// The layout itself moves smoothly this frame ([`Flow::follow`]), so rows follow it without a spring of their own.
    folding: bool,
}

struct SlotState {
    x: Spring,
    y: Spring,
    /// Where it was painted, relative to the anchor.
    painted: Point<f32>,
    size: Size<Pixels>,
    seen: Instant,
}

/// The flow stored under `id` for the element being drawn. Call it on every
/// frame the list is drawn (it lives in `use_keyed_state`).
pub(crate) fn flow(window: &mut Window, cx: &mut App, id: impl Into<ElementId>) -> Flow {
    let now = cx.background_executor().now();
    let still = super::still(cx);
    let flow = window
        .use_keyed_state(id, cx, |_, _| {
            Flow(Rc::new(RefCell::new(FlowState {
                now,
                still,
                anchor: None,
                width: None,
                steady: false,
                slots: HashMap::new(),
                revision: None,
                items: Box::new(()),
                last_frame: now,
                born: HashMap::new(),
                leaving: Vec::new(),
                order: Vec::new(),
                after: HashMap::new(),
                folding: false,
            })))
        })
        .read(cx)
        .clone();
    let busy = {
        let mut state = flow.0.borrow_mut();
        if state.now != now {
            state.last_frame = state.now;
        }
        state.now = now;
        state.still = still;
        state.folding = false;
        if still {
            state.born.clear();
            state.leaving.clear();
        }
        state.born.retain(|_, born| now.saturating_duration_since(*born) < ENTER);
        state.leaving.retain(|(_, _, left)| now.saturating_duration_since(*left) < EXIT);
        let gone: Vec<u64> = state.leaving.iter().map(|(key, _, _)| *key).collect();
        state.after.retain(|key, _| gone.contains(key));
        !state.born.is_empty() || !state.leaving.is_empty()
    };
    if busy {
        window.request_animation_frame();
    }
    flow
}

impl Flow {
    /// Tells the flow which items the list shows. `revision` changes whenever
    /// the list does; with an unchanged revision `items` is not called. Keys
    /// new since last time arrive, keys gone leave with their last item. The
    /// first sync, and any with `animate` false (typing a search), only
    /// records.
    pub(crate) fn sync<T: Clone + 'static>(
        &self,
        revision: u64,
        animate: bool,
        items: impl FnOnce() -> Vec<(u64, T)>,
    ) {
        let mut state = self.0.borrow_mut();
        if state.revision == Some(revision) {
            return;
        }
        let first = state.revision.is_none();
        state.revision = Some(revision);
        let items = items();
        let order: Vec<u64> = items.iter().map(|(key, _)| *key).collect();
        let next: HashMap<u64, T> = items.into_iter().collect();
        let previous_order = std::mem::replace(&mut state.order, order);
        let previous = std::mem::replace(&mut state.items, Box::new(()))
            .downcast::<HashMap<u64, T>>()
            .map(|items| *items)
            .unwrap_or_default();
        if !first && animate && !state.still {
            let now = state.now;
            for key in next.keys().filter(|key| !previous.contains_key(key)) {
                // Back while still leaving (a list empty for one frame, say):
                // it simply stays, with no fade in.
                let returning = state.leaving.iter().any(|(gone, _, _)| gone == key);
                if returning {
                    state.leaving.retain(|(gone, _, _)| gone != key);
                } else {
                    state.born.insert(*key, now);
                }
            }
            let mut kept = None;
            for key in previous_order {
                if next.contains_key(&key) {
                    kept = Some(key);
                } else if let Some(item) = previous.get(&key) {
                    state.born.remove(&key);
                    state.leaving.push((key, Box::new(item.clone()), now));
                    state.after.insert(key, kept);
                }
            }
        }
        state.items = Box::new(next);
    }

    /// How far `key` has arrived, 0 to 1 along Silk (1 for rows that were
    /// already there).
    pub(crate) fn arrival(&self, key: u64) -> f32 {
        let state = self.0.borrow();
        state.born.get(&key).map_or(1.0, |born| {
            let t = state.now.saturating_duration_since(*born).as_secs_f32() / ENTER.as_secs_f32();
            silk(t.min(1.0))
        })
    }

    /// Rows on their way out: key, last item and opacity (1 to 0).
    pub(crate) fn leaving<T: Clone + 'static>(&self) -> Vec<(u64, T, f32)> {
        let state = self.0.borrow();
        state
            .leaving
            .iter()
            .filter_map(|(key, item, left)| {
                let item = item.downcast_ref::<T>()?.clone();
                let t =
                    state.now.saturating_duration_since(*left).as_secs_f32() / EXIT.as_secs_f32();
                Some((*key, item, 1.0 - silk_exit(t.min(1.0))))
            })
            .collect()
    }

    /// The layout itself moves smoothly in this frame (a group folds, a tab
    /// shrinks away): rows stay on it instead of trailing behind.
    pub(crate) fn follow(&self) {
        self.0.borrow_mut().folding = true;
    }

    /// The row a leaving `key` came after (still shown), `None` when it was
    /// first: where [`Flow::collapse`] puts it back in the list.
    pub(crate) fn after(&self, key: u64) -> Option<u64> {
        self.0.borrow().after.get(&key).copied().flatten()
    }

    /// A removed row kept in the list's flow at its last size, folding shut
    /// (its height and the list's `gap` together, times `share`) while it
    /// fades, so the rows and everything after it close up smoothly. For lists that are as
    /// tall as their rows, where a [`Flow::ghost`] would be cut off. `None`
    /// when the row was never drawn.
    pub(crate) fn collapse(
        &self,
        key: u64,
        share: f32,
        gap: f32,
        child: impl IntoElement,
    ) -> Option<AnyElement> {
        let mut state = self.0.borrow_mut();
        let size = state.slots.get(&key)?.size;
        state.folding = true;
        Some(
            div()
                .relative()
                .flex_shrink_0()
                .w(size.width)
                // Its gap goes first, then the row: a negative margin would let
                // taffy squeeze the other rows. The last gap closes through
                // the rows' own springs.
                .h(gpui::px(((f32::from(size.height) + gap) * share - gap).max(0.0)))
                .overflow_hidden()
                .opacity(share)
                .child(div().w(size.width).h(size.height).child(child))
                .child(div().absolute().top_0().left_0().size_full().occlude())
                .into_any_element(),
        )
    }

    /// Wraps the box positions are measured from: the list's content, or its
    /// scroll container together with the `scroll` handle that moves it.
    pub(crate) fn anchor(
        &self,
        child: impl IntoElement,
        scroll: Option<ScrollHandle>,
    ) -> FlowAnchor {
        FlowAnchor { flow: self.clone(), scroll, resize: None, child: child.into_any_element() }
    }

    /// Wraps one row of the list under its stable `key`.
    pub(crate) fn slot(&self, key: u64, child: impl IntoElement) -> FlowSlot {
        FlowSlot {
            flow: self.clone(),
            key,
            nudge: Point::default(),
            lift: 0.0,
            pinned: false,
            child: child.into_any_element(),
        }
    }

    /// A copy of a removed row, drawn where the row was last painted, at its
    /// size, faded to `opacity`. Clicks on it are blocked. `None` when the row
    /// was never drawn (it was scrolled away).
    ///
    /// Put it inside the anchored box (or any box positioned with it): it is
    /// absolutely positioned and moved into place in prepaint.
    pub(crate) fn ghost(
        &self,
        key: u64,
        opacity: f32,
        child: impl IntoElement,
    ) -> Option<AnyElement> {
        let state = self.0.borrow();
        let slot = state.slots.get(&key)?;
        let body = div()
            .absolute()
            .w(slot.size.width)
            .h(slot.size.height)
            .opacity(opacity)
            .child(child)
            .child(div().absolute().top_0().left_0().size_full().occlude());
        Some(
            FlowGhost { flow: self.clone(), at: slot.painted, child: body.into_any_element() }
                .into_any_element(),
        )
    }
}

fn relative(point: Point<Pixels>, anchor: Point<Pixels>) -> Point<f32> {
    Point { x: f32::from(point.x - anchor.x), y: f32::from(point.y - anchor.y) }
}

/// See [`Flow::anchor`].
pub(crate) struct FlowAnchor {
    flow: Flow,
    scroll: Option<ScrollHandle>,
    resize: Option<f32>,
    child: AnyElement,
}

impl FlowAnchor {
    /// Watch this width for resizes instead of the anchored box's own, for a
    /// row only as wide as its content (it narrows when an item leaves).
    pub(crate) fn resize_with(mut self, width: f32) -> Self {
        self.resize = Some(width);
        self
    }
}

impl IntoElement for FlowAnchor {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for FlowAnchor {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        {
            let mut state = self.flow.0.borrow_mut();
            let scroll = self.scroll.as_ref().map(ScrollHandle::offset).unwrap_or_default();
            state.anchor = Some(bounds.origin + scroll);
            let width = self.resize.map(gpui::px).unwrap_or(bounds.size.width);
            state.steady = state.width == Some(width);
            state.width = Some(width);
            // Frames can be seconds apart in an idle window: a row painted in
            // the last frame is always kept, however long ago that was.
            let (now, last_frame) = (state.now, state.last_frame);
            state.slots.retain(|_, slot| {
                slot.seen >= last_frame || now.saturating_duration_since(slot.seen) < FORGET
            });
        }
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

/// See [`Flow::slot`].
pub(crate) struct FlowSlot {
    flow: Flow,
    key: u64,
    nudge: Point<f32>,
    lift: f32,
    pinned: bool,
    child: AnyElement,
}

impl FlowSlot {
    /// Moves the row's target by this much without a layout change: a tab
    /// making way for a dragged one, or the dragged tab itself. The row
    /// springs to it like to any other new place.
    pub(crate) fn nudge(mut self, x: f32, y: f32) -> Self {
        self.nudge = Point { x, y };
        self
    }

    /// Paints the row this much lower, outside the spring: the small drift of
    /// an arriving row.
    pub(crate) fn lift(mut self, y: f32) -> Self {
        self.lift = y;
        self
    }

    /// Follows its target exactly (a tab under the pointer).
    pub(crate) fn pinned(mut self, pinned: bool) -> Self {
        self.pinned = pinned;
        self
    }
}

impl IntoElement for FlowSlot {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for FlowSlot {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let offset = {
            let mut state = self.flow.0.borrow_mut();
            match state.anchor {
                None => None,
                Some(anchor) => {
                    let laid = relative(bounds.origin, anchor);
                    let target = Point { x: laid.x + self.nudge.x, y: laid.y + self.nudge.y };
                    let now = state.now;
                    let snap = state.still || !state.steady || state.folding || self.pinned;
                    let slot = state.slots.entry(self.key).or_insert_with(|| SlotState {
                        x: Spring::at(target.x, now),
                        y: Spring::at(target.y, now),
                        painted: target,
                        size: bounds.size,
                        seen: now,
                    });
                    if snap {
                        slot.x.snap(target.x);
                        slot.y.snap(target.y);
                    } else {
                        slot.x.aim(target.x, MOVE, now);
                        slot.y.aim(target.y, MOVE, now);
                    }
                    let shown = Point { x: slot.x.value(now), y: slot.y.value(now) + self.lift };
                    let moving = !slot.x.settled(now) || !slot.y.settled(now);
                    slot.painted = shown;
                    slot.size = bounds.size;
                    slot.seen = now;
                    Some((Point { x: shown.x - laid.x, y: shown.y - laid.y }, moving))
                },
            }
        };
        match offset {
            Some((offset, moving)) => {
                if moving {
                    window.request_animation_frame();
                }
                let offset = Point { x: gpui::px(offset.x), y: gpui::px(offset.y) };
                window.with_element_offset(offset, |window| {
                    self.child.prepaint(window, cx);
                });
            },
            // Not inside an anchor (yet): drawn where laid out.
            None => {
                self.child.prepaint(window, cx);
            },
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

/// See [`Flow::ghost`].
struct FlowGhost {
    flow: Flow,
    at: Point<f32>,
    child: AnyElement,
}

impl IntoElement for FlowGhost {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for FlowGhost {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let anchor = self.flow.0.borrow().anchor;
        match anchor {
            Some(anchor) => {
                let laid = relative(bounds.origin, anchor);
                let offset =
                    Point { x: gpui::px(self.at.x - laid.x), y: gpui::px(self.at.y - laid.y) };
                window.with_element_offset(offset, |window| {
                    self.child.prepaint(window, cx);
                });
            },
            None => {
                self.child.prepaint(window, cx);
            },
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(now: Instant) -> Flow {
        Flow(Rc::new(RefCell::new(FlowState {
            now,
            still: false,
            anchor: None,
            width: None,
            steady: false,
            slots: HashMap::new(),
            revision: None,
            items: Box::new(()),
            last_frame: now,
            born: HashMap::new(),
            leaving: Vec::new(),
            order: Vec::new(),
            after: HashMap::new(),
            folding: false,
        })))
    }

    #[test]
    fn sync_marks_new_rows_arriving_and_removed_rows_leaving_with_their_item() {
        let now = Instant::now();
        let flow = state(now);
        flow.sync(1, true, || vec![(1, "a"), (2, "b"), (3, "c")]);
        // The first sync only records: nothing fades in when a list opens.
        assert_eq!(flow.arrival(1), 1.0);
        assert!(flow.leaving::<&str>().is_empty());

        flow.sync(2, true, || vec![(1, "a"), (3, "c"), (4, "d")]);
        assert_eq!(flow.arrival(4), 0.0);
        assert_eq!(flow.arrival(1), 1.0);
        let leaving = flow.leaving::<&str>();
        assert_eq!(leaving.len(), 1);
        assert_eq!((leaving[0].0, leaving[0].1), (2, "b"));
        assert_eq!(leaving[0].2, 1.0);
        // "b" followed "a", which is still shown.
        assert_eq!(flow.after(2), Some(1));

        // The same revision again is not even asked for its items.
        flow.sync::<&str>(2, true, || unreachable!());
    }

    #[test]
    fn a_row_that_comes_back_just_stays_and_quiet_syncs_only_record() {
        let now = Instant::now();
        let flow = state(now);
        flow.sync(1, true, || vec![(1, ()), (2, ())]);
        flow.sync(2, true, || vec![(1, ())]);
        assert_eq!(flow.leaving::<()>().len(), 1);
        flow.sync(3, true, || vec![(1, ()), (2, ())]);
        assert!(flow.leaving::<()>().is_empty());
        assert_eq!(flow.arrival(2), 1.0, "back while leaving: no fade in");

        let quiet = state(now);
        quiet.sync(1, true, || vec![(1, ())]);
        quiet.sync(2, false, || vec![(2, ())]);
        assert_eq!(quiet.arrival(2), 1.0);
        assert!(quiet.leaving::<()>().is_empty());
    }

    #[test]
    fn a_spring_reversed_mid_way_keeps_its_speed_and_never_overshoots() {
        let start = Instant::now();
        let mut spring = Spring::at(0.0, start);
        spring.aim(100.0, MOVE, start);
        let step = Duration::from_millis(8);
        let half = start + MOVE / 3;
        let reached = spring.value(half);
        let before = spring.value(half - step);
        assert!(reached > 0.0 && reached < 100.0);
        // Turned round: still moving up for a moment (speed kept, no restart
        // from rest), then back down to 0 without passing it.
        spring.aim(0.0, MOVE, half);
        assert!((spring.value(half) - reached).abs() < 1e-3, "no jump on reversal");
        let after = spring.value(half + step);
        assert!(after - reached > 0.0 && reached - before > 0.0, "speed carried through the turn");
        let mut lowest = f32::MAX;
        for ms in 0..2000 {
            let value = spring.value(half + Duration::from_millis(ms));
            assert!(value >= 0.0 && value <= 100.0, "overshoot: {value}");
            lowest = lowest.min(value);
        }
        assert_eq!(lowest, 0.0);
        assert!(spring.settled(half + Duration::from_millis(1000)));
        assert!(!spring.settled(half + Duration::from_millis(100)));
    }

    #[test]
    fn a_spring_aimed_at_its_own_target_does_not_restart() {
        let start = Instant::now();
        let mut spring = Spring::at(0.0, start);
        spring.aim(10.0, MOVE, start);
        let later = start + MOVE / 2;
        let value = spring.value(later);
        spring.aim(10.0, MOVE, later);
        assert_eq!(spring.value(later), value);
        spring.snap(3.0);
        assert!(spring.settled(later));
        assert_eq!(spring.value(later), 3.0);
    }
}
