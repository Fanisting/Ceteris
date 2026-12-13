//! Daily cost chart of next prompt suggestions (`next-prompt`, Electron
//! `C:NextPromptCostChart.tsx`): 14 stacked bars, one colour per model (a
//! model keeps its colour across days), a legend, and the day's total on
//! hover. Data comes from `crate::ceteris::next_prompt::usage::daily_chart`.
//!
//! Plain divs, no chart library: 14 bars do not need one.

use gpui::{
    AnyElement, App, Hsla, InteractiveElement as _, IntoElement as _, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, px,
};
use gpui_component::{ActiveTheme as _, h_flex, v_flex};

use crate::ceteris::next_prompt::usage::{self, Usage};

pub(crate) const DAYS: u32 = 14;
/// Models past this fold into "other", so the legend stays short.
pub(crate) const MAX_MODELS: usize = 4;
const HEIGHT: f32 = 72.0;
const BAR_WIDTH: f32 = 14.0;

fn colors(cx: &App) -> [Hsla; 5] {
    let theme = cx.theme();
    [theme.chart_1, theme.chart_2, theme.chart_3, theme.chart_4, theme.chart_5]
}

pub(crate) fn chart(data: &Usage, cx: &App) -> AnyElement {
    let (series, bars) = usage::daily_chart(data, usage::local_today(), DAYS, MAX_MODELS);
    let palette = colors(cx);
    let muted = cx.theme().muted_foreground;
    let track = cx.theme().muted;
    let peak = bars.iter().map(|bar| bar.cost_usd).fold(0.0_f64, f64::max);
    let columns = bars.iter().enumerate().map(|(index, bar)| {
        let tip: SharedString = format!("{}  ${:.4}", bar.day.format("%m-%d"), bar.cost_usd).into();
        let segments =
            bar.parts.iter().enumerate().filter(|(_, part)| **part > 0.0).map(|(slot, part)| {
                let share = if peak > 0.0 { (*part / peak) as f32 } else { 0.0 };
                div().w_full().h(px(HEIGHT * share)).bg(palette[slot % palette.len()])
            });
        div()
            .id(("ceteris-cost-bar", index))
            .w(px(BAR_WIDTH))
            .h(px(HEIGHT))
            .flex()
            .flex_col_reverse()
            // A thin bar (rule 4 of shape-spacing.md): a 3 px corner, not a token.
            .rounded(px(3.0))
            .overflow_hidden()
            .bg(track)
            .tooltip(move |window, cx| {
                gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
            })
            .children(segments)
    });
    let legend = series.iter().enumerate().map(|(slot, name)| {
        h_flex()
            .gap_1()
            .items_center()
            // An 8 px colour swatch, a mark: 2 px corner, not a token.
            .child(div().size(px(8.0)).rounded(px(2.0)).bg(palette[slot % palette.len()]))
            .child(div().text_xs().text_color(muted).child(name.clone()))
    });
    v_flex()
        .gap_1()
        // 3 px between thin bars: a chart's own rhythm, not a layout gap.
        .child(h_flex().gap(px(3.0)).items_end().children(columns))
        .child(h_flex().flex_wrap().gap_2().children(legend))
        .into_any_element()
}
