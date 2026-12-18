//! How long Hard takes to decide, on one thread and on several, and a check that both pick the
//! same move (the search's futures are independent, so splitting them can't change the answer).
//! `cargo run --release --example hardtime -- [positions]`
use rb_engine::ai::{self, Level, Policy};
use rb_engine::*;
use std::time::Instant;

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(40);
    let one = Policy { threads: Some(1), ..Policy::quick(Level::Hard) };
    let many = Policy { threads: None, ..Policy::quick(Level::Hard) };
    let normal = Policy::new(Level::Normal);
    let (mut t1, mut tn, mut asked, mut seed) = (0.0f64, 0.0f64, 0usize, 1u64);
    while asked < n {
        // a position from a normal game: both sides play a few turns, then Hard is asked
        let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["A", "B"], seed, None);
        seed += 1;
        let mut steps = 0;
        while g.winner.is_none() && g.turn_num < 3 + (seed % 6) as u32 && steps < 3000 {
            if !ai::ai_step_with(&mut g, [&normal, &normal]) {
                break;
            }
            steps += 1;
        }
        let Some(pi) = g.priority.filter(|_| g.winner.is_none() && g.pending.is_none()) else { continue };
        let t = Instant::now();
        let a = ai::ai_act_with(&g, pi, &one);
        t1 += t.elapsed().as_secs_f64();
        let t = Instant::now();
        let b = ai::ai_act_with(&g, pi, &many);
        tn += t.elapsed().as_secs_f64();
        assert_eq!(format!("{a:?}"), format!("{b:?}"), "seed {}: the same move on any number of threads", seed - 1);
        asked += 1;
    }
    let cores = std::thread::available_parallelism().map_or(1, |c| c.get());
    println!(
        "{asked} decisions: one thread {:.0} ms each, {} threads {:.0} ms each ({:.1}x), same moves",
        t1 / asked as f64 * 1000.0,
        cores.min(4),
        tn / asked as f64 * 1000.0,
        t1 / tn.max(1e-9)
    );
}
