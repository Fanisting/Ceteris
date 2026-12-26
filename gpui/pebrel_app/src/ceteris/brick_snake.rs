//! Rules of the snake (贪吃蛇) on the new tab page: the word "ceteris" is laid
//! in bricks and the snake eats them, one cell longer per brick.
//!
//! ```text
//! Resting --demo()--> Demo --DEMO_BRICKS eaten or boxed in--> Homing --home, word whole--> Resting
//!    any --play()--> Playing --hits itself--> Crashed    Playing --last brick--> Won
//!                    Playing <--set_paused()--> Paused
//! ```
//!
//! The snake wraps at the edges, so only its own body ends a game. Time is
//! counted in steps: the view asks [`Game::interval`] how long to wait and
//! calls [`Game::step`]. No interval means nothing moves and nothing redraws.
//!
//! Do not put GPUI types or clocks here; drawing and timers live in
//! `gpui_shell/ceteris/brick_snake.rs`.

use std::collections::VecDeque;
use std::time::Duration;

/// Field size in cells: the word with a margin the snake can turn in.
pub(crate) const FIELD_W: i16 = 60;
pub(crate) const FIELD_H: i16 = 16;
const CELLS: usize = FIELD_W as usize * FIELD_H as usize;
const WORD_TOP: i16 = 2;
const START_LEN: usize = 6;
const START_HEAD: Cell = (9, 15);
/// Bricks the snake eats on its own before it goes back to sleep.
const DEMO_BRICKS: usize = 48;
/// Bricks laid back per step on the way home.
const LAID_BACK: usize = 3;
/// Turns remembered ahead, so a quick "up, left" is not lost between steps.
const TURNS: usize = 2;

/// Half size letters, `#` is two by two bricks. Same shapes for the row count:
/// six rows, the first only for the "t" and the dot of the "i".
const LETTERS: [[&str; 6]; 7] = [
    ["....", "####", "#...", "#...", "#...", "####"],
    ["....", "####", "#..#", "####", "#...", "####"],
    ["#..", "###", "#..", "#..", "#..", "###"],
    ["....", "####", "#..#", "####", "#...", "####"],
    ["....", "####", "#..#", "#...", "#...", "#..."],
    ["#", ".", "#", "#", "#", "#"],
    ["....", "####", "#...", "####", "...#", "####"],
];

/// Column and row in the field.
pub(crate) type Cell = (i16, i16);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    Up,
    Down,
    Left,
    Right,
}

impl Direction {
    const ALL: [Self; 4] = [Self::Right, Self::Up, Self::Left, Self::Down];

    /// The arrow keys and WASD.
    pub(crate) fn from_key(key: &str) -> Option<Self> {
        match key {
            "up" | "w" => Some(Self::Up),
            "down" | "s" => Some(Self::Down),
            "left" | "a" => Some(Self::Left),
            "right" | "d" => Some(Self::Right),
            _ => None,
        }
    }

    pub(crate) fn delta(self) -> Cell {
        match self {
            Self::Up => (0, -1),
            Self::Down => (0, 1),
            Self::Left => (-1, 0),
            Self::Right => (1, 0),
        }
    }

