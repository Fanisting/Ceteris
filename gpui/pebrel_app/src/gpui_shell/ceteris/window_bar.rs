//! The window's title bar, after `gpui_component::TitleBar`.
//!
//! The library draws minimize, maximize and close at a fixed 14 px in 34 px
//! columns. Next to the 16 px toolbar icons they look like another set, so
//! this copy gives the whole row one icon size and one distance. Dragging,
//! double click and the native hit areas work as in the library.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Decorations, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement, RenderOnce, StatefulInteractiveElement as _, StyleRefinement, Styled, Window,
    WindowControlArea, div, prelude::FluentBuilder as _, px,
};
use gpui_component::{ActiveTheme as _, Icon, InteractiveElementExt as _, StyledExt as _, h_flex};

use crate::gpui_shell::assets::window as icons;

/// Drawn icon size of `toolbar_button`: its 32 px button sets the icon to half.
const ICON: f32 = 16.0;
/// A toolbar button (32) and the gap to the next one (8).
const STEP: f32 = 40.0;
/// Centres minimize one `STEP` after the last toolbar button.
const LEAD: f32 = 4.0;

type OnClose = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub(crate) struct WindowBar {
    style: StyleRefinement,
    children: Vec<AnyElement>,
    on_close: Option<OnClose>,
}

impl WindowBar {
    pub(crate) fn new() -> Self {
        Self { style: StyleRefinement::default(), children: Vec::new(), on_close: None }
    }

    /// Linux only: Windows and macOS send their own close request.
    pub(crate) fn on_close_window(
        mut self,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }
}

impl Styled for WindowBar {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for WindowBar {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

fn control(
    id: &'static str,
    icon: &'static str,
    area: WindowControlArea,
    on_close: Option<OnClose>,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    let (hover_fg, hover_bg, active_bg) = if area == WindowControlArea::Close {
        (theme.danger_foreground, theme.danger, theme.danger_active)
    } else {
        (theme.secondary_foreground, theme.secondary_hover, theme.secondary_active)
    };
    div()
        .id(id)
        .flex()
        .w(px(STEP))
        .h_full()
        .flex_shrink_0()
        .justify_center()
        .items_center()
        .text_color(theme.foreground)
        .hover(|style| style.bg(hover_bg).text_color(hover_fg))
        .active(|style| style.bg(active_bg).text_color(hover_fg))
        // Windows acts on the hit area itself; no click handler is needed.
        .when(cfg!(windows), |this| this.window_control_area(area))
        .when(cfg!(target_os = "linux"), |this| {
            this.on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(move |event, window, cx| {
                cx.stop_propagation();
                match area {
                    WindowControlArea::Min => window.minimize_window(),
                    WindowControlArea::Max => window.zoom_window(),
                    _ => match &on_close {
                        Some(close) => close(event, window, cx),
                        None => window.remove_window(),
                    },
                }
            })
        })
        .child(Icon::empty().path(icon).size(px(ICON)))
}

fn controls(on_close: Option<OnClose>, window: &Window, cx: &App) -> Option<impl IntoElement> {
    if cfg!(target_os = "macos") {
        return None;
    }
    // A tiling window manager may support neither minimize nor maximize.
    let supported = window.window_controls();
    let (max_id, max_icon) = if window.is_maximized() {
        ("restore", icons::RESTORE)
    } else {
        ("maximize", icons::MAXIMIZE)
    };
    Some(
        h_flex()
            .id("window-controls")
            .flex_shrink_0()
            .h_full()
            .pl(px(LEAD))
            .when(supported.minimize, |this| {
                this.child(control("minimize", icons::MINIMIZE, WindowControlArea::Min, None, cx))
            })
            .when(supported.maximize, |this| {
                this.child(control(max_id, max_icon, WindowControlArea::Max, None, cx))
            })
            .child(control("close", icons::CLOSE, WindowControlArea::Close, on_close, cx)),
    )
}

impl RenderOnce for WindowBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let linux = cfg!(target_os = "linux");
        let client_decorated = matches!(window.window_decorations(), Decorations::Client { .. });
        // Set by a press on the bar; the first move after it drags the window.
        let pressed = window.use_state(cx, |_, _| false);
        let set = |value: bool| {
            let pressed = pressed.clone();
            move |cx: &mut App| pressed.update(cx, |pressed, _| *pressed = value)
        };
        let (down, up, out) = (set(true), set(false), set(false));

        div().flex_shrink_0().child(
            div()
                .id("title-bar")
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .h(gpui_component::TITLE_BAR_HEIGHT)
                .pl(px(if cfg!(target_os = "macos") { 80.0 } else { 12.0 }))
                .border_b_1()
                .border_color(cx.theme().title_bar_border)
                .bg(cx.theme().title_bar)
                .refine_style(&self.style)
                .when(linux, |this| this.on_double_click(|_, window, _| window.zoom_window()))
                .when(cfg!(target_os = "macos"), |this| {
                    this.on_double_click(|_, window, _| window.titlebar_double_click())
                })
                .on_mouse_down_out(move |_, _, cx| out(cx))
                .on_mouse_down(MouseButton::Left, move |_, _, cx| down(cx))
                .on_mouse_up(MouseButton::Left, move |_, _, cx| up(cx))
                .on_mouse_move(move |_, window, cx| {
                    if pressed.update(cx, |pressed, _| std::mem::take(pressed)) {
                        window.start_window_move();
                    }
                })
                .child(
                    h_flex()
                        .id("bar")
                        .h_full()
                        .justify_between()
                        .flex_shrink_0()
                        .flex_1()
                        .window_control_area(WindowControlArea::Drag)
                        .when(window.is_fullscreen(), |this| this.pl_3())
                        .when(linux && client_decorated, |this| {
                            this.child(
                                div().absolute().top_0().left_0().size_full().on_mouse_down(
                                    MouseButton::Right,
                                    |event, window, _| window.show_window_menu(event.position),
                                ),
                            )
                        })
                        .children(self.children),
                )
                .children(controls(self.on_close, window, cx)),
        )
    }
}
