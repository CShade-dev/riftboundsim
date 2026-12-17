//! How long a theorycraft game takes with each pairing of AI levels (one thread).
use rb_engine::ai::{ai_step_with, Level, Policy};
use rb_engine::game::Game;
use std::time::Instant;
fn main() {
    let opps = rb_engine::theory::opponents();
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(10);
    for (a, b) in [(Level::Normal, Level::Normal), (Level::Normal, Level::Hard), (Level::Hard, Level::Hard)] {
        let (pa, pb) = (Policy::quick(a), Policy::quick(b));
        let t = Instant::now();
        let mut wins = 0.0;
        for k in 0..n {
            let me = &opps[(k * 7) % opps.len()].2;
            let opp = &opps[(k * 3 + 1) % opps.len()].2;
            let mut g = Game::with_decks([me.clone(), opp.clone()], ["Theory", "Meta"], 100 + k as u64, Some((k % 2) as usize));
            let mut steps = 0;
            while g.winner.is_none() && steps < 8000 { if !ai_step_with(&mut g, [&pa, &pb]) { break; } steps += 1; }
            wins += match g.winner { Some(0) => 1.0, Some(_) => 0.0, None => 0.5 };
        }
        println!("{} vs {}: {:.2} s per game, theory side won {:.0}%", a.name(), b.name(), t.elapsed().as_secs_f32() / n as f32, 100.0 * wins / n as f32);
    }
}
