//! Marks in the left margin of a shell (user, 2026-12-25, look C).
//!
//! Each command has a dot beside its prompt: green when it worked, red when it
//! failed, a ring while it runs or waits for typing. A thin line ties the dot
//! to the output. The rows come from OSC 133 (`Term::nebula_command_blocks`).
//! Colours come from the theme. Do not read the grid here: the blocks are
//! captured with the frame under one terminal lock.

use super::*;
use pebrel_terminal::term::{CommandBlock, PromptOutcome};

/// Padding of the grid inside its pane; the marks are drawn in the left one.
pub(in crate::gpui_shell::terminal) const GRID_LEFT: f32 = 40.0;
/// Distance from the pane edge to the centre of a dot.
const CENTRE: f32 = 20.0;
const DOT: f32 = 9.0;
const RING: f32 = 1.5;
const LINE_GAP: f32 = 4.0;

impl TerminalElement {
    pub(super) fn paint_margin_marks(
        &self,
        blocks: &[CommandBlock],
        bounds: Bounds<Pixels>,
        line_height: Pixels,
        viewport_top: i64,
        window: &mut Window,
        cx: &App,
    ) {
        let view = self.view.read(cx);
        let agent = view
            .running_program
            .as_deref()
            .is_some_and(|name| crate::ai_agents::AgentKind::parse(name).is_some());
        let projection = view.native_results.projection.borrow();
        let theme = cx.theme();
        let x = bounds.origin.x - px(GRID_LEFT - CENTRE);
        let y = |line: usize, part: f32| {
            let row = projection.row((line as i64 - viewport_top) as f32 + part);
            bounds.origin.y + line_height * row
        };
        for block in blocks {
            // An agent fills the screen itself; its launch is no command output.
            if agent && block.outcome == PromptOutcome::Running {
                continue;
            }
            let color = match block.outcome {
                PromptOutcome::Waiting if !block.latest => continue,
                PromptOutcome::Waiting | PromptOutcome::Running | PromptOutcome::Done(None) => None,
                PromptOutcome::Done(Some(0)) => Some(theme.success),
                PromptOutcome::Done(Some(_)) => Some(theme.danger),
            };
            let centre = y(block.prompt, 0.5);
            if block.end > block.prompt {
                let top = (centre + px(DOT / 2.0 + LINE_GAP)).max(bounds.top());
                let bottom = y(block.end, 1.0).min(bounds.bottom());
                if bottom > top {
                    let line = Bounds::new(point(x - px(0.5), top), size(px(1.0), bottom - top));
                    window.paint_quad(fill(line, theme.muted_foreground.opacity(0.35)));
                }
            }
            if centre < bounds.top() || centre > bounds.bottom() {
                continue;
            }
            let dot = Bounds::new(
                point(x - px(DOT / 2.0), centre - px(DOT / 2.0)),
                size(px(DOT), px(DOT)),
            );
            window.paint_quad(gpui::quad(
                dot,
                px(DOT / 2.0),
                color.unwrap_or(gpui::transparent_black()),
                px(if color.is_some() { 0.0 } else { RING }),
                theme.muted_foreground.opacity(0.6),
                gpui::BorderStyle::Solid,
            ));
        }
    }
}
