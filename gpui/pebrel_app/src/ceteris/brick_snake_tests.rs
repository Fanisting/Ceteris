use super::*;

fn bricks_left(game: &Game) -> usize {
    game.word().filter(|(_, there)| *there).count()
}

#[test]
fn the_word_fits_the_field_with_a_margin() {
    let cells = word();
    assert!(cells.iter().all(|&(x, y)| (2..FIELD_W - 2).contains(&x) && (2..14).contains(&y)));
    let mut unique = cells.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), cells.len());
}

#[test]
fn eating_a_brick_grows_the_snake_by_one() {
    let mut game = Game::new();
    game.play();
    game.snake = VecDeque::from([(3, 5), (2, 5), (1, 5)]);
    let target = neighbour((3, 5), Direction::Right);
    game.bricks[index(target)] = true;
    game.step();
    assert_eq!((game.snake.len(), game.score(), game.snake[0]), (4, 1, target));
    assert!(!game.bricks[index(target)]);
}

#[test]
fn edges_wrap() {
    let mut game = Game::new();
    game.play();
    game.snake = VecDeque::from([(FIELD_W - 1, 0), (FIELD_W - 2, 0)]);
    game.step();
    assert_eq!(game.snake[0], (0, 0));
    game.turn(Direction::Up);
    game.step();
    assert_eq!(game.snake[0], (0, FIELD_H - 1));
}

#[test]
fn the_body_ends_the_game_but_the_leaving_tail_does_not() {
    let square = [(1, 0), (0, 0), (0, 1), (1, 1)];
    let mut game = Game::new();
    game.play();
    game.snake = VecDeque::from(square);
    game.direction = Direction::Down;
    game.step();
    assert_eq!(game.phase(), Phase::Playing);

    game.play();
    game.snake = square.into_iter().chain([(2, 1)]).collect();
    game.direction = Direction::Down;
    game.step();
    assert_eq!((game.phase(), game.interval()), (Phase::Crashed, None));
}

#[test]
fn turns_queue_and_never_reverse() {
    let mut game = Game::new();
    game.play();
    game.turn(Direction::Left);
    assert!(game.turns.is_empty());
    game.turn(Direction::Up);
    game.turn(Direction::Down);
    game.turn(Direction::Left);
    game.turn(Direction::Up);
    assert_eq!(game.turns, [Direction::Up, Direction::Left]);
}

#[test]
fn the_last_brick_wins() {
    let mut game = Game::new();
    game.play();
    let last = neighbour(game.snake[0], Direction::Right);
    game.eaten = game.word[1..].to_vec();
    game.bricks = vec![false; CELLS];
    game.bricks[index(last)] = true;
    game.step();
    assert_eq!((game.phase(), game.interval()), (Phase::Won, None));
}

#[test]
fn pause_holds_only_a_users_game() {
    let mut game = Game::new();
    game.set_paused(true);
    assert_eq!(game.phase(), Phase::Resting);
    game.play();
    game.set_paused(true);
    let before = game.snake.clone();
    game.step();
    assert_eq!((game.interval(), &game.snake), (None, &before));
    game.set_paused(false);
    assert_eq!(game.phase(), Phase::Playing);
}

#[test]
fn the_demo_eats_then_lays_the_word_back_and_sleeps() {
    let mut game = Game::new();
    game.demo();
    let mut most = 0;
    let mut time = Duration::ZERO;
    while let Some(wait) = game.interval() {
        time += wait;
        assert!(time < Duration::from_secs(30), "the demo must end by itself");
        game.step();
        most = most.max(game.score());
    }
    assert_eq!(most, DEMO_BRICKS);
    assert_eq!(game.phase(), Phase::Resting);
    assert_eq!((bricks_left(&game), game.snake.len()), (game.word.len(), START_LEN));
}
