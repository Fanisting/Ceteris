//! Silk motion of the file tree (`gpui_shell/motion.rs`): a folder's rows
//! unfold and fold up, and the highlight slides to the file chosen next.
//!
//! The rows are a `uniform_list`, whose items all have one height. So a folding
//! group shows the whole rows that fit its height of this moment as items; the
//! part of a row that is left over hangs below the last of them, and the rows
//! after the group are drawn that much lower. The tree data itself is always
//! already in its final state.

use std::path::{Path, PathBuf};
use std::time::Instant;

use gpui::{App, Pixels, UniformListScrollHandle};

use super::ROW_PITCH;
use crate::display::side_panel::FileRow;
use crate::gpui_shell::motion::{ENTER, FOLD, Glide, still};

#[derive(Default)]
pub(super) struct TreeMotion {
    fold: Option<Fold>,
    chosen: Chosen,
}

struct Fold {
    folder: PathBuf,
    /// Rows of a folder that closed, which the tree no longer has.
    gone: Vec<FileRow>,
    /// More rows than this cannot be on screen, so they do not take part.
    limit: usize,
    glide: Glide,
}

/// What item `index` of the list shows while a folder folds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Item {
    /// Row of the tree, drawn `lower` pixels below its place.
    Row { row: usize, lower: f32 },
    /// Row of the folder that is closing.
    Gone { row: usize },
}

/// The rows of a folding group at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Folding {
    folder: usize,
    /// Rows the tree has inside the folder: none while it closes.
    inside: usize,
    whole: usize,
    /// Height of the part row under the whole ones.
    pub(super) part: f32,
    pub(super) share: f32,
    closing: bool,
}

impl Folding {
    fn new(folder: usize, inside: usize, gone: usize, limit: usize, share: f32) -> Self {
        let closing = inside == 0;
        let group = if closing { gone } else { inside }.min(limit);
        let height = group as f32 * ROW_PITCH * share;
        let whole = ((height / ROW_PITCH) as usize).min(group);
        Self { folder, inside, whole, part: height - whole as f32 * ROW_PITCH, share, closing }
    }

    pub(super) fn count(&self, rows: usize) -> usize {
        rows - self.inside + self.whole
    }

    fn of_group(&self, at: usize) -> Item {
        if self.closing {
            Item::Gone { row: at }
        } else {
            Item::Row { row: self.folder + 1 + at, lower: 0.0 }
        }
    }

    pub(super) fn item(&self, index: usize) -> Item {
        if index <= self.folder {
            Item::Row { row: index, lower: 0.0 }
        } else if index <= self.folder + self.whole {
            self.of_group(index - self.folder - 1)
        } else {
            Item::Row { row: index - self.whole + self.inside, lower: self.part }
        }
    }

    /// The part row, when `index` is the item it hangs below.
    pub(super) fn part_below(&self, index: usize) -> Option<Item> {
        (index == self.folder + self.whole && self.part > 0.0).then(|| self.of_group(self.whole))
    }

    pub(super) fn in_group(&self, index: usize) -> bool {
        index > self.folder && index <= self.folder + self.whole
    }
}

/// How many rows after `folder` are inside it.
fn rows_inside(rows: &[FileRow], folder: usize) -> usize {
    rows[folder + 1..].iter().take_while(|row| row.depth > rows[folder].depth).count()
}

fn row_of(rows: &[FileRow], path: &Path) -> Option<usize> {
    rows.iter().position(|row| row.path == path)
}

/// Rows that fit the visible part of the list, counting cut ones.
fn rows_on_screen(scroll: &UniformListScrollHandle) -> usize {
    let height = f32::from(scroll.0.borrow().base_handle.bounds().size.height);
    (height / ROW_PITCH).ceil() as usize + 1
}

/// The highlight on its way to the chosen file.
#[derive(Default)]
struct Chosen {
    path: Option<PathBuf>,
    glide: Option<Glide>,
}

impl TreeMotion {
    /// The rows inside folder `at`, taken before a click that may close it.
    /// None when a refresh made the tree shorter since the row was drawn.
    pub(super) fn before_toggle(rows: &[FileRow], at: usize) -> Vec<FileRow> {
        if at >= rows.len() {
            return Vec::new();
        }
        rows[at + 1..at + 1 + rows_inside(rows, at)].to_vec()
    }

    /// Folder `path` was opened or closed by a click on its row.
    pub(super) fn toggled(
        &mut self,
        path: &Path,
        before: Vec<FileRow>,
        scroll: &UniformListScrollHandle,
        cx: &App,
    ) {
        if still(cx) {
            self.fold = None;
            return;
        }
        let now = cx.background_executor().now();
        let opened = before.is_empty();
        let target = if opened { 1.0 } else { 0.0 };
        // A second click on the way turns back from where the rows are.
        let mut glide = match self.fold.take() {
            Some(fold) if fold.folder == path => fold.glide,
            _ => Glide::at(1.0 - target, now),
        };
        glide.aim(target, FOLD, now);
        let limit = rows_on_screen(scroll);
        self.fold = Some(Fold { folder: path.to_path_buf(), gone: before, limit, glide });
    }

