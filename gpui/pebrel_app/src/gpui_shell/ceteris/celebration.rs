//! GPUI element for the celebration burst (ADR-027). Drawn over the status
//! slot at the right end of a tab while Pebrel shows its completion tick,
//! which is exactly the moment a finished tab nobody is watching gets its dot.
//!
//! The animation runs once per appearance: GPUI drops the element's animation
//! state when the tick is gone, so the next finish starts a new burst. No
//! sound, no focus change; reduced motion and the setting turn it off.
//!
//! Do not pick the style here; `crate::ceteris::celebration` maps themes.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Hsla, IntoElement as _, ParentElement as _,
    SharedString, Styled as _, div, px,
};

use crate::ceteris::celebration::{BURST_MS, CelebrationStyle, particle};

/// Distance of the dot's centre from the tab's right edge.
const DOT_RIGHT: f32 = 14.0;
const GLYPH_PX: f32 = 9.0;

pub(crate) fn burst(key: SharedString, style: CelebrationStyle, color: Hsla) -> AnyElement {
    div()
        .absolute()
        .top_1_2()
        .right(px(DOT_RIGHT))
        .size(px(0.0))
        .children((0..style.particles()).map(move |index| {
            div()
                .absolute()
                .text_size(px(GLYPH_PX))
                .line_height(px(GLYPH_PX))
                .text_color(color)
                .child(style.glyph())
                .with_animation(
                    SharedString::from(format!("{key}-{index}")),
                    Animation::new(Duration::from_millis(BURST_MS)),
                    move |particle_div, t| {
                        let (x, y, opacity) = particle(style, index, t);
                        particle_div
                            .left(px(x - GLYPH_PX / 2.0))
                            .top(px(y - GLYPH_PX / 2.0))
                            .opacity(opacity)
                    },
                )
        }))
        .into_any_element()
}

/// The active theme's id for the style table. Ceteris themes added by the
/// theme port carry their own names; Pebrel's built-in themes all get stars.
pub(crate) fn theme_id(cx: &App) -> String {
    cx.try_global::<crate::gpui_shell::config::Settings>()
        .map(|settings| format!("{:?}", settings.resolved_theme.base_name()))
        .unwrap_or_default()
}
