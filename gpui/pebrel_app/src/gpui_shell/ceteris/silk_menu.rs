//! Drop-down menus that arrive on the Silk curve: the same `dropdown_menu`
//! methods as gpui-component's `DropdownMenu`, whose menus pop up in one
//! frame, with the menu fading in while it drifts away from its button.
//!
//! Import this [`DropdownMenu`] in place of the component's one. A menu closes
//! at once, as before, so the click that picks something acts immediately.
//! Menus opened at the pointer have their own layer (`look::menu_layer`).

use std::rc::Rc;

use gpui::{
    Anchor, App, Context, DismissEvent, ElementId, Entity, Focusable as _, InteractiveElement,
    IntoElement, ParentElement as _, RenderOnce, SharedString, StyleRefinement, Styled, Window,
    div,
};
use gpui_component::Selectable;
use gpui_component::button::Button;
use gpui_component::menu::PopupMenu;
use gpui_component::popover::Popover;

use crate::gpui_shell::motion::DRIFT;

type Build = Rc<dyn Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu>;

pub(crate) trait DropdownMenu:
    Styled + Selectable + InteractiveElement + IntoElement + 'static
{
    /// A menu under the button, from its left edge.
    fn dropdown_menu(
        self,
        build: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
    ) -> SilkMenu<Self> {
        self.dropdown_menu_with_anchor(Anchor::TopLeft, build)
    }

    fn dropdown_menu_with_anchor(
        mut self,
        anchor: impl Into<Anchor>,
        build: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
    ) -> SilkMenu<Self> {
        let style = self.style().clone();
        let id = self.interactivity().element_id.clone().unwrap_or(ElementId::from(0_usize));
        SilkMenu {
            id: SharedString::from(format!("dropdown-menu:{id:?}")),
            style,
            anchor: anchor.into(),
            trigger: self,
            build: Rc::new(build),
        }
    }
}

impl DropdownMenu for Button {}

#[derive(IntoElement)]
pub(crate) struct SilkMenu<T: Selectable + IntoElement + 'static> {
    id: SharedString,
    style: StyleRefinement,
    anchor: Anchor,
    trigger: T,
    build: Build,
}

/// How far a layer at `anchor` starts from its place: from its button's side.
pub(crate) fn drift(anchor: Anchor) -> f32 {
    match anchor {
        Anchor::BottomLeft | Anchor::BottomCenter | Anchor::BottomRight => DRIFT,
        _ => -DRIFT,
    }
}

impl<T: Selectable + IntoElement + 'static> RenderOnce for SilkMenu<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, style, anchor, trigger, build } = self;
        // The menu lives from opening to dismissal and is built anew after, so
        // its items follow the state of the moment it opens.
        let open = window.use_keyed_state(id.clone(), cx, |_, _| None::<Entity<PopupMenu>>);
        Popover::new(SharedString::from(format!("popover:{id}")))
            .appearance(false)
            .overlay_closable(false)
            .trigger(trigger)
            .trigger_style(style)
            .anchor(anchor)
            .content(move |_, window, cx| {
                let menu = open.read(cx).clone().unwrap_or_else(|| {
                    let build = build.clone();
                    let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
                        build(menu, window, cx)
                    });
                    open.update(cx, |open, _| *open = Some(menu.clone()));
                    menu.focus_handle(cx).focus(window, cx);
                    let popover = cx.entity();
                    let open = open.clone();
                    window
                        .subscribe(&menu, cx, move |_, _: &DismissEvent, window, cx| {
                            popover.update(cx, |popover, cx| popover.dismiss(window, cx));
                            open.update(cx, |open, _| *open = None);
                        })
                        .detach();
                    menu
                });
                let body = div().child(menu);
                super::switch_motion::arrive("silk-menu", body, 0.0, drift(anchor), cx)
            })
    }
}