    fn opposite(self) -> Self {
        match self {
            Self::Up => Self::Down,
            Self::Down => Self::Up,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    Resting,
    Demo,
    Homing,
    Playing,
    Paused,
    Crashed,
    Won,
}

pub(crate) struct Game {
    phase: Phase,
    /// Head first.
    snake: VecDeque<Cell>,
    direction: Direction,
    turns: VecDeque<Direction>,
    word: Vec<Cell>,
    bricks: Vec<bool>,
    /// In the order they were eaten, so they can be laid back in reverse.
    eaten: Vec<Cell>,
}

fn index((x, y): Cell) -> usize {
    y as usize * FIELD_W as usize + x as usize
}

fn neighbour((x, y): Cell, direction: Direction) -> Cell {
    let (dx, dy) = direction.delta();
    ((x + dx).rem_euclid(FIELD_W), (y + dy).rem_euclid(FIELD_H))
}

/// Cells of the word, centred across the field.
fn word() -> Vec<Cell> {
    let width: usize = LETTERS.iter().map(|letter| letter[0].len() * 2 + 1).sum::<usize>() - 1;
    let mut left = (FIELD_W - width as i16) / 2;
    let mut cells = Vec::new();
    for letter in LETTERS {
        for (row, line) in letter.iter().enumerate() {
            for (column, _) in line.bytes().enumerate().filter(|(_, mark)| *mark == b'#') {
                let (x, y) = (left + column as i16 * 2, WORD_TOP + row as i16 * 2);
                cells.extend([(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)]);
            }
        }
        left += letter[0].len() as i16 * 2 + 1;
    }
    cells
}

impl Game {
    pub(crate) fn new() -> Self {
        let word = word();
        let mut game = Self {
            phase: Phase::Resting,
            snake: VecDeque::new(),
            direction: Direction::Right,
            turns: VecDeque::new(),
            word,
            bricks: Vec::new(),
            eaten: Vec::new(),
        };
        game.reset(Phase::Resting);
        game
    }

    fn reset(&mut self, phase: Phase) {
        self.phase = phase;
        self.snake =
            (0..START_LEN as i16).map(|back| (START_HEAD.0 - back, START_HEAD.1)).collect();
        self.direction = Direction::Right;
        self.turns.clear();
        self.eaten.clear();
        self.bricks = vec![false; CELLS];
        for &cell in &self.word {
            self.bricks[index(cell)] = true;
        }
    }

    pub(crate) fn phase(&self) -> Phase {
        self.phase
    }

    pub(crate) fn snake(&self) -> &VecDeque<Cell> {
        &self.snake
    }

    pub(crate) fn direction(&self) -> Direction {
        self.direction
    }

    /// Every cell of the word, with whether its brick is still there.
    pub(crate) fn word(&self) -> impl Iterator<Item = (Cell, bool)> + '_ {
        self.word.iter().map(|&cell| (cell, self.bricks[index(cell)]))
    }

    pub(crate) fn score(&self) -> usize {
        self.eaten.len()
    }

    /// The snake plays by itself for a while.
    pub(crate) fn demo(&mut self) {
        self.reset(Phase::Demo);
    }

    /// A new game for the user.
    pub(crate) fn play(&mut self) {
        self.reset(Phase::Playing);
    }

    /// Back to the sleeping snake and the whole word, at once.
    pub(crate) fn rest(&mut self) {
        self.reset(Phase::Resting);
    }

    /// Pauses or resumes a user's game; other phases stay as they are.
    pub(crate) fn set_paused(&mut self, paused: bool) {
        self.phase = match (self.phase, paused) {
            (Phase::Playing, true) => Phase::Paused,
            (Phase::Paused, false) => Phase::Playing,
            (phase, _) => phase,
        };
    }

    /// Queues a turn. A turn back into the neck, or the same way, is ignored.
    pub(crate) fn turn(&mut self, to: Direction) {
        let last = self.turns.back().copied().unwrap_or(self.direction);
        if self.turns.len() < TURNS && to != last && to != last.opposite() {
            self.turns.push_back(to);
        }
    }

    /// Time until the next step, or `None` while nothing moves. A user's game
    /// speeds up from 110 to 65 ms over the first 90 bricks.
    pub(crate) fn interval(&self) -> Option<Duration> {
        match self.phase {
            Phase::Demo => Some(Duration::from_millis(80)),
            Phase::Homing => Some(Duration::from_millis(45)),
            Phase::Playing => Some(Duration::from_millis(110 - (self.score() as u64 / 2).min(45))),
            Phase::Resting | Phase::Paused | Phase::Crashed | Phase::Won => None,
        }
    }

    pub(crate) fn step(&mut self) {
        match self.phase {
            Phase::Playing => {
                if let Some(turn) = self.turns.pop_front() {
                    self.direction = turn;
                }
                if !self.advance(true) {
                    self.phase = Phase::Crashed;
                } else if self.eaten.len() == self.word.len() {
                    self.phase = Phase::Won;
                }
            },
            Phase::Demo => {
                let way = self.way_to(|game, cell| game.bricks[index(cell)]);
                match way {
                    Some(way) if self.eaten.len() < DEMO_BRICKS => {
                        self.direction = way;
                        self.advance(true);
                    },
                    _ => self.phase = Phase::Homing,
                }
            },
            Phase::Homing => self.step_home(),
            Phase::Resting | Phase::Paused | Phase::Crashed | Phase::Won => {},
        }
    }

    /// One step towards the start, laying bricks back and getting shorter.
    fn step_home(&mut self) {
        for _ in 0..LAID_BACK {
            if let Some(cell) = self.eaten.pop() {
                self.bricks[index(cell)] = true;
            }
            if self.snake.len() > START_LEN {
                self.snake.pop_back();
            }
        }
        if self.snake[0] == START_HEAD {
            if self.eaten.is_empty() {
                self.rest();
            }
            return;
        }
        // Boxed in by its own body: it waits, since the body gets shorter.
        if let Some(way) = self.way_to(|_, cell| cell == START_HEAD) {
            self.direction = way;
            self.advance(false);
        }
    }

    /// Moves the head one cell; false when it would hit the body. The tail
    /// tip moves away in the same step, so its cell is free unless a brick is
    /// eaten there, which cannot happen: the body never covers a brick in play.
    fn advance(&mut self, eat: bool) -> bool {
        let next = neighbour(self.snake[0], self.direction);
        if self.snake.iter().take(self.snake.len() - 1).any(|&cell| cell == next) {
            return false;
        }
        self.snake.push_front(next);
        if eat && std::mem::take(&mut self.bricks[index(next)]) {
            self.eaten.push(next);
        } else {
            self.snake.pop_back();
        }
        true
    }

    /// First move of a shortest path around the body to the nearest goal.
    fn way_to(&self, goal: impl Fn(&Self, Cell) -> bool) -> Option<Direction> {
        let mut seen = vec![false; CELLS];
        for &cell in self.snake.iter().take(self.snake.len() - 1) {
            seen[index(cell)] = true;
        }
        let mut open: VecDeque<(Cell, Direction)> = VecDeque::new();
        // Straight on first, so ties do not make the snake zigzag.
        let first = std::iter::once(self.direction)
            .chain(Direction::ALL.into_iter().filter(|way| *way != self.direction));
        for way in first {
            let cell = neighbour(self.snake[0], way);
            if !std::mem::replace(&mut seen[index(cell)], true) {
                open.push_back((cell, way));
            }
        }
        while let Some((cell, way)) = open.pop_front() {
            if goal(self, cell) {
                return Some(way);
            }
            for next in Direction::ALL.map(|to| neighbour(cell, to)) {
                if !std::mem::replace(&mut seen[index(next)], true) {
                    open.push_back((next, way));
                }
            }
        }
        None
    }
}

#[cfg(test)]
#[path = "brick_snake_tests.rs"]
mod tests;
