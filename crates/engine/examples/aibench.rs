//! How fast the AI plays, and a fingerprint of what it played: meta decks against each other on
//! fixed seeds, Hard against Hard on one search thread, then Normal against Normal. Each game prints
//! one line (level, game, steps, turn, winner, state hash); timings are on lines starting with `#`.
//! An engine change meant only to be faster must leave every fingerprint line the same:
//!
//! `cargo run --release --example aibench -- [hard games] [normal games] > after.txt`
//! `diff <(grep -v '^#' before.txt) <(grep -v '^#' after.txt)`

// the app's allocator (see crates/desktop/src/lib.rs): about twice as fast for AI games
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use rb_engine::ai::{self, Level, Policy};
use rb_engine::*;
use std::time::Instant;

fn main() {
    let arg = |i: usize, d: usize| std::env::args().nth(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let (nh, nn) = (arg(1, 4), arg(2, 60));
    let opps = rb_engine::theory::opponents();
    for (tag, level, n) in [("H", Level::Hard, nh), ("N", Level::Normal, nn)] {
        let pol = Policy { threads: Some(1), ..Policy::quick(level) };
        let t = Instant::now();
        let mut steps_all = 0usize;
        for k in 0..n {
            let (a, b) = (&opps[k % opps.len()].2, &opps[(k * 7 + 3) % opps.len()].2);
            let mut g = Game::with_decks([a.clone(), b.clone()], ["A", "B"], 1000 + k as u64, Some(k % 2));
            let mut steps = 0;
            while g.winner.is_none() && steps < 8000 {
                if !ai::ai_step_with(&mut g, [&pol, &pol]) {
                    break;
                }
                steps += 1;
            }
            steps_all += steps;
            println!("{tag} {k} steps {steps} turn {} winner {:?} hash {:016x}", g.turn_num, g.winner, g.state_hash());
        }
        let s = t.elapsed().as_secs_f64();
        println!("# {tag}: {n} games in {s:.2} s, {:.3} s a game, {steps_all} steps", s / n.max(1) as f64);
    }
}
