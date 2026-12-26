//! Semantic prompt marks and input boundaries owned by the terminal grid.
use super::{Term, TermMode};
use crate::event::EventListener;
use crate::grid::{Dimensions, Scroll};
use crate::grid::{Grid, GridCell as _};
use crate::index::{Column, Line, Point};
use crate::term::cell::{Cell, Flags};

/// What became of the command typed at one prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptOutcome {
    /// Nothing was run from this prompt (yet, or a blank Enter).
    Waiting,
    Running,
    /// Finished; the code is `None` when the shell did not report one.
    Done(Option<i32>),
}

/// One OSC 133;A row in absolute grid lines and the result of its command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PromptMark {
    pub(super) line: usize,
    pub(super) outcome: PromptOutcome,
}

/// A command block that touches the viewport, in absolute grid lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandBlock {
    pub prompt: usize,
    /// Last row with text, cut at the bottom of the viewport.
    pub end: usize,
    pub outcome: PromptOutcome,
    /// The newest prompt of the terminal.
    pub latest: bool,
}

/// Whether a row begins a logical line, so it is no soft wrap continuation.
fn starts_line(grid: &Grid<Cell>, line: Line) -> bool {
    line <= grid.topmost_line()
        || !grid[Line(line.0 - 1)][Column(grid.columns() - 1)].flags.contains(Flags::WRAPLINE)
}

impl<T> Term<T> {
    /// The cursor row in the grid's absolute line numbering (see
    /// [`Grid::scrolled_out`]): stable across scrollback growth, so overlays
    /// (prompt marks, inline images) can anchor to it.
    pub fn nebula_cursor_abs_line(&self) -> usize {
        self.grid.scrolled_out()
            + self.grid.history_size()
            + self.grid.cursor.point.line.0.max(0) as usize
    }

    /// Record a shell prompt row (OSC 133;A) at the current cursor line.
    ///
    /// Called by the PTY reader between `parser.advance` slices, so the cursor
    /// sits exactly on the fresh prompt row. Marks only make sense on the
    /// primary screen — the alternate screen has no scrollback to jump.
    pub fn nebula_add_prompt_mark(&mut self) {
        if self.mode.contains(TermMode::ALT_SCREEN) {
            return;
        }
        let abs = self.nebula_cursor_abs_line();

        // A screen redraw (clear, resize) can re-emit a mark for the same or
        // an earlier row; drop those so the deque stays strictly increasing.
        while self.reading.prompt_marks.back().is_some_and(|m| m.line >= abs) {
            self.reading.prompt_marks.pop_back();
        }
        // Prune marks whose rows have scrolled out of history entirely.
        let floor = self.grid.scrolled_out();
        while self.reading.prompt_marks.front().is_some_and(|m| m.line < floor) {
            self.reading.prompt_marks.pop_front();
        }

        self.reading
            .prompt_marks
            .push_back(PromptMark { line: abs, outcome: PromptOutcome::Waiting });
        self.reading.prompt_active = true;
        self.reading.prompt_input = None;
    }

    /// OSC 133;C: the newest prompt's command starts.
    pub fn nebula_prompt_started(&mut self) {
        if let Some(mark) = self.reading.prompt_marks.back_mut() {
            mark.outcome = PromptOutcome::Running;
        }
    }

    /// OSC 133;D. A blank Enter reports D without C and keeps `Waiting`.
    pub fn nebula_prompt_finished(&mut self, exit_code: Option<i32>) {
        if let Some(mark) = self.reading.prompt_marks.back_mut()
            && mark.outcome == PromptOutcome::Running
        {
            mark.outcome = PromptOutcome::Done(exit_code);
        }
    }

