//! The notice card and the notices of each window. Every notice goes through
//! `gpui_shell/toast.rs`, which decides whether, where and how long it shows.
//!
//! Why not `gpui_component::notification`: that card hard codes its own motion
//! (250 ms, in from above, removed after 150 ms while still half visible), so
//! notices could not move on the Silk curve like the rest of the shell (user,
//! 2026-12-26, option A "Silk everywhere"). The look is unchanged.
//!
//! Do not add timers or duplicate checks here; they belong to `toast.rs`.

use std::any::TypeId;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Animation, AnimationExt as _, AnyElement, App, AppContext as _, ClickEvent, Context, ElementId,
    Entity, Global, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, StyleRefinement, Styled, Subscription, Window, WindowId, div,
    px,
};
use gpui_component::StyledExt as _;

use crate::gpui_shell::motion::{ENTER, EXIT, silk, silk_exit};
use crate::gpui_shell::prelude::*;

/// How far a notice slides in from the window's right edge, and back out.
const SLIDE: f32 = 46.0;

type Content = Rc<dyn Fn(&mut Notice, &mut Window, &mut Context<Notice>) -> AnyElement>;
type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// What a notice replaces: a new one with the same kind and key takes the
/// place of the old one.
#[derive(Clone, PartialEq)]
struct NoticeId(TypeId, ElementId);

pub(crate) struct Notice {
    id: Option<NoticeId>,
    style: StyleRefinement,
    content: Option<Content>,
    on_click: Option<OnClick>,
    closing: bool,
}

impl Styled for Notice {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl Notice {
    pub(crate) fn new() -> Self {
        Self {
            id: None,
            style: StyleRefinement::default(),
            content: None,
            on_click: None,
            closing: false,
        }
    }

    pub(crate) fn id1<T: 'static>(mut self, key: impl Into<ElementId>) -> Self {
        self.id = Some(NoticeId(TypeId::of::<T>(), key.into()));
        self
    }

    /// The inside of the card; build it with `look::notice_body`.
    pub(crate) fn content(
        mut self,
        content: impl Fn(&mut Self, &mut Window, &mut Context<Self>) -> AnyElement + 'static,
    ) -> Self {
        self.content = Some(Rc::new(content));
        self
    }

    /// Runs when the card itself is clicked, which also dismisses it.
    pub(crate) fn on_click(
        mut self,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(on_click));
        self
    }

    /// Slide the card out, then drop it from its window.
    pub(crate) fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        self.closing = true;
        cx.notify();
        let id = cx.entity_id();
        window
            .spawn(cx, async move |cx| {
                cx.background_executor().timer(EXIT).await;
                // An error means the window closed meanwhile, notices included.
                let _ = cx.update(|window, cx| {
                    edit(window, cx, |notices| notices.retain(|note| note.entity_id() != id))
                });
            })
            .detach();
    }
}

impl Render for Notice {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = self.content.clone().map(|content| content(self, window, cx));
        let closing = self.closing;
        h_flex()
            .id("notice")
            .group("notice")
            .occlude()
            .relative()
            .w_112()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().tokens.popover)
            .shadow_md()
            .refine_style(&self.style)
            .child(v_flex().flex_1().overflow_hidden().children(content))
            .child(
                div()
                    .absolute()
                    .top_1()
                    .right_1()
                    .invisible()
                    .group_hover("notice", |x| x.visible())
                    .child(Button::new("close").icon(IconName::Close).ghost().xsmall().on_click(
                        cx.listener(|note, _, window, cx| {
                            cx.stop_propagation();
                            note.dismiss(window, cx);
                        }),
                    )),
            )
            .when_some(self.on_click.clone(), |card, on_click| {
                card.on_click(cx.listener(move |note, event, window, cx| {
                    note.dismiss(window, cx);
                    on_click(event, window, cx);
                }))
            })
            .on_aux_click(cx.listener(|note, event: &ClickEvent, window, cx| {
                if event.is_middle_click() {
                    note.dismiss(window, cx);
                }
            }))
            .with_animation(
                ("notice-motion", closing as usize),
                if closing {
                    Animation::new(EXIT).with_easing(silk_exit)
                } else {
                    Animation::new(ENTER).with_easing(silk)
                },
                move |card, t| {
                    let shown = if closing { 1.0 - t } else { t };
                    card.left(px(SLIDE * (1.0 - shown)))
                        .opacity(shown)
                        // A shadow under a half faded card reads as a dark box.
                        .when(shown < 0.85, |card| card.shadow_none())
                },
            )
    }
}

struct Notices {
    by_window: HashMap<WindowId, Vec<Entity<Notice>>>,
    _closed: Subscription,
}

impl Global for Notices {}

fn edit(window: &mut Window, cx: &mut App, change: impl FnOnce(&mut Vec<Entity<Notice>>)) {
    if !cx.has_global::<Notices>() {
        let _closed = cx.on_window_closed(|cx, window_id| {
            cx.global_mut::<Notices>().by_window.remove(&window_id);
        });
        cx.set_global(Notices { by_window: HashMap::new(), _closed });
    }
    let id = window.window_handle().window_id();
    change(cx.global_mut::<Notices>().by_window.entry(id).or_default());
    window.refresh();
}

/// The notices of `window`, oldest first.
pub(crate) fn all(window: &Window, cx: &App) -> Vec<Entity<Notice>> {
    cx.try_global::<Notices>()
        .and_then(|notices| notices.by_window.get(&window.window_handle().window_id()))
        .cloned()
        .unwrap_or_default()
}

/// Add `notice`, replacing the one with the same id.
pub(crate) fn push(notice: Notice, window: &mut Window, cx: &mut App) {
    let same = notice.id.clone().and_then(|id| {
        all(window, cx).into_iter().find(|note| note.read(cx).id.as_ref() == Some(&id))
    });
    let notice = cx.new(|_| notice);
    edit(window, cx, |notices| {
        notices.retain(|note| Some(note) != same.as_ref());
        notices.push(notice);
    });
}

/// Drop all but the newest `count` at once: cards outside the visible stack.
pub(crate) fn keep_newest(count: usize, window: &mut Window, cx: &mut App) {
    edit(window, cx, |notices| {
        notices.drain(..notices.len().saturating_sub(count));
    });
}

/// Dismiss every notice of kind `T`.
pub(crate) fn dismiss_kind<T: 'static>(window: &mut Window, cx: &mut App) {
    dismiss_where(window, cx, |id| id.0 == TypeId::of::<T>());
}

/// Dismiss the notice of kind `T` with `key`.
pub(crate) fn dismiss_one<T: 'static>(
    key: impl Into<ElementId>,
    window: &mut Window,
    cx: &mut App,
) {
    let wanted = NoticeId(TypeId::of::<T>(), key.into());
    dismiss_where(window, cx, |id| *id == wanted);
}

fn dismiss_where(window: &mut Window, cx: &mut App, matches: impl Fn(&NoticeId) -> bool) {
    for note in all(window, cx) {
        if note.read(cx).id.as_ref().is_some_and(&matches) {
            note.update(cx, |note, cx| note.dismiss(window, cx));
        }
    }
}