    pub(super) fn folding(&self, rows: &[FileRow], now: Instant) -> Option<Folding> {
        let fold = self.fold.as_ref().filter(|fold| !fold.glide.settled(now))?;
        let folder = row_of(rows, &fold.folder)?;
        let inside = rows_inside(rows, folder);
        Some(Folding::new(folder, inside, fold.gone.len(), fold.limit, fold.glide.value(now)))
    }

    pub(super) fn gone(&self, row: usize) -> Option<&FileRow> {
        self.fold.as_ref()?.gone.get(row)
    }

    /// Note which file is chosen now. Rows are searched only when it changed.
    pub(super) fn choose(
        &mut self,
        path: Option<&PathBuf>,
        rows: &[FileRow],
        scroll: &UniformListScrollHandle,
        cx: &App,
    ) {
        if self.chosen.path.as_ref() == path {
            return;
        }
        let now = cx.background_executor().now();
        let from =
            self.chosen.path.as_ref().and_then(|old| row_of(rows, old)).map(|row| row as f32);
        let from = self.chosen_row(now).or(from);
        let to = path.and_then(|path| row_of(rows, path)).map(|row| row as f32);
        self.chosen.path = path.cloned();
        self.chosen.glide = None;
        let (Some(from), Some(to)) = (from, to) else { return };
        let top = -f32::from(scroll.0.borrow().base_handle.offset().y) / ROW_PITCH;
        // From off screen it would only streak through: appear in place.
        let seen = from > top - 1.0 && from < top + rows_on_screen(scroll) as f32;
        if seen && !still(cx) {
            let mut glide = Glide::at(from, now);
            glide.aim(to, ENTER, now);
            self.chosen.glide = Some(glide);
        }
    }

    /// The row the highlight is at while it slides. Rows in motion themselves
    /// carry their own highlight.
    pub(super) fn chosen_row(&self, now: Instant) -> Option<f32> {
        let folding = self.fold.as_ref().is_some_and(|fold| !fold.glide.settled(now));
        self.chosen.glide.filter(|glide| !folding && !glide.settled(now)).map(|x| x.value(now))
    }

    pub(super) fn moving(&self, now: Instant) -> bool {
        self.fold.as_ref().is_some_and(|fold| !fold.glide.settled(now))
            || self.chosen_row(now).is_some()
    }
}

/// Top of the highlight in the visible list, for a row position.
pub(super) fn wash_top(row: f32, scroll: &UniformListScrollHandle) -> Pixels {
    let inset = (ROW_PITCH - super::ROW_WASH_H) / 2.0;
    gpui::px(row * ROW_PITCH + inset) + scroll.0.borrow().base_handle.offset().y
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(row: usize, lower: f32) -> Item {
        Item::Row { row, lower }
    }

    #[test]
    fn an_opening_folder_shows_whole_rows_and_one_part_row() {
        // a, b (4 rows inside), c: seven rows, b half open.
        let half = Folding::new(1, 4, 0, 50, 0.625);
        assert_eq!(half.count(7), 5);
        assert_eq!(half.part, ROW_PITCH * 0.5);
        let items: Vec<_> = (0..5).map(|index| half.item(index)).collect();
        assert_eq!(items, [row(0, 0.0), row(1, 0.0), row(2, 0.0), row(3, 0.0), row(6, half.part)]);
        assert_eq!(half.part_below(3), Some(row(4, 0.0)));
        assert_eq!(half.part_below(2), None);
        assert!(half.in_group(3) && !half.in_group(4));
    }

    #[test]
    fn a_closing_folder_draws_the_rows_the_tree_no_longer_has() {
        let half = Folding::new(1, 0, 4, 50, 0.5);
        assert_eq!(half.count(3), 5);
        assert_eq!(half.item(2), Item::Gone { row: 0 });
        assert_eq!(half.item(4), row(2, 0.0));
        assert_eq!(half.part_below(3), None, "no part row at a whole number of rows");
    }

    #[test]
    fn both_ends_are_the_tree_at_rest_and_long_folders_stop_at_the_screen() {
        let start = Folding::new(0, 3, 0, 50, 0.0);
        assert_eq!((start.count(5), start.item(1)), (2, row(4, 0.0)));
        let end = Folding::new(0, 3, 0, 50, 1.0);
        assert_eq!((end.count(5), end.item(4)), (5, row(4, 0.0)));
        assert_eq!(Folding::new(0, 1000, 0, 20, 1.0).count(1001), 21);
    }
}