    /// Command blocks inside `rows` rows from absolute line `top`, oldest first.
    pub fn nebula_command_blocks(&self, top: usize, rows: usize) -> Vec<CommandBlock> {
        if self.mode.contains(TermMode::ALT_SCREEN) || rows == 0 {
            return Vec::new();
        }
        let marks = &self.reading.prompt_marks;
        let live = self.grid.scrolled_out() + self.grid.history_size();
        let bottom = top + rows - 1;
        // The block that began above the viewport can still reach into it.
        let first = marks.partition_point(|mark| mark.line < top).saturating_sub(1);
        let mut blocks = Vec::new();
        for (index, mark) in marks.iter().enumerate().skip(first) {
            if mark.line > bottom {
                break;
            }
            let next = marks.get(index + 1);
            let limit = match (next, mark.outcome) {
                (Some(next), _) => next.line - 1,
                (None, PromptOutcome::Waiting) => mark.line,
                (None, _) => self.nebula_cursor_abs_line(),
            };
            let mut end = limit.min(bottom).max(mark.line);
            while end > mark.line.max(top)
                && self.grid[Line(end as i32 - live as i32)][..].iter().all(|cell| cell.is_empty())
            {
                end -= 1;
            }
            if end >= top && mark.line >= self.grid.scrolled_out() {
                let latest = next.is_none();
                blocks.push(CommandBlock { prompt: mark.line, end, outcome: mark.outcome, latest });
            }
        }
        blocks
    }

    fn primary_grid(&self) -> &Grid<Cell> {
        if self.mode.contains(TermMode::ALT_SCREEN) { &self.inactive_grid } else { &self.grid }
    }

    /// Prompt marks as a count of logical lines above the cursor, newest first.
    /// Reflow changes rows but not that count, so it survives a resize.
    pub(super) fn detach_prompt_marks(&mut self) -> Vec<(usize, PromptOutcome)> {
        let marks = std::mem::take(&mut self.reading.prompt_marks);
        let grid = self.primary_grid();
        let live = grid.scrolled_out() + grid.history_size();
        let mut line = grid.cursor.point.line;
        let mut below = 0;
        let mut detached = Vec::with_capacity(marks.len());
        for mark in marks.iter().rev() {
            let target = Line(mark.line as i32 - live as i32);
            if target < grid.topmost_line() {
                break;
            }
            if target > line {
                continue;
            }
            while line > target {
                below += usize::from(starts_line(grid, line));
                line -= 1;
            }
            detached.push((below, mark.outcome));
        }
        detached
    }

