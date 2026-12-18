//! Replay check: play AI-vs-AI games with the recorder on, save each as JSON, load it back and
//! rebuild every position. The rebuilt end must match the live game's log, points and winner.
//! `cargo run --release --example replaycheck -- [games] [seed]` (REPLAY_OUT=dir also saves them)
use rb_engine::ai::{ai_step_with, Level, Policy};
use rb_engine::replay::Replay;
use rb_engine::*;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let games: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(40);
    let seed0: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let meta: Vec<DeckList> = meta::entries().iter().map(|e| e.deck().playable().unwrap()).collect();
    let (mut bad, mut inputs, mut bytes, mut max_inputs) = (0, 0usize, 0usize, 0usize);
    let mut rebuild = 0.0f64;
    for gi in 0..games {
        let mut s = seed0.wrapping_mul(1_000_003).wrapping_add(gi * 7919) | 1;
        let mut rnd = |n: usize| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s % n as u64) as usize
        };
        let a = rnd(meta.len());
        let mut b = rnd(meta.len());
        if b == a {
            b = (a + 1) % meta.len();
        }
        let decks = [
            matchplay::with_bf(&meta[a], meta[a].bfs[rnd(meta[a].bfs.len())]),
            matchplay::with_bf(&meta[b], meta[b].bfs[rnd(meta[b].bfs.len())]),
        ];
        let level = [Level::Easy, Level::Normal, Level::Hard][gi as usize % 3];
        let pol = Policy::quick(level);
        let mut r = Replay::new(&decks, ["You", "Opponent"], gi * 31 + seed0, Some(rnd(2)), 0);
        let mut g = r.start().unwrap();
        let mut steps = 0;
        while g.winner.is_none() && steps < 5000 && g.turn_num < 80 {
            if !ai_step_with(&mut g, [&pol, &pol]) {
                break;
            }
            steps += 1;
        }
        r.finish(&g);
        r.label = format!("{} · Single game", level.name());
        r.when = 1_764_000_000 + gi * 3600;
        let js = r.to_json();
        // REPLAY_OUT=dir writes each game as a replay file (screenshots, manual checks)
        if let Ok(d) = std::env::var("REPLAY_OUT") {
            let _ = std::fs::create_dir_all(&d);
            let _ = std::fs::write(format!("{d}/{}-{:016x}.json", r.when, r.seed), &js);
        }
        bytes += js.len();
        inputs += r.inputs.len();
        max_inputs = max_inputs.max(r.inputs.len());
        let t = Instant::now();
        let back = Replay::from_json(&js).unwrap();
        let (states, err) = back.states().unwrap();
        rebuild += t.elapsed().as_secs_f64();
        let end = states.last().unwrap();
        let same = err.is_none()
            && end.log_n == g.log_n
            && end.winner == g.winner
            && end.log.iter().map(|l| &l.text).eq(g.log.iter().map(|l| &l.text))
            && (0..2).all(|p| {
                end.players[p].points == g.players[p].points && end.players[p].hand.len() == g.players[p].hand.len()
            });
        if !same {
            bad += 1;
            println!("game {gi}: {} vs {} ({level:?}) differs: {err:?}", meta[a].name, meta[b].name);
            let k = end.log.iter().zip(g.log.iter()).position(|(x, y)| x.text != y.text);
            if let Some(k) = k {
                println!("  first diff at log {k}: replay {:?} / live {:?}", end.log[k].text, g.log[k].text);
            }
        }
    }
    println!("{games} games, {bad} differ · {} inputs per game on average (max {max_inputs}) · {} KB JSON per game · rebuild {:.0} ms per game",
        inputs / games.max(1) as usize, bytes / games.max(1) as usize / 1024, rebuild * 1000.0 / games.max(1) as f64);
}
