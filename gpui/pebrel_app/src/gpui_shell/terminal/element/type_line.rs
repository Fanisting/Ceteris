//! The pinned typing line of a Claude Code pane (user, 2026-12-25).
//!
//! Claude Code draws its input box as ordinary output at the end of the main
//! screen, so reading back through the history scrolled it out of the pane.
//! While the pane is scrolled back, [`TerminalView::ceteris_type_line`] draws
//! the live box (with the status lines below it) over the rows it occupies at
//! the bottom. It is the same rows at the same place, so the box does not move
//! while the text above it scrolls. A click on it returns to the bottom; the
//! wheel passes through to the terminal.
//!
//! A full screen Claude Code (alternate screen) keeps its box itself.
//! Do not change the grid or the scroll position while drawing.

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Styled as _, div,
};
use pebrel_terminal::index::{Column, Line};

use super::margin_marks::GRID_LEFT;
use super::*;

/// Padding of the terminal grid inside its pane (`TerminalView::render`).
const GRID_TOP: f32 = 8.0;
/// Shortest run of `─` that counts as an edge of the input box.
const EDGE_MIN: usize = 8;

/// Rows of the input box and all that is below it, given the live screen.
///
/// The box is a prompt row between two horizontal rules. The upper rule may
/// carry a session name, so a rule only has to start with a run of `─`. At
/// most half the screen, counted from the bottom: a long draft must not hide
/// the history being read.
fn type_rows(screen: &[String]) -> Option<std::ops::Range<usize>> {
    let end = screen.iter().rposition(|row| !row.trim().is_empty())? + 1;
    let edge =
        |row: &String| row.trim_start().chars().take_while(|c| *c == '─').count() >= EDGE_MIN;
    let edges: Vec<usize> = (0..end).filter(|row| edge(&screen[*row])).collect();
    let top = edges.windows(2).rev().map(|pair| (pair[0], pair[1])).find(|(top, bottom)| {
        bottom - top > 1 && screen[top + 1].trim_start().starts_with(['❯', '>', '!', '#'])
    })?;
    Some(top.0.max(end.saturating_sub(screen.len() / 2))..end)
}

fn screen_text<T>(term: &pebrel_terminal::Term<T>) -> Vec<String> {
    (0..term.screen_lines())
        .map(|row| {
            let line = &term.grid()[Line(row as i32)];
            (0..term.columns()).map(|col| line[Column(col)].c).collect()
        })
        .collect()
}

/// First row of the live input box, counted from the top of the screen.
pub(in crate::gpui_shell::terminal) fn type_box_start<T>(
    term: &pebrel_terminal::Term<T>,
) -> Option<usize> {
    type_rows(&screen_text(term)).map(|rows| rows.start)
}

impl TerminalView {
    pub(in crate::gpui_shell::terminal) fn ceteris_type_line(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let agent = crate::ai_agents::AgentKind::parse(self.running_program.as_deref()?);
        if agent != Some(crate::ai_agents::AgentKind::Claude) || self.scroll_state().0 == 0 {
            return None;
        }
        let (snap, first) = {
            let term = self.session.as_ref()?.term.lock();
            if term.mode().intersects(TermMode::ALT_SCREEN | TermMode::VI) {
                return None;
            }
            let (rows, cols) = (term.screen_lines(), term.columns());
            let live = type_rows(&screen_text(&term))?;
            let config = SnapshotConfig { rows: live.len() as u16, cols: cols as u16 };
            // The live box is pinned to the last row (`native_results::viewport`).
            (RenderSnapshot::capture_from(&term, &config, Line(live.start as i32)), rows - live.len())
        };
        let view = cx.entity();
        let (cell, line_height) = (self.cell_width, self.line_height);
        let grid = gpui::canvas(
            |_, _, _| {},
            move |bounds, _, window, cx| {
                TerminalElement::new(view).paint_type_line(
                    snap,
                    bounds.origin,
                    cell,
                    line_height,
                    window,
                    cx,
                );
            },
        );
        Some(
            div()
                .id("ceteris-type-line")
                .debug_selector(|| "ceteris-type-line".to_owned())
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .top(px(GRID_TOP) + line_height * first as f32)
                .pl(px(GRID_LEFT))
                .bg(self.palette.background)
                .cursor_text()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|view, _, window, cx| {
                        cx.stop_propagation();
                        window.focus(&view.focus_handle, cx);
                        let (offset, _) = view.scroll_state();
                        view.scroll_to_offset(0, offset);
                        cx.notify();
                    }),
                )
                .child(grid.size_full())
                .into_any_element(),
        )
    }
}

