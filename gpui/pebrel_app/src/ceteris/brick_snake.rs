//! Rules of the snake (贪吃蛇) on the new tab page: the word "ceteris" is laid
//! in bricks and the snake eats them, one cell longer per brick.
//!
//! ```text
//! Napping --NAP over--> Eating --PATIENCE steps without a brick--> Homing --home, word whole--> Napping
//! ```
//!
//! It plays by itself; there is no user control. It wraps at the edges and
//! never boxes itself in: it only takes a step after which it can still reach
//! its own tail, and circles behind the tail until a brick is safe. Time is
//! counted in steps: the view waits [`Game::interval`], then calls
//! [`Game::step`].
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
/// How long it sleeps between two meals.
const NAP: Duration = Duration::from_secs(8);
/// Steps without a brick after which it gives up and goes home.
const PATIENCE: usize = 150;
/// Bricks laid back per step on the way home.
const LAID_BACK: usize = 3;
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

    pub(crate) fn delta(self) -> Cell {
        match self {
            Self::Up => (0, -1),
            Self::Down => (0, 1),
            Self::Left => (-1, 0),
            Self::Right => (1, 0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    Napping,
    Eating,
    Homing,
}

pub(crate) struct Game {
    phase: Phase,
    /// Head first.
    snake: VecDeque<Cell>,
    direction: Direction,
    word: Vec<Cell>,
    bricks: Vec<bool>,
    /// In the order they were eaten, so they can be laid back in reverse.
    eaten: Vec<Cell>,
    /// Steps since the last brick.
    hungry: usize,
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
            phase: Phase::Napping,
            snake: VecDeque::new(),
            direction: Direction::Right,
            word,
            bricks: Vec::new(),
            eaten: Vec::new(),
            hungry: 0,
        };
        game.reset();
        game
    }

    /// The sleeping snake under the whole word.
    fn reset(&mut self) {
        self.phase = Phase::Napping;
        self.snake =
            (0..START_LEN as i16).map(|back| (START_HEAD.0 - back, START_HEAD.1)).collect();
        self.direction = Direction::Right;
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

    /// Starts a meal without waiting for the nap to end.
    pub(crate) fn wake(&mut self) {
        self.phase = Phase::Eating;
        self.hungry = 0;
    }

    /// Time until the next step.
    pub(crate) fn interval(&self) -> Duration {
        match self.phase {
            Phase::Napping => NAP,
            Phase::Eating => Duration::from_millis(80),
            Phase::Homing => Duration::from_millis(45),
        }
    }

    pub(crate) fn step(&mut self) {
        match self.phase {
            Phase::Napping => self.wake(),
            Phase::Eating => match self.way_to_eat() {
                Some(way) if self.hungry < PATIENCE => {
                    let before = self.eaten.len();
                    self.advance(way);
                    self.hungry = if self.eaten.len() > before { 0 } else { self.hungry + 1 };
                },
                _ => self.phase = Phase::Homing,
            },
            Phase::Homing => self.step_home(),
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
                self.reset();
            }
            return;
        }
        // Boxed in by its own body: it waits, since the body gets shorter.
        if let Some((way, _)) = way_to(&self.snake, self.direction, |cell| cell == START_HEAD) {
            self.advance(way);
        }
    }

    /// Moves the head one cell along a way [`way_to`] found free. A
    /// brick there is eaten only during a meal, and lengthens the snake.
    fn advance(&mut self, way: Direction) {
        self.direction = way;
        let next = neighbour(self.snake[0], way);
        self.snake.push_front(next);
        if self.phase == Phase::Eating && std::mem::take(&mut self.bricks[index(next)]) {
            self.eaten.push(next);
        } else {
            self.snake.pop_back();
        }
    }

    /// Towards the nearest brick when that is safe, else the safe step that
    /// is farthest from the tail, which leaves the most room.
    fn way_to_eat(&self) -> Option<Direction> {
        let brick = way_to(&self.snake, self.direction, |cell| self.bricks[index(cell)]);
        if let Some((way, _)) = brick
            && self.tail_distance_after(way).is_some()
        {
            return Some(way);
        }
        Direction::ALL
            .into_iter()
            .filter_map(|way| Some((self.tail_distance_after(way)?, way)))
            .max_by_key(|(distance, _)| *distance)
            .map(|(_, way)| way)
    }

    /// Steps from the head to the tail tip once it has moved along `way`;
    /// `None` when that step hits the body or cuts the head off.
    fn tail_distance_after(&self, way: Direction) -> Option<usize> {
        let next = neighbour(self.snake[0], way);
        if self.snake.iter().take(self.snake.len() - 1).any(|&cell| cell == next) {
            return None;
        }
        let mut moved = self.snake.clone();
        moved.push_front(next);
        if !self.bricks[index(next)] {
            moved.pop_back();
        }
        let tail = moved[moved.len() - 1];
        way_to(&moved, way, |cell| cell == tail).map(|(_, distance)| distance)
    }
}

/// First move and length of a shortest path around the body to the nearest
/// goal. The tail tip moves away in the same step, so its cell counts as free.
fn way_to(
    snake: &VecDeque<Cell>,
    direction: Direction,
    goal: impl Fn(Cell) -> bool,
) -> Option<(Direction, usize)> {
    let mut seen = vec![false; CELLS];
    for &cell in snake.iter().take(snake.len() - 1) {
        seen[index(cell)] = true;
    }
    let mut open: VecDeque<(Cell, Direction, usize)> = VecDeque::new();
    // Straight on first, so ties do not make the snake zigzag.
    let first = std::iter::once(direction)
        .chain(Direction::ALL.into_iter().filter(|way| *way != direction));
    for way in first {
        let cell = neighbour(snake[0], way);
        if !std::mem::replace(&mut seen[index(cell)], true) {
            open.push_back((cell, way, 1));
        }
    }
    while let Some((cell, way, distance)) = open.pop_front() {
        if goal(cell) {
            return Some((way, distance));
        }
        for next in Direction::ALL.map(|to| neighbour(cell, to)) {
            if !std::mem::replace(&mut seen[index(next)], true) {
                open.push_back((next, way, distance + 1));
            }
        }
    }
    None
}

#[cfg(test)]
#[path = "brick_snake_tests.rs"]
mod tests;
