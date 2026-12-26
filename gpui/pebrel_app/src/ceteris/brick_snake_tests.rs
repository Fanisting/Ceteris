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
    game.wake();
    game.snake = VecDeque::from([(3, 5), (2, 5), (1, 5)]);
    game.bricks = vec![false; CELLS];
    game.bricks[index((4, 5))] = true;
    game.step();
    assert_eq!((game.snake.len(), game.eaten.len(), game.snake[0]), (4, 1, (4, 5)));
    assert!(!game.bricks[index((4, 5))]);
}

#[test]
fn the_shortest_way_may_wrap_around_an_edge() {
    let mut game = Game::new();
    game.wake();
    game.snake = VecDeque::from([(FIELD_W - 1, 0), (FIELD_W - 2, 0)]);
    game.bricks = vec![false; CELLS];
    game.bricks[index((1, 0))] = true;
    game.step();
    assert_eq!(game.snake[0], (0, 0));
}

#[test]
fn every_meal_ends_with_the_word_whole_and_a_nap_then_the_next_begins() {
    let mut game = Game::new();
    for _ in 0..2 {
        game.wake();
        let (mut most, mut time) = (0, Duration::ZERO);
        while game.phase() != Phase::Napping {
            time += game.interval();
            assert!(time < Duration::from_secs(120), "a meal must end by itself");
            game.step();
            most = most.max(game.eaten.len());
            let mut body: Vec<Cell> = game.snake.iter().copied().collect();
            body.sort_unstable();
            body.dedup();
            assert_eq!(body.len(), game.snake.len(), "the snake ran into itself");
        }
        println!("ate {most} of {} in {time:?}", game.word.len());
        assert!(most > game.word.len() / 2, "only {most} bricks eaten");
        assert_eq!((bricks_left(&game), game.snake.len()), (game.word.len(), START_LEN));
        game.step();
        assert_eq!(game.phase(), Phase::Eating);
    }
}