impl TerminalElement {
    /// Cells of `snap` with its first row at `origin`: backgrounds, box
    /// drawing and text, in the grid's own colours and fonts.
    fn paint_type_line(
        &self,
        mut snap: RenderSnapshot,
        origin: gpui::Point<Pixels>,
        cell_width: Pixels,
        line_height: Pixels,
        window: &mut Window,
        cx: &mut App,
    ) {
        let theme = self.view.read(cx).palette.clone();
        let overrides = snap.color_overrides;
        self.resolve_app_colors(&mut snap, &mut Default::default(), &theme, &overrides, cx);
        let font_size = self.view.read(cx).font_size;
        let fonts = grid_fonts::GridFonts::of(self.view.read(cx), cx);
        let scale = window.scale_factor();
        let at = |row: u16, col: u16| {
            point(origin.x + cell_width * f32::from(col), origin.y + line_height * f32::from(row))
        };
        for run in &snap.bg_runs {
            window.paint_quad(fill(
                Bounds::new(
                    at(run.row, run.start),
                    size(cell_width * f32::from(run.end - run.start), line_height),
                ),
                theme.resolve_styled(run.color, &overrides, false, run.dim),
            ));
        }
        for glyph in &snap.box_glyphs {
            let span = if glyph.wide { 2.0 } else { 1.0 };
            let Some(prims) = boxdraw::primitives(
                glyph.ch,
                cell_width.as_f32() * span,
                line_height.as_f32(),
                scale,
            ) else {
                continue;
            };
            let place = at(glyph.row, glyph.col);
            paint_box_glyph(
                window,
                &prims,
                point(snap_to_device(place.x, scale), snap_to_device(place.y, scale)),
                theme.resolve_styled(glyph.fg, &overrides, glyph.bold, glyph.dim),
            );
        }
        for segment in &snap.segments {
            for cell in &segment.cells {
                let color: Hsla =
                    theme.resolve_styled(cell.fg, &overrides, cell.bold, cell.dim).into();
                let run = TextRun {
                    len: cell.text.len(),
                    font: fonts.pick(
                        cell.bold,
                        cell.italic,
                        segment.wide,
                        cell.text.chars().next().is_some_and(private_use),
                    ),
                    color,
                    background_color: None,
                    underline: cell.underline.then(|| UnderlineStyle {
                        thickness: px(1.0),
                        color: Some(color),
                        wavy: false,
                    }),
                    strikethrough: cell.strikethrough.then(|| gpui::StrikethroughStyle {
                        thickness: px(1.0),
                        color: Some(color),
                    }),
                };
                let shaped = cell_fit::shape_cell(
                    window.text_system(),
                    &cell.text,
                    font_size,
                    &run,
                    cell_width,
                );
                let _ = shaped.paint(
                    at(segment.row, cell.col),
                    line_height,
                    gpui::TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::type_rows;

    fn screen(rows: &[&str]) -> Vec<String> {
        rows.iter().map(|row| row.to_string()).collect()
    }

    const EDGE: &str = "────────────────";

    #[test]
    fn the_box_starts_at_its_upper_rule_and_takes_the_status_lines() {
        let rows = ["a", "b", "c", "d", "e", EDGE, "❯\u{a0}hi", EDGE, "  status", ""];
        assert_eq!(type_rows(&screen(&rows)), Some(5..9));
        let named = ["a", "b", "c", "d", "─────────── name ──", "> hi", "  more", EDGE];
        assert_eq!(type_rows(&screen(&named)), Some(4..8));
    }

    #[test]
    fn a_screen_without_an_input_box_pins_nothing() {
        assert_eq!(type_rows(&screen(&[])), None);
        assert_eq!(type_rows(&screen(&["", ""])), None);
        assert_eq!(type_rows(&screen(&["a", EDGE, "b"])), None);
        assert_eq!(type_rows(&screen(&[EDGE, "a table", EDGE, "text"])), None);
        assert_eq!(type_rows(&screen(&["Do you want to proceed?", "❯ 1. Yes", "2. No"])), None);
    }

    #[test]
    fn a_long_draft_takes_at_most_half_the_screen() {
        let mut rows = vec!["a", EDGE, "❯ one"];
        rows.extend(["two"; 6]);
        rows.push(EDGE);
        assert_eq!(type_rows(&screen(&rows)), Some(5..10));
    }
}
