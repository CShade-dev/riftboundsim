use rb_engine::ai::{ai_step_with, Level, Policy};
use rb_engine::*;
fn main() {
    let meta: Vec<DeckList> = meta::entries().iter().map(|e| e.deck().playable().unwrap()).collect();
    let pol = Policy::new(Level::Normal);
    let t = std::time::Instant::now();
    let mut n = 0;
    for i in 0..20 { let a = i % meta.len(); let b = (i * 7 + 3) % meta.len(); let mut g = Game::with_decks([meta[a].clone(), meta[b].clone()], ["A", "B"], i as u64, None); let mut s = 0; while g.winner.is_none() && s < 6000 { if !ai_step_with(&mut g, [&pol, &pol]) { break; } s += 1; } n += 1; }
    println!("{n} Normal-vs-Normal meta games in {:.1}s ({:.2}s/game, 1 thread)", t.elapsed().as_secs_f64(), t.elapsed().as_secs_f64() / n as f64);
}
