use pebrel_terminal::event::VoidListener;
use pebrel_terminal::grid::Dimensions;
use pebrel_terminal::term::Config;
use pebrel_terminal::vte::ansi::Processor;

use super::*;

struct Size(usize, usize);

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.1
    }
    fn screen_lines(&self) -> usize {
        self.1
    }
    fn columns(&self) -> usize {
        self.0
    }
}

fn term(cols: usize, rows: usize, input: &[u8]) -> Term<VoidListener> {
    let mut term = Term::new(Config::default(), &Size(cols, rows), VoidListener);
    Processor::<pebrel_terminal::vte::ansi::StdSyncHandler>::new().advance(&mut term, input);
    term
}

/// Text of every row, history first, with trailing spaces cut.
fn rows<L>(term: &Term<L>) -> Vec<String> {
    let grid = term.grid();
    let history = grid.history_size() as i32;
    (-history..grid.screen_lines() as i32)
        .map(|line| {
            let row = &grid[Line(line)];
            let text: String = (0..grid.columns())
                .map(|c| &row[Column(c)])
                .filter(|cell| !cell.flags.contains(Flags::WIDE_CHAR_SPACER))
                .map(|cell| cell.c)
                .collect();
            text.trim_end().to_owned()
        })
        .collect()
}

fn replay(source: &Term<VoidListener>) -> Term<VoidListener> {
    let grid = source.grid();
    let bytes = render(source, HISTORY_ROWS);
    term(grid.columns(), grid.screen_lines(), &bytes)
}

#[test]
fn text_history_and_cursor_survive_a_replay() {
    let mut input = Vec::new();
    for n in 0..30 {
        input.extend_from_slice(format!("line {n}\r\n").as_bytes());
    }
    input.extend_from_slice(b"prompt> ab");
    let source = term(20, 5, &input);
    let target = replay(&source);
    assert_eq!(rows(&target), rows(&source));
    assert_eq!(target.grid().cursor.point, source.grid().cursor.point);
}

#[test]
fn colours_and_attributes_survive_a_replay() {
    let source = term(
        30,
        3,
        b"\x1b[1;31mred\x1b[0m \x1b[38;5;208mor\x1b[48;2;1;2;3mrgb\x1b[0m \x1b[4;7mul\x1b[0m\r\n\x1b[93mbright",
    );
    let target = replay(&source);
    for line in 0..2 {
        for column in 0..20 {
            let a = &source.grid()[Line(line)][Column(column)];
            let b = &target.grid()[Line(line)][Column(column)];
            assert_eq!((a.c, a.fg, a.bg, a.flags), (b.c, b.fg, b.bg, b.flags), "{line}:{column}");
        }
    }
}

#[test]
fn soft_wrapped_lines_stay_one_logical_line() {
    let source = term(10, 4, b"0123456789abcdefghij-tail");
    let target = replay(&source);
    assert_eq!(rows(&target), rows(&source));
    assert!(target.grid()[Line(0)][Column(9)].flags.contains(Flags::WRAPLINE));
}

#[test]
fn wide_characters_keep_their_cells() {
    let source = term(9, 3, "中文ab字\r\nx".as_bytes());
    let target = replay(&source);
    assert_eq!(rows(&target), rows(&source));
    assert_eq!(target.grid().cursor.point, source.grid().cursor.point);
}

#[test]
fn input_modes_are_switched_back_on() {
    let source = term(20, 4, b"\x1b[?2004h\x1b[?1h\x1b[?1000h\x1b[?1006h\x1b[?1004h\x1b[?25l\x1b[?9001h");
    let target = replay(&source);
    for flag in [
        TermMode::BRACKETED_PASTE,
        TermMode::APP_CURSOR,
        TermMode::MOUSE_REPORT_CLICK,
        TermMode::SGR_MOUSE,
        TermMode::FOCUS_IN_OUT,
        TermMode::WIN32_INPUT_MODE,
    ] {
        assert!(target.mode().contains(flag), "{flag:?}");
    }
    assert!(!target.mode().contains(TermMode::SHOW_CURSOR));
}

#[test]
fn the_alternate_screen_is_entered_and_drawn() {
    let source = term(20, 4, b"shell\r\n\x1b[?1049h\x1b[2;3Hfull screen app");
    let target = replay(&source);
    assert!(target.mode().contains(TermMode::ALT_SCREEN));
    assert_eq!(rows(&target), rows(&source));
    assert_eq!(target.grid().cursor.point, source.grid().cursor.point);
}

#[test]
fn a_replay_onto_a_used_terminal_starts_clean() {
    let source = term(20, 3, b"fresh");
    let mut target = term(20, 3, b"old junk\r\nmore junk\r\n\x1b[?2004h");
    Processor::<pebrel_terminal::vte::ansi::StdSyncHandler>::new()
        .advance(&mut target, &render(&source, HISTORY_ROWS));
    assert_eq!(rows(&target), rows(&source));
    assert!(!target.mode().contains(TermMode::BRACKETED_PASTE));
}

#[test]
fn capture_reads_the_offset_under_the_lock() {
    let shared = FairMutex::new(term(12, 2, b"hi"));
    let capture = PaneTerm::capture(&shared, &|| 77);
    assert_eq!((capture.cols, capture.rows, capture.seq), (12, 2, 77));
    assert!(capture.bytes.windows(2).any(|w| w == b"hi"));
}
