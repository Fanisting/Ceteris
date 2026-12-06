//! The app name in the title bar (`window-chrome`), with its easter egg: a
//! click makes the name hop, throws a ring of small stars and hearts, and a
//! bubble under it says "You found me!", a different line on each click.
//! Beta and dev builds add their channel after the name, as Electron's
//! "Ceteris Beta" and "Ceteris (dev)" labels. Purely decorative: no data,
//! settings or notifications.
//!
//! Hooks: `workspace/sidebar.rs::render_sidebar_title_bar` appends [`app_name`]
//! to its left button group, which already blocks window dragging, so the
//! click reaches the name and the rest of the title bar still drags. With tabs
//! on top, `workspace/top_tabs.rs` puts [`top_tabs_app_name`] before the strip
//! and keeps [`top_tabs_width`] out of the tab width budget.
//!
//! Key design:
//! - The bubble and sparkles are `deferred`, so they paint above the sidebar
//!   under the title bar instead of being covered by it.
//! - A click during a burst restarts it from the first frame.
//! - Reduced motion: no hop and no sparkles; the bubble only appears.
//!
//! Do not add sounds, system notifications or persistence here.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Rgba, StatefulInteractiveElement as _, Styled as _, Window, deferred, div, px,
};
use gpui_component::ActiveTheme as _;

use crate::i18n::Message;

/// Room for "Ceteris" in 16 px Segoe Script with its padding, and for the
/// channel chip. Fixed so the top tab strip can budget its width without
/// measuring text.
const NAME_W: f32 = 80.0;
const CHANNEL_W: f32 = 52.0;
/// Space between the name block and the first tab.
const TOP_TABS_GAP: f32 = 8.0;

/// How long the bubble stays, as in the Electron build.
const SHOW: Duration = Duration::from_millis(2600);
const HOP: Duration = Duration::from_millis(600);
const SPARKLE: Duration = Duration::from_millis(900);
const SPARKLE_GLYPHS: [&str; 8] = ["✦", "♥", "✧", "★", "♥", "✦", "✧", "♥"];
/// Lime, pink, lavender and gold of the app icon, not theme colours.
const SPARKLE_COLORS: [u32; 4] = [0xc5f07a, 0xff8fc8, 0xb9a8ff, 0xffd27a];
const LINES: [Message; 5] = [
    Message::CeterisLookEggFound,
    Message::CeterisLookEggGotMe,
    Message::CeterisLookEggPeekaboo,
    Message::CeterisLookEggAllElseEqual,
    Message::CeterisLookEggPokeAgain,
];

#[derive(Default)]
struct Egg {
    clicks: usize,
    burst: Option<(Instant, usize)>,
}

/// Offset of sparkle `index` at its full flight, in pixels from the name's
/// centre. The name touches the window top, so sparkles fly to the sides and
/// down only (from 27 degrees above the horizon on the right, round the bottom,
/// to 27 above on the left).
fn sparkle_offset(index: usize) -> (f32, f32) {
    let last = (SPARKLE_GLYPHS.len() - 1) as f32;
    let angle = (-0.15 + index as f32 / last * 1.3) * std::f32::consts::PI;
    let distance = 30.0 + (index % 3) as f32 * 10.0;
    (angle.cos() * distance, angle.sin() * distance)
}

/// The app name with the easter egg.
pub(crate) fn app_name() -> AppName {
    AppName
}

/// Width the name takes at the start of the top tab strip.
pub(crate) fn top_tabs_width(cx: &App) -> f32 {
    let channel = super::windows::channel_label(crate::gpui_shell::config::ui_language(cx));
    NAME_W + if channel.is_some() { CHANNEL_W } else { 0.0 } + TOP_TABS_GAP
}

/// The name for the start of the top tab strip: a block `width` wide (at
/// least [`top_tabs_width`]; the sidebar's width while the sidebar shows) that
/// blocks window dragging so clicks reach the easter egg and the Local badge,
/// which follows the name when given.
pub(crate) fn top_tabs_app_name(width: f32, badge: Option<AnyElement>) -> gpui::Div {
    div()
        .h_full()
        .w(px(width - TOP_TABS_GAP))
        .mr(px(TOP_TABS_GAP))
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap_2()
        .occlude()
        .child(app_name())
        .children(badge)
}

#[derive(IntoElement)]
pub(crate) struct AppName;