    pub(super) fn attach_prompt_marks(&mut self, detached: Vec<(usize, PromptOutcome)>) {
        let grid = self.primary_grid();
        let live = grid.scrolled_out() + grid.history_size();
        let mut line = grid.cursor.point.line;
        let mut below = 0;
        let mut marks = std::collections::VecDeque::with_capacity(detached.len());
        'marks: for (target, outcome) in detached {
            while below < target || !starts_line(grid, line) {
                below += usize::from(starts_line(grid, line));
                if line <= grid.topmost_line() {
                    break 'marks;
                }
                line -= 1;
            }
            let line = (live as i32 + line.0) as usize;
            marks.push_front(PromptMark { line, outcome });
        }
        self.reading.prompt_marks = marks;
    }

    pub fn nebula_end_prompt(&mut self) {
        self.reading.prompt_active = false;
        self.reading.prompt_input = None;
    }

    pub fn nebula_prompt_active(&self) -> bool {
        self.reading.prompt_active && !self.mode.contains(TermMode::ALT_SCREEN)
    }

    /// Capture OSC 133;B between parser slices, before input is echoed.
    pub fn nebula_mark_prompt_input(&mut self) {
        if self.nebula_prompt_active() {
            let mut line = self.nebula_cursor_abs_line();
            let mut column = self.grid.cursor.point.column;
            if self.grid.cursor.input_needs_wrap {
                line += 1;
                column = Column(0);
            }
            self.reading.prompt_input = Some((line, column));
        }
    }

    /// Resolve the boundary after scrollback growth; reflow/reset discard it.
    /// A column equal to the grid width denotes an empty pending-wrap boundary.
    pub fn nebula_prompt_input_point(&self) -> Option<Point> {
        if !self.nebula_prompt_active() {
            return None;
        }
        let (line, column) = self.reading.prompt_input?;
        if line < self.grid.scrolled_out() || column.0 >= self.columns() {
            return None;
        }
        // Until input is echoed, a full-width prompt's next insertion point is
        // still on the filled row. This also covers the bottom row, where the
        // eventual wrap will scroll the grid before displaying the input.
        if self.grid.cursor.input_needs_wrap
            && line == self.nebula_cursor_abs_line() + 1
            && column == Column(0)
        {
            return Some(Point::new(self.grid.cursor.point.line, Column(self.columns())));
        }
        let relative =
            line as i64 - self.grid.scrolled_out() as i64 - self.grid.history_size() as i64;
        let point = Point::new(Line(i32::try_from(relative).ok()?), column);
        (point.line >= self.grid.topmost_line() && point.line <= self.grid.bottommost_line())
            .then_some(point)
    }

    /// Scroll the viewport to the previous (`up`) or next shell prompt mark.
    ///
    /// Returns whether the viewport moved, so callers know to redraw.
    pub fn nebula_prompt_jump(&mut self, up: bool) -> bool
    where
        T: EventListener,
    {
        if self.mode.contains(TermMode::ALT_SCREEN) || self.reading.prompt_marks.is_empty() {
            return false;
        }

        let scrolled_out = self.grid.scrolled_out();
        let history = self.grid.history_size();
        // Absolute line currently shown at the top of the viewport.
        let top_abs = scrolled_out + history - self.grid.display_offset();

        let target = if up {
            self.reading.prompt_marks.iter().rev().find(|m| m.line < top_abs)
        } else {
            self.reading.prompt_marks.iter().find(|m| m.line > top_abs)
        };
        let Some(mark) = target.map(|mark| mark.line) else { return false };

        // Put the mark's row at the viewport top: offset = history - relative
        // row. Marks on the visible screen clamp to 0 (bottom), long-gone
        // marks clamp to the scrollback top.
        let offset = (scrolled_out + history).saturating_sub(mark).min(history);
        let delta = offset as i32 - self.grid.display_offset() as i32;
        if delta == 0 {
            return false;
        }
        self.scroll_display(Scroll::Delta(delta));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::VoidListener;
    use crate::term::Config;
    use crate::term::test::TermSize;
    use crate::vte::ansi::{Processor, StdSyncHandler};

    fn feed(term: &mut Term<VoidListener>, text: &str) {
        Processor::<StdSyncHandler>::new().advance(term, text.as_bytes());
    }

    /// Three prompts: a success with a long line, a failure, and the current one.
    fn session() -> Term<VoidListener> {
        let mut term = Term::new(Config::default(), &TermSize::new(20, 12), VoidListener);
        term.nebula_add_prompt_mark();
        feed(&mut term, "dir one\r\n");
        term.nebula_prompt_started();
        feed(&mut term, "0123456789abcdef\r\n\r\n");
        term.nebula_prompt_finished(Some(0));
        term.nebula_add_prompt_mark();
        feed(&mut term, "dir two\r\n");
        term.nebula_prompt_started();
        feed(&mut term, "bad\r\n");
        term.nebula_prompt_finished(Some(1));
        term.nebula_add_prompt_mark();
        feed(&mut term, "dir ");
        term
    }

    fn rows(term: &Term<VoidListener>) -> Vec<(usize, usize, PromptOutcome)> {
        let top = term.grid().scrolled_out();
        let all = term.nebula_command_blocks(top, term.history_size() + term.screen_lines());
        all.iter().map(|block| (block.prompt, block.end, block.outcome)).collect()
    }

    #[test]
    fn command_blocks_carry_the_result_and_skip_trailing_blank_rows() {
        use PromptOutcome::*;
        let term = session();
        assert_eq!(rows(&term), [(0, 1, Done(Some(0))), (3, 4, Done(Some(1))), (5, 5, Waiting)]);
        // A block that began above the viewport still reaches into it.
        let cut = term.nebula_command_blocks(1, 1);
        assert_eq!((cut.len(), cut[0].prompt, cut[0].end), (1, 0, 1));
    }

    #[test]
    fn a_blank_enter_is_no_result() {
        let mut term = session();
        term.nebula_prompt_finished(Some(0));
        assert_eq!(rows(&term).last().unwrap().2, PromptOutcome::Waiting);
    }

    #[test]
    fn prompt_marks_follow_their_rows_through_reflow() {
        let mut term = session();
        let before = rows(&term);
        term.resize(TermSize::new(10, 12));
        let narrow = rows(&term);
        let live = term.grid().scrolled_out() + term.history_size();
        assert_eq!(narrow.len(), 3);
        for (prompt, ..) in &narrow {
            let row = &term.grid()[Line(*prompt as i32 - live as i32)];
            assert_eq!((row[Column(0)].c, row[Column(1)].c), ('d', 'i'));
        }
        assert_eq!(narrow[1].0 - narrow[0].0, 4, "the long line now takes two rows");
        term.resize(TermSize::new(20, 12));
        assert_eq!(rows(&term), before);
    }
}
