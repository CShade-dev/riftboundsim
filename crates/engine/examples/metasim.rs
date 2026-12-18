//! Meta round robin: every meta deck plays every other one, AI vs AI. Reports panics, stalls and
//! each deck's win rate. `cargo run --release --example metasim -- [games-per-pair] [seed]`
use rb_engine::ai::{play_out, Policy};
use rb_engine::*;
use std::panic;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let per: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(4);
    let seed0: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let es = meta::entries();
    let lists: Vec<DeckList> =
        es.iter().map(|e| e.deck().playable().unwrap_or_else(|err| panic!("{}: {err}", e.legend))).collect();
    let n = lists.len();
    let (mut wins, mut games) = (vec![0u32; n], vec![0u32; n]);
    let (mut bad, mut stalls, mut total, mut turns) = (0, 0, 0u64, 0u64);
    panic::set_hook(Box::new(|_| {}));
    for a in 0..n {
        for b in (a + 1)..n {
            for k in 0..per {
                let seed = seed0.wrapping_mul(7919).wrapping_add((a * 97 + b * 13) as u64 * 1000 + k);
                let (x, y) = if k % 2 == 0 { (a, b) } else { (b, a) };
                let decks = [lists[x].clone(), lists[y].clone()];
                let r = panic::catch_unwind(|| {
                    let mut g = Game::with_decks(decks.clone(), ["P1", "P2"], seed, None);
                    let p = Policy::default();
                    let w = play_out(&mut g, [&p, &p], 20000);
                    if let Ok(f) = std::env::var("METASIM_LOG") {
                        if decks.iter().any(|d| d.name.contains(&f)) {
                            for l in &g.log {
                                println!("  {}", l.text);
                            }
                        }
                    }
                    (w, g.turn_num, g.log.iter().rev().take(5).map(|l| l.text.clone()).collect::<Vec<_>>())
                });
                total += 1;
                match r {
                    Err(e) => {
                        bad += 1;
                        let msg = e
                            .downcast_ref::<String>()
                            .cloned()
                            .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                            .unwrap_or_default();
                        println!("{} vs {} (seed {seed}): PANIC {msg}", es[x].legend, es[y].legend);
                    }
                    Ok((None, t, log)) => {
                        stalls += 1;
                        if stalls <= 8 {
                            println!("{} vs {}: stalled at turn {t}; {}", es[x].legend, es[y].legend, log.join(" | "));
                        }
                    }
                    Ok((Some(w), t, _)) => {
                        turns += t as u64;
                        games[x] += 1;
                        games[y] += 1;
                        wins[if w == 0 { x } else { y }] += 1;
                    }
                }
            }
        }
    }
    let mut rows: Vec<usize> = (0..n).collect();
    rows.sort_by(|&p, &q| {
        (wins[q] as f64 / games[q].max(1) as f64).partial_cmp(&(wins[p] as f64 / games[p].max(1) as f64)).unwrap()
    });
    for i in rows {
        println!("{:>3}%  {:<14} {}/{}", wins[i] * 100 / games[i].max(1), es[i].legend, wins[i], games[i]);
    }
    let done = total - bad - stalls;
    println!("{total} games: {bad} panics, {stalls} stalled; average {:.1} turns", turns as f64 / done.max(1) as f64);
}