impl RenderOnce for AppName {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let egg = window.use_keyed_state("ceteris-app-name-egg", cx, |_, _| Egg::default());
        let now = cx.background_executor().now();
        let reduced = cx.reduce_motion();
        let burst = egg.read(cx).burst.and_then(|(start, line)| {
            let age = now.saturating_duration_since(start);
            (age < SHOW).then_some((age, line))
        });
        if burst.is_some() {
            window.request_animation_frame();
        }
        let theme = cx.theme();
        let language = crate::gpui_shell::config::ui_language(cx);
        let hop = burst.filter(|&(age, _)| !reduced && age < HOP).map_or(0.0, |(age, _)| {
            let t = age.as_secs_f32() / HOP.as_secs_f32();
            -6.0 * (std::f32::consts::PI * t).sin()
        });
        let name = div()
            .relative()
            .top(px(hop))
            .text_size(px(16.0))
            .font_family("Segoe Script")
            .italic()
            .font_weight(FontWeight::NORMAL)
            .text_color(theme.primary)
            .child(crate::brand::NAME);
        let channel = super::windows::channel_label(language).map(|label| {
            div()
                .ml(px(6.0))
                .px(px(6.0))
                .py(px(1.0))
                .rounded(px(super::look::BLOCK_RADIUS))
                .border_1()
                .border_color(theme.border)
                .text_size(px(11.0))
                .text_color(theme.muted_foreground)
                .whitespace_nowrap()
                .debug_selector(|| "ceteris-channel-label".to_owned())
                .child(label)
        });
        let click_egg = egg.clone();
        let mut root = div()
            .id("ceteris-app-name")
            .debug_selector(|| "ceteris-app-name".to_owned())
            .relative()
            .flex()
            .items_center()
            .px(px(4.0))
            .cursor_pointer()
            .child(name)
            .children(channel)
            .on_click(move |_, _, cx| {
                click_egg.update(cx, |egg, cx| {
                    let line = egg.clicks % LINES.len();
                    egg.clicks += 1;
                    egg.burst = Some((cx.background_executor().now(), line));
                    cx.notify();
                });
            });
        // An old burst stays stored; past `SHOW` it draws nothing.
        let Some((age, line)) = burst else { return root };
        if !reduced {
            root = root.children(sparkles(age));
        }
        let fade = {
            let t = age.as_secs_f32();
            let total = SHOW.as_secs_f32();
            (t / 0.15).min(1.0).min((total - t) / 0.3).clamp(0.0, 1.0)
        };
        let bubble = div()
            .absolute()
            .top(px(34.0))
            .left_0()
            .px(px(12.0))
            .py(px(6.0))
            .rounded(px(super::look::BLOCK_RADIUS))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .shadow_md()
            .text_size(px(super::look::BLOCK_TEXT))
            .text_color(theme.popover_foreground)
            .whitespace_nowrap()
            .opacity(fade)
            .child(language.text(LINES[line]));
        root.child(deferred(bubble).with_priority(2))
    }
}

fn sparkles(age: Duration) -> Vec<AnyElement> {
    SPARKLE_GLYPHS
        .iter()
        .enumerate()
        .filter_map(|(index, glyph)| {
            let delay = Duration::from_millis(index as u64 * 25);
            let t = age.checked_sub(delay)?.as_secs_f32() / SPARKLE.as_secs_f32();
            if t >= 1.0 {
                return None;
            }
            let ease = crate::motion::Easing::EaseOutQuad.sample(t);
            let (dx, dy) = sparkle_offset(index);
            let color: Hsla =
                Rgba::from(gpui::rgb(SPARKLE_COLORS[index % SPARKLE_COLORS.len()])).into();
            let sparkle = div()
                .absolute()
                .left(gpui::relative(0.5))
                .top(gpui::relative(0.5))
                .ml(px(dx * ease - 5.0))
                .mt(px(dy * ease - 7.0))
                .text_size(px(11.0))
                .not_italic()
                .text_color(color.opacity(1.0 - t * t))
                .child(*glyph);
            Some(deferred(sparkle).with_priority(2).into_any_element())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn sparkles_fly_sideways_and_down_never_up_past_the_window_top() {
        for index in 0..super::SPARKLE_GLYPHS.len() {
            let (_, dy) = super::sparkle_offset(index);
            // y grows downward; the highest sparkle rises at most about half its distance.
            assert!(dy > -25.0, "sparkle {index} flies up {dy}");
        }
        let (first, _) = super::sparkle_offset(0);
        let (last, _) = super::sparkle_offset(super::SPARKLE_GLYPHS.len() - 1);
        assert!(first > 0.0 && last < 0.0);
    }
}
