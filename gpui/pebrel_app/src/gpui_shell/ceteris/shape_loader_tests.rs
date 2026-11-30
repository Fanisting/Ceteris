use std::time::Duration;

use gpui::{
    AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div, px,
};

use super::ShapeLoader;

/// A window showing one loader while `waiting` is on.
struct Host {
    waiting: bool,
    delay: Duration,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size(px(200.0)).children(
            self.waiting
                .then(|| ShapeLoader::new("test-loader", 48.0).contained().delay(self.delay)),
        )
    }
}

fn host(delay: Duration, cx: &mut TestAppContext) -> (gpui::Entity<Host>, VisualTestContext) {
    cx.update(gpui_component::init);
    let (host, window) = cx.add_window_view(|_, _| Host { waiting: true, delay });
    (host, window.clone())
}

fn visible(window: &mut VisualTestContext) -> bool {
    window.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    window.debug_bounds("shape-loader").is_some()
}

#[gpui::test]
fn nothing_shows_during_the_delay_then_the_loader_appears(cx: &mut TestAppContext) {
    let (_, mut window) = host(super::DEFAULT_DELAY, cx);
    assert!(!visible(&mut window));
    window.executor().advance_clock(Duration::from_millis(200));
    assert!(!visible(&mut window));
    window.executor().advance_clock(Duration::from_millis(150));
    assert!(visible(&mut window));
}

#[gpui::test]
fn zero_delay_shows_at_once_and_a_new_wait_waits_again(cx: &mut TestAppContext) {
    let (host, mut window) = host(Duration::ZERO, cx);
    assert!(visible(&mut window));
    window.update(|_, cx| {
        host.update(cx, |host, cx| {
            host.waiting = false;
            host.delay = super::DEFAULT_DELAY;
            cx.notify();
        })
    });
    assert!(!visible(&mut window));
    window.update(|_, cx| {
        host.update(cx, |host, cx| {
            host.waiting = true;
            cx.notify();
        })
    });
    // The wait restarted when the loader came back, so the delay applies again.
    assert!(!visible(&mut window));
}

#[gpui::test]
fn reduced_motion_still_shows_the_loader(cx: &mut TestAppContext) {
    let (_, mut window) = host(Duration::ZERO, cx);
    window.update(|_, cx| cx.set_reduce_motion(true));
    assert!(visible(&mut window));
}
