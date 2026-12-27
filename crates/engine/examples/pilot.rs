//! How well the AI pilots one deck under two smart-flag sets: the deck plays every meta deck
//! (both seats, the same seeds for both flag sets); the meta decks always use the normal AI.
//! `cargo run --release --example pilot -- deck.txt [games-per-opponent] [flags-a] [flags-b]`

// the app's allocator (see crates/desktop/src/lib.rs): about twice as fast for AI games
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use rb_engine::ai::{ai_step_with, AiParams, Policy};
use rb_engine::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

fn play(me: &DeckList, opp: &DeckList, seed: u64, me_first: bool, mine: &Policy, theirs: &Policy) -> Option<bool> {
    let (d, first) = ([me.clone(), opp.clone()], if me_first { 0 } else { 1 });
    let mut g = Game::with_decks(d, ["You", "Opponent"], seed, Some(first));
    let mut steps = 0;
    while g.winner.is_none() && steps < 6000 && g.turn_num < 80 {
        if !ai_step_with(&mut g, [mine, theirs]) {
            break;
        }
        steps += 1;
    }
    g.winner.map(|w| w == 0)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let text = std::fs::read_to_string(&args[0]).expect("deck file");
    let deck = decks::import(&text).expect("deck").deck.playable().expect("playable");
    let per: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(10);
    let fa: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(AiParams::TUNED.smart);
    let fb: u32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(AiParams::TUNED.smart);
    let opps: Vec<(String, DeckList)> =
        meta::entries().iter().map(|e| (e.legend.to_string(), e.deck().playable().unwrap())).collect();
    let theirs = Policy::default();
    // PILOT_STATS=1: how often each of the deck's cards gets played (flags-a), over games vs every meta deck
    if std::env::var("PILOT_STATS").is_ok() {
        let mine = Policy::with(AiParams { smart: fa, ..AiParams::TUNED });
        let mut played: std::collections::BTreeMap<String, u32> = Default::default();
        let (mut hides, mut games, mut wins) = (0, 0, 0);
        for (o, (_, od)) in opps.iter().enumerate() {
            for k in 0..per {
                let mut g = Game::with_decks(
                    [deck.clone(), od.clone()],
                    ["You", "Opponent"],
                    0x5EED + o as u64 * 1000 + k,
                    Some((k % 2) as usize),
                );
                let mut steps = 0;
                while g.winner.is_none() && steps < 6000 && g.turn_num < 80 {
                    if !ai_step_with(&mut g, [&mine, &theirs]) {
                        break;
                    }
                    steps += 1;
                }
                games += 1;
                if g.winner == Some(0) {
                    wins += 1;
                }
                for l in &g.log {
                    if let Some(r) = l.text.strip_prefix("You play ") {
                        let n = r
                            .split(" → ")
                            .next()
                            .unwrap()
                            .trim_end_matches(" from hiding")
                            .trim_end_matches(" (accelerated)");
                        let n = n
                            .split(" from hiding")
                            .next()
                            .unwrap()
                            .split(" at ")
                            .next()
                            .unwrap()
                            .split(" to ")
                            .next()
                            .unwrap();
                        *played.entry(n.to_string()).or_default() += 1;
                    }
                    if l.text.starts_with("You hide") {
                        hides += 1;
                    }
                }
            }
        }
        println!("{games} games, {wins} wins, {:.1} hides per game", hides as f64 / games as f64);
        let mut v: Vec<(String, u32)> = played.into_iter().collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1));
        for (n, c) in v {
            println!("  {:>5.2} per game  {n}", c as f64 / games as f64);
        }
        return;
    }
    // PILOT_LOG=opponent-index: print one game's log with flags-a, then stop
    if let Ok(o) = std::env::var("PILOT_LOG") {
        let o: usize = o.parse().unwrap();
        let mine = Policy::with(AiParams { smart: fa, ..AiParams::TUNED });
        let mut g =
            Game::with_decks([deck.clone(), opps[o].1.clone()], ["You", "Opponent"], 0x7EE0 + o as u64 * 1000, Some(0));
        let mut steps = 0;
        while g.winner.is_none() && steps < 6000 && g.turn_num < 80 {
            if !ai_step_with(&mut g, [&mine, &theirs]) {
                break;
            }
            steps += 1;
        }
        for l in &g.log {
            println!("{}", l.text);
        }
        return;
    }
    let jobs: Vec<(usize, u64)> = (0..opps.len()).flat_map(|o| (0..per).map(move |k| (o, k))).collect();
    let next = AtomicUsize::new(0);
    // per flag set: wins, games; per opponent: wins a, wins b
    let tot = Mutex::new(([0u32; 2], [0u32; 2], vec![[0u32; 2]; opps.len()]));
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let j = next.fetch_add(1, Ordering::Relaxed);
                let Some(&(o, k)) = jobs.get(j) else { break };
                let seed = 0x7EE0 + o as u64 * 1000 + k;
                for (x, f) in [fa, fb].into_iter().enumerate() {
                    let mine = Policy::with(AiParams { smart: f, ..AiParams::TUNED });
                    let w = play(&deck, &opps[o].1, seed, k % 2 == 0, &mine, &theirs);
                    let mut t = tot.lock().unwrap();
                    t.1[x] += 1;
                    if w == Some(true) {
                        t.0[x] += 1;
                        t.2[o][x] += 1;
                    }
                }
            });
        }
    });
    let (w, n, by) = tot.into_inner().unwrap();
    for x in 0..2 {
        let r = w[x] as f64 / n[x].max(1) as f64;
        println!(
            "flags {:>3}: {:.1}% ± {:.1} ({} of {})",
            [fa, fb][x],
            r * 100.0,
            1.96 * (r * (1.0 - r) / n[x].max(1) as f64).sqrt() * 100.0,
            w[x],
            n[x]
        );
    }
    for (o, (nm, _)) in opps.iter().enumerate() {
        println!("  {:<12} {:>3} vs {:>3}", nm, by[o][0], by[o][1]);
    }
}
