//! Speed test every meta deck (or one, by legend name) against the do-nothing opponent.
//! `cargo run --release --example goldfish -- [games] [legend-filter] [level 0/1/2]`

// the app's allocator (see crates/desktop/src/lib.rs): about twice as fast for AI games
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use rb_engine::ai::Level;
use rb_engine::goldfish::*;
use rb_engine::*;
use std::sync::atomic::{AtomicBool, AtomicU32};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n: usize = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(100);
    let f = a.get(2).cloned().unwrap_or_default().to_lowercase();
    let lv = match a.get(3).map(|s| s.as_str()) {
        Some("0") => Level::Easy,
        Some("2") => Level::Hard,
        _ => Level::Normal,
    };
    let threads = std::thread::available_parallelism().map_or(2, |x| x.get());
    let t = std::time::Instant::now();
    let mut lists: Vec<DeckList> = meta::entries().iter().map(|e| e.deck().playable().unwrap()).collect();
    lists.push(DeckId::Jinx.list());
    lists.push(DeckId::Viktor.list());
    for d in lists.iter().filter(|d| f.is_empty() || d.name.to_lowercase().contains(&f)) {
        let r = speed_test(d, n, 1, lv, threads, &AtomicBool::new(false), &AtomicU32::new(0));
        let h = r.histogram();
        let hs: Vec<String> = h[..12].iter().map(|x| x.to_string()).collect();
        let c: Vec<String> = (1..=6).map(|t| format!("{:.1}", r.points_after(t))).collect();
        println!(
            "{:<44} {}  pts {}  dead {:.0}% plays/t {:.1} unused/t {:.1} not won {} stalled {}  [{}]",
            d.name.chars().take(44).collect::<String>(),
            r.summary(),
            c.join("/"),
            r.dead_rate() * 100.0,
            r.plays_per_turn(),
            r.unused_per_turn(),
            r.not_won(),
            r.stalled(),
            hs.join(" ")
        );
    }
    // which games stalled or lost, by seed, so they can be replayed
    if std::env::var("GF_SHOW").is_ok() {
        for d in lists.iter().filter(|d| f.is_empty() || d.name.to_lowercase().contains(&f)) {
            let r = speed_test(d, n, 1, lv, threads, &AtomicBool::new(false), &AtomicU32::new(0));
            for (k, x) in r.runs.iter().enumerate() {
                if x.won_turn.is_none() {
                    println!("  {} game {k}: stalled {} turns {} pts {:?}", d.name, x.stalled, x.turns, x.pts.last());
                }
            }
        }
    }
    println!("{:.1}s", t.elapsed().as_secs_f64());
}
