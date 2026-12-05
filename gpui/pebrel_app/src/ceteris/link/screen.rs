//! A pane's current state as VT bytes, so a client that attaches (or lost too
//! much output while away) can rebuild the screen in a fresh terminal.
//!
//! The bytes reset the terminal, print the recent history and the screen row
//! by row with their colours and attributes, put the cursor back, and switch
//! on the input modes the program asked for (bracketed paste, mouse, focus,
//! application keys, Kitty and win32 input). The modes matter as much as the
//! text: the client encodes keys and mouse reports from its own copy of them.
//!
//! Known gap: in the alternate screen only that screen is sent. The primary
//! screen behind it is private to `Term`, so after the program leaves the
//! alternate screen the client shows an empty primary screen.
//!
//! Do not read the terminal anywhere else for Link; `capture` takes the lock
//! once and reads the output offset under it (see `panes.rs`).

use std::io::Write as _;

use pebrel_terminal::Term;
use pebrel_terminal::event::EventListener;
use pebrel_terminal::grid::Dimensions as _;
use pebrel_terminal::index::{Column, Line};
use pebrel_terminal::sync::FairMutex;
use pebrel_terminal::term::TermMode;
use pebrel_terminal::term::cell::{Cell, Flags};
use pebrel_terminal::vte::ansi::{Color, NamedColor};

/// History rows sent with a screen, on top of the visible rows.
pub(crate) const HISTORY_ROWS: usize = 2_000;

/// The rendered screen and the output offset it matches.
#[derive(Debug)]
pub(crate) struct Capture {
    pub bytes: Vec<u8>,
    pub cols: u16,
    pub rows: u16,
    /// Output offset of the pane when the terminal was read.
    pub seq: u64,
}

/// A pane's terminal as the Link host needs it, independent of the event
/// listener type the application uses.
pub(crate) trait PaneTerm: Send + Sync {
    /// Locks the terminal, renders it, and reads `offset` while still holding
    /// the lock, so no output can fall between the two.
    fn capture(&self, offset: &dyn Fn() -> u64) -> Capture;
    /// Columns and rows of the terminal now.
    fn size(&self) -> (u16, u16);
}

impl<L: EventListener + Send> PaneTerm for FairMutex<Term<L>> {
    fn capture(&self, offset: &dyn Fn() -> u64) -> Capture {
        let term = self.lock();
        let bytes = render(&term, HISTORY_ROWS);
        let (cols, rows) = dims(&term);
        Capture { bytes, cols, rows, seq: offset() }
    }

    fn size(&self) -> (u16, u16) {
        dims(&self.lock())
    }
}

fn dims<L>(term: &Term<L>) -> (u16, u16) {
    let grid = term.grid();
    (
        u16::try_from(grid.columns()).unwrap_or(u16::MAX),
        u16::try_from(grid.screen_lines()).unwrap_or(u16::MAX),
    )
}

/// The SGR parameters that draw `cell`, starting from a reset.
fn sgr(cell: &Cell) -> String {
    let mut params = vec!["0".to_owned()];
    let flags = cell.flags;
    for (flag, code) in [
        (Flags::BOLD, "1"),
        (Flags::DIM, "2"),
        (Flags::ITALIC, "3"),
        (Flags::INVERSE, "7"),
        (Flags::HIDDEN, "8"),
        (Flags::STRIKEOUT, "9"),
    ] {
        if flags.contains(flag) {
            params.push(code.into());
        }
    }
    if flags.contains(Flags::UNDERCURL) {
        params.push("4:3".into());
    } else if flags.contains(Flags::DOUBLE_UNDERLINE) {
        params.push("21".into());
    } else if flags.contains(Flags::DOTTED_UNDERLINE) {
        params.push("4:4".into());
    } else if flags.contains(Flags::DASHED_UNDERLINE) {
        params.push("4:5".into());
    } else if flags.contains(Flags::UNDERLINE) {
        params.push("4".into());
    }
    color(&mut params, cell.fg, true);
    color(&mut params, cell.bg, false);
    params.join(";")
}

fn color(params: &mut Vec<String>, color: Color, foreground: bool) {
    let (base, bright, default) = if foreground { (30, 90, "39") } else { (40, 100, "49") };
    match color {
        Color::Indexed(index) => params.push(format!("{};5;{index}", base + 8)),
        Color::Spec(rgb) => params.push(format!("{};2;{};{};{}", base + 8, rgb.r, rgb.g, rgb.b)),
        Color::Named(named) => {
            let index = named as usize;
            let dim = NamedColor::DimBlack as usize;
            if index < 8 {
                params.push((base + index).to_string());
            } else if index < 16 {
                params.push((bright + index - 8).to_string());
            } else if (dim..dim + 8).contains(&index) {
                params.push((base + index - dim).to_string());
            } else if named != NamedColor::Foreground && named != NamedColor::Background {
                // Cursor and bright/dim foreground draw as the default colour.
                params.push(default.into());
            }
        },
    }
}

/// True when a cell draws nothing a fresh terminal would not already show.
fn blank(cell: &Cell) -> bool {
    cell.c == ' '
        && cell.zerowidth().is_none()
        && cell.bg == Color::Named(NamedColor::Background)
        && !cell.flags.intersects(Flags::INVERSE | Flags::ALL_UNDERLINES | Flags::STRIKEOUT)
}

/// Renders `term` with at most `history` rows of scrollback.
pub(crate) fn render<L>(term: &Term<L>, history: usize) -> Vec<u8> {
    let grid = term.grid();
    let mode = *term.mode();
    let columns = grid.columns();
    let screen = grid.screen_lines() as i32;
    let alternate = mode.contains(TermMode::ALT_SCREEN);
    let history = if alternate { 0 } else { grid.history_size().min(history) as i32 };
    let mut out: Vec<u8> = Vec::with_capacity(((history + screen) as usize) * (columns + 8));
    // Full reset, clear the screen and the scrollback, wrap on for the replay.
    out.extend_from_slice(b"\x1bc\x1b[H\x1b[2J\x1b[3J\x1b[?7h");
    if alternate {
        out.extend_from_slice(b"\x1b[?1049h\x1b[H\x1b[2J");
    }
    let mut current = String::from("0");
    for line in -history..screen {
        let row = &grid[Line(line)];
        let wrapped = row[Column(columns - 1)].flags.contains(Flags::WRAPLINE);
        let end = if wrapped {
            columns
        } else {
            (0..columns).rev().find(|&c| !blank(&row[Column(c)])).map_or(0, |c| c + 1)
        };
        for column in 0..end {
            let cell = &row[Column(column)];
            if cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            let wanted = sgr(cell);
            if wanted != current {
                let _ = write!(out, "\x1b[{wanted}m");
                current = wanted;
            }
            let ch = if cell.c == '\t' || cell.c.is_control() { ' ' } else { cell.c };
            let mut buf = [0u8; 4];
            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            for extra in cell.zerowidth().unwrap_or_default() {
                out.extend_from_slice(extra.encode_utf8(&mut buf).as_bytes());
            }
        }
        if line + 1 < screen && !wrapped {
            if current != "0" {
                out.extend_from_slice(b"\x1b[0m");
                current = "0".into();
            }
            out.extend_from_slice(b"\r\n");
        }
    }
    out.extend_from_slice(b"\x1b[0m");
    let cursor = grid.cursor.point;
    let _ = write!(out, "\x1b[{};{}H", cursor.line.0.max(0) + 1, cursor.column.0 + 1);
    for (flag, on, off) in [
        (TermMode::LINE_WRAP, "", "\x1b[?7l"),
        (TermMode::SHOW_CURSOR, "", "\x1b[?25l"),
        (TermMode::APP_CURSOR, "\x1b[?1h", ""),
        (TermMode::APP_KEYPAD, "\x1b=", ""),
        (TermMode::ORIGIN, "\x1b[?6h", ""),
        (TermMode::INSERT, "\x1b[4h", ""),
        (TermMode::LINE_FEED_NEW_LINE, "\x1b[20h", ""),
        (TermMode::BRACKETED_PASTE, "\x1b[?2004h", ""),
        (TermMode::MOUSE_REPORT_CLICK, "\x1b[?1000h", ""),
        (TermMode::MOUSE_DRAG, "\x1b[?1002h", ""),
        (TermMode::MOUSE_MOTION, "\x1b[?1003h", ""),
        (TermMode::UTF8_MOUSE, "\x1b[?1005h", ""),
        (TermMode::SGR_MOUSE, "\x1b[?1006h", ""),
        (TermMode::FOCUS_IN_OUT, "\x1b[?1004h", ""),
        (TermMode::ALTERNATE_SCROLL, "", "\x1b[?1007l"),
        (TermMode::WIN32_INPUT_MODE, "\x1b[?9001h", ""),
    ] {
        out.extend_from_slice(if mode.contains(flag) { on } else { off }.as_bytes());
    }
    let kitty = [
        TermMode::DISAMBIGUATE_ESC_CODES,
        TermMode::REPORT_EVENT_TYPES,
        TermMode::REPORT_ALTERNATE_KEYS,
        TermMode::REPORT_ALL_KEYS_AS_ESC,
        TermMode::REPORT_ASSOCIATED_TEXT,
    ]
    .iter()
    .enumerate()
    .filter(|(_, flag)| mode.contains(**flag))
    .fold(0u8, |bits, (index, _)| bits | (1 << index));
    if kitty != 0 {
        let _ = write!(out, "\x1b[>{kitty}u");
    }
    out
}

#[cfg(test)]
mod tests;
