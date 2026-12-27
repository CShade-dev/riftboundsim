//! Train the AI's play logic against the tournament meta decks.
//!
//!   cargo run --release --example coach -- diagnose [decisions] [samples] [horizon] [decks.json]
//!       Normal plays Normal on random meta matchups. At sampled decisions every candidate move is
//!       scored by Hard's determinized look-ahead (the "coach"); where the coach prefers another
//!       move by a clear margin, the mistake is tallied by kind, with the worst examples.
//!   cargo run --release --example coach -- ab [games-per-pair] [flags] [decks.json]
//!       New Normal (AiParams::TUNED, or TUNED with `flags` as the smart-play bitmask) vs the old
//!       one (no smart flags), every meta deck against every other, both seats.
//!   cargo run --release --example coach -- abvs [games-per-pair] new_flags old_flags [decks.json]
//!       Two smart-flag sets against each other, every meta deck against every other, both seats.
//!   cargo run --release --example coach -- hard [games-per-pair] [decks.json]
//!       Hard vs Normal on the meta decks.
//!   cargo run --release --example coach -- hardab n [presetA] [presetB]
//!       Two Hard set-ups against the same Normal on the same random meta matchups, with think times.
//!   cargo run --release --example coach -- hardvs n
//!       The new Hard against the previous release's Hard, head to head.
//!
//! `decks.json` is optional: the deck builder's `riftdecks.json` cache (tournament decks read from
//! riftdecks.com on your PC). Without it, the 20 bundled meta decks are used.

// the app's allocator (see crates/desktop/src/lib.rs): about twice as fast for AI games
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use rb_engine::ai::{self, AiParams, Level, Policy};
use rb_engine::cards::def;
use rb_engine::*;
use std::collections::HashMap;
use std::time::Instant;

fn decks(path: Option<&String>) -> Vec<(String, DeckList)> {
    if let Some(p) = path {
        let txt = std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{p}: {e}"));
        let v: serde_json::Value = serde_json::from_str(&txt).expect("riftdecks.json");
        let mut out = vec![];
        for d in v["decks"].as_array().cloned().unwrap_or_default() {
            let (title, text) = (d["title"].as_str().unwrap_or("?").to_string(), d["text"].as_str().unwrap_or(""));
            if let Ok(im) = decks::from_text(text) {
                if let Ok(l) = im.deck.playable() {
                    out.push((title, l));
                }
            }
        }
        println!("{} playable decks from {p}", out.len());
        return out;
    }
    meta::entries().iter().map(|e| (e.legend.to_string(), e.deck().playable().unwrap())).collect()
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn names(g: &Game, uids: &[u32]) -> String {
    uids.iter().map(|u| g.name_of(*u)).collect::<Vec<_>>().join(", ")
}
/// Kind of move, for tallying.
fn kind(g: &Game, pi: usize, a: &Action) -> String {
    match a {
        Action::EndTurn => "end turn".into(),
        Action::Concede => "concede".into(),
        Action::Pass => "pass".into(),
        Action::Hide { .. } => "hide".into(),
        Action::Ability { .. } => "ability".into(),
        Action::Mulligan(_) => "mulligan".into(),
        Action::Move { uids, dest } => match dest {
            Dest::Bf(i) => {
                let foes = g.bfs[*i].units.iter().filter(|u| u.ctrl != pi).count();
                if foes > 0 {
                    "attack".into()
                } else if g.bfs[*i].ctrl == Some(pi) {
                    "reinforce".into()
                } else if uids.len() > 1 {
                    "take empty (group)".into()
                } else {
                    "take empty".into()
                }
            }
            Dest::Base => "retreat".into(),
        },
        Action::Play { uid, from_hidden, targets, .. } => {
            let id = uid
                .and_then(|u| g.find_card(u))
                .or_else(|| from_hidden.and_then(|b| g.bfs[b].facedown.as_ref().map(|f| f.card.id)));
            let Some(id) = id else { return "play ?".into() };
            match def(id).ctype {
                cards::CType::Unit => "play unit".into(),
                cards::CType::Gear => "play gear".into(),
                _ => {
                    if targets.iter().any(|t| g.unit(*t).is_some_and(|u| u.ctrl != pi)) {
                        "spell on enemy".into()
                    } else if !targets.is_empty() {
                        "spell on own".into()
                    } else {
                        "spell (no target)".into()
                    }
                }
            }
        }
    }
}
fn describe(g: &Game, pi: usize, a: &Action) -> String {
    match a {
        Action::Play { uid, from_hidden, targets, .. } => {
            let n = uid
                .and_then(|u| g.find_card(u))
                .map(|id| def(id).name.to_string())
                .or_else(|| from_hidden.map(|b| format!("hidden card at {}", g.bf_name(b))))
                .unwrap_or_default();
            if targets.is_empty() {
                format!("play {n}")
            } else {
                format!("play {n} on {}", names(g, targets))
            }
        }
        Action::Move { uids, dest } => format!(
            "move {} to {}",
            names(g, uids),
            match dest {
                Dest::Bf(i) => g.bf_name(*i),
                Dest::Base => "base",
            }
        ),
        Action::Ability { src, .. } => format!("ability of {}", g.name_of(*src)),
        _ => kind(g, pi, a),
    }
}
fn situation(g: &Game, pi: usize) -> String {
    let p = &g.players[pi];
    let ready = p.runes.iter().filter(|r| !r.exhausted).count();
    let bf = |i: usize| {
        let b = &g.bfs[i];
        format!(
            "{}[{}{}|{}]",
            g.bf_name(i),
            match b.ctrl {
                Some(c) if c == pi => "mine ",
                Some(_) => "theirs ",
                None => "",
            },
            b.units.iter().filter(|u| u.ctrl == pi).map(|u| g.might(u)).sum::<i32>(),
            b.units.iter().filter(|u| u.ctrl != pi).map(|u| g.might(u)).sum::<i32>()
        )
    };
    format!(
        "turn {} · {}-{} pts · {} ready runes · hand {} · {}",
        g.turn_num,
        p.points,
        g.players[1 - pi].points,
        ready,
        p.hand.len(),
        (0..g.bfs.len()).map(bf).collect::<Vec<_>>().join(" ")
    )
}

#[derive(Default)]
struct Tally {
    seen: HashMap<String, u32>,
    wrong: HashMap<(String, String), (u32, f64)>,
    worst: Vec<(f64, String)>,
}

fn diagnose(n: usize, samples: usize, horizon: u32, ds: &[(String, DeckList)]) {
    let coach = Policy { samples, horizon, win_cap: 700.0, halving: 0, ..Policy::new(Level::Hard) };
    let threads = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(2);
    let t0 = Instant::now();
    let parts: Vec<Tally> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads)
            .map(|t| {
                let coach = &coach;
                sc.spawn(move || {
                    let mut tally = Tally::default();
                    let mut rng = Rng(0xC0AC4 + t as u64 * 977);
                    let normal = Policy::default();
                    let mut done = 0;
                    while done < n / threads {
                        let (a, b) = (rng.below(ds.len()), rng.below(ds.len()));
                        if a == b {
                            continue;
                        }
                        let mut g = Game::with_decks([ds[a].1.clone(), ds[b].1.clone()], ["A", "B"], rng.next(), None);
                        let mut steps = 0;
                        while g.winner.is_none() && steps < 6000 && done < n / threads {
                            steps += 1;
                            let sample = g.pending.is_none()
                                && g.chain.is_empty()
                                && g.phase != Phase::Mulligan
                                && rng.below(4) == 0;
                            if sample {
                                if let Some(pi) = g.priority {
                                    if let Some(sc) = ai::hard_scores(&g, pi, coach) {
                                        done += 1;
                                        let k0 = kind(&g, pi, &sc[0].0);
                                        *tally.seen.entry(k0.clone()).or_default() += 1;
                                        let (bi, bv) = sc
                                            .iter()
                                            .enumerate()
                                            .max_by(|x, y| x.1 .1.total_cmp(&y.1 .1))
                                            .map(|(i, x)| (i, x.1))
                                            .unwrap();
                                        let gap = (bv - sc[0].1).min(300.0);
                                        if bi != 0 && gap >= 12.0 {
                                            let kb = kind(&g, pi, &sc[bi].0);
                                            let e = tally.wrong.entry((k0.clone(), kb.clone())).or_default();
                                            e.0 += 1;
                                            e.1 += gap;
                                            tally.worst.push((
                                                gap,
                                                format!(
                                                    "{k0} → {kb} | [{}] {} → coach: {} (+{gap:.0})\n      {}",
                                                    ds[if pi == 0 { a } else { b }].0,
                                                    describe(&g, pi, &sc[0].0),
                                                    describe(&g, pi, &sc[bi].0),
                                                    situation(&g, pi)
                                                ),
                                            ));
                                        }
                                    }
                                }
                            }
                            if !ai::ai_step_with(&mut g, [&normal, &normal]) {
                                break;
                            }
                        }
                    }
                    tally
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut all = Tally::default();
    for p in parts {
        for (k, v) in p.seen {
            *all.seen.entry(k).or_default() += v;
        }
        for (k, v) in p.wrong {
            let e = all.wrong.entry(k).or_default();
            e.0 += v.0;
            e.1 += v.1;
        }
        all.worst.extend(p.worst);
    }
    let total: u32 = all.seen.values().sum();
    println!(
        "{total} decisions scored in {:.0}s (coach: {samples} futures x {horizon} turns)\n",
        t0.elapsed().as_secs_f64()
    );
    println!("Normal's choices:");
    let mut seen: Vec<_> = all.seen.iter().collect();
    seen.sort_by_key(|x| std::cmp::Reverse(*x.1));
    for (k, v) in seen {
        println!("  {k:<20} {v:>5}");
    }
    println!("\nWhere the coach disagrees by 12+ (Normal's move → coach's move: times, % of that move, avg gain, total gain):");
    let mut w: Vec<_> = all.wrong.iter().collect();
    w.sort_by(|x, y| y.1 .1.total_cmp(&x.1 .1));
    for ((a, b), (c, gsum)) in w.iter().take(20) {
        println!(
            "  {a:<18} → {b:<18} {c:>4}  {:>4.0}%  {:>5.1}  {:>7.0}",
            100.0 * *c as f64 / *all.seen.get(a).unwrap_or(&1) as f64,
            gsum / *c as f64,
            gsum
        );
    }
    all.worst.sort_by(|x, y| y.0.total_cmp(&x.0));
    println!("\nExamples of the top kinds:");
    for ((a, b), _) in w.iter().take(8) {
        println!("  -- {a} → {b}");
        for (_, s) in all.worst.iter().filter(|x| x.1.starts_with(&format!("{a} → {b} |"))).take(4) {
            println!("    {}", s.split_once(" | ").unwrap().1);
        }
    }
}

/// Win share of `a` vs `b` over every ordered pair of decks, `per` games each, both seats.
pub fn arena(a: &Policy, b: &Policy, per: u64, ds: &[(String, DeckList)], seed0: u64) -> (f64, u32, Vec<(u32, u32)>) {
    let n = ds.len();
    let mut jobs = vec![];
    for x in 0..n {
        for y in 0..n {
            if x != y {
                for k in 0..per {
                    jobs.push((x, y, k));
                }
            }
        }
    }
    let threads = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(2);
    let res: Vec<(u32, u32, u32, Vec<(u32, u32)>)> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads)
            .map(|t| {
                let jobs = &jobs;
                sc.spawn(move || {
                    let (mut w, mut games, mut stall) = (0u32, 0u32, 0u32);
                    let mut by = vec![(0u32, 0u32); n];
                    for (j, &(x, y, k)) in jobs.iter().enumerate() {
                        if j % threads != t {
                            continue;
                        }
                        let seed = seed0 ^ ((x as u64) << 40) ^ ((y as u64) << 24) ^ k;
                        // a plays deck x in seat 0, b plays deck y; the mirrored job swaps decks
                        let mut g = Game::with_decks([ds[x].1.clone(), ds[y].1.clone()], ["A", "B"], seed, None);
                        games += 1;
                        by[x].1 += 1;
                        match ai::play_out(&mut g, [a, b], 20000) {
                            Some(0) => {
                                w += 1;
                                by[x].0 += 1;
                            }
                            Some(_) => {}
                            None => stall += 1,
                        }
                    }
                    (w, games, stall, by)
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let w: u32 = res.iter().map(|r| r.0).sum();
    let gm: u32 = res.iter().map(|r| r.1).sum();
    let st: u32 = res.iter().map(|r| r.2).sum();
    let mut by = vec![(0, 0); n];
    for r in &res {
        for (i, x) in r.3.iter().enumerate() {
            by[i].0 += x.0;
            by[i].1 += x.1;
        }
    }
    (w as f64 / gm as f64, st, by)
}
fn ci(p: f64, n: f64) -> f64 {
    1.96 * (p * (1.0 - p) / n).sqrt()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("diagnose") => {
            let n = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(600);
            let samples = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(6);
            let horizon = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(4);
            diagnose(n, samples, horizon, &decks(args.get(5)));
        }
        Some("ab") | Some("abeval") => {
            let per = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(2);
            let flags: u32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(AiParams::TUNED.smart);
            let ds = decks(args.get(4));
            let ev = args[1] == "abeval";
            // ab: smart flags vs none; abeval: learned evaluation vs hand-set, same flags
            let new = Policy::with(AiParams { smart: flags, ..AiParams::TUNED });
            let old =
                Policy::with(AiParams { smart: if ev { flags } else { 0 }, ew: ai::EVAL_HAND, ..AiParams::TUNED });
            let t = Instant::now();
            let (r, st, by) = arena(&new, &old, per, &ds, 0xAB);
            let (r2, st2, by2) = arena(&old, &new, per, &ds, 0xAB);
            // r: new as seat 0; r2: old as seat 0 → new's share there is 1 - r2
            let n = (ds.len() * (ds.len() - 1)) as f64 * per as f64;
            let share = (r + (1.0 - r2)) / 2.0;
            println!(
                "flags {flags:#b}: new Normal wins {:.1}% ± {:.1} of {} games vs old ({} stalls, {:.0}s)",
                share * 100.0,
                ci(share, 2.0 * n) * 100.0,
                2.0 * n,
                st + st2,
                t.elapsed().as_secs_f64()
            );
            let _ = by2;
            let mut rows: Vec<(String, f64)> =
                ds.iter().enumerate().map(|(i, d)| (d.0.clone(), by[i].0 as f64 / by[i].1.max(1) as f64)).collect();
            rows.sort_by(|x, y| y.1.total_cmp(&x.1));
            println!("  new Normal's win rate piloting each deck, going first (vs old with the other decks):");
            for (nm, v) in rows {
                println!("    {:>5.1}%  {nm}", v * 100.0);
            }
        }
        Some("abvs") => {
            // two flag sets against each other: `abvs [games-per-pair] new_flags old_flags [decks.json]`
            let per = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(2);
            let nf: u32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(AiParams::TUNED.smart);
            let of: u32 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(AiParams::TUNED.smart);
            let ds = decks(args.get(5));
            let new = Policy::with(AiParams { smart: nf, ..AiParams::TUNED });
            let old = Policy::with(AiParams { smart: of, ..AiParams::TUNED });
            let t = Instant::now();
            let (r, st, by) = arena(&new, &old, per, &ds, 0xAB5);
            let (r2, st2, _) = arena(&old, &new, per, &ds, 0xAB5);
            let n = (ds.len() * (ds.len() - 1)) as f64 * per as f64;
            let share = (r + (1.0 - r2)) / 2.0;
            println!(
                "flags {nf} vs {of}: new wins {:.1}% ± {:.1} of {} games ({} stalls, {:.0}s)",
                share * 100.0,
                ci(share, 2.0 * n) * 100.0,
                2.0 * n,
                st + st2,
                t.elapsed().as_secs_f64()
            );
            let mut rows: Vec<(String, f64)> =
                ds.iter().enumerate().map(|(i, d)| (d.0.clone(), by[i].0 as f64 / by[i].1.max(1) as f64)).collect();
            rows.sort_by(|x, y| y.1.total_cmp(&x.1));
            for (nm, v) in rows.iter().take(6) {
                println!("    {:>5.1}%  {nm}", v * 100.0);
            }
        }
        Some("hard") => {
            let per = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
            let ds = decks(args.get(3));
            let hard = Policy::new(Level::Hard);
            let normal = Policy::default();
            let t = Instant::now();
            let (r, st, _) = arena(&hard, &normal, per, &ds, 0x4A);
            let (r2, st2, _) = arena(&normal, &hard, per, &ds, 0x4A);
            let n = 2.0 * (ds.len() * (ds.len() - 1)) as f64 * per as f64;
            let share = (r + (1.0 - r2)) / 2.0;
            println!(
                "Hard wins {:.1}% ± {:.1} of {n} games vs Normal on the meta decks ({} stalls, {:.0}s)",
                share * 100.0,
                ci(share, n) * 100.0,
                st + st2,
                t.elapsed().as_secs_f64()
            );
        }
        Some("tune-eval") => {
            // hill-climb the evaluation weights by self-play: a candidate must beat the current best
            let rounds: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(20);
            let per: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(4);
            let mut best: [f64; ai::N_FEAT] = args
                .get(4)
                .map(|s| {
                    let v: Vec<f64> = s.split(',').map(|x| x.trim().parse().unwrap()).collect();
                    let mut a = [0.0; ai::N_FEAT];
                    a.copy_from_slice(&v);
                    a
                })
                .unwrap_or(ai::EVAL_HAND);
            let mut rng = Rng(args.get(5).and_then(|s| s.parse().ok()).unwrap_or(99));
            let ds = decks(None);
            let t = Instant::now();
            for r in 0..rounds {
                let mut cand = best;
                let k = 1 + rng.below(ai::N_FEAT - 1); // points (0) is the fixed scale
                let step = [0.5, 0.7, 1.4, 2.0][rng.below(4)];
                cand[k] = if cand[k] == 0.0 {
                    [-4.0, -2.0, 2.0, 4.0][rng.below(4)]
                } else if rng.below(6) == 0 {
                    0.0
                } else {
                    cand[k] * step
                };
                let a = Policy::with(AiParams { ew: cand, ..AiParams::TUNED });
                let b = Policy::with(AiParams { ew: best, ..AiParams::TUNED });
                let seed = 0x7E + r as u64 * 1_000_003;
                let (x, _, _) = arena(&a, &b, per, &ds, seed);
                let (y, _, _) = arena(&b, &a, per, &ds, seed);
                let share = (x + 1.0 - y) / 2.0;
                let n = 2.0 * (ds.len() * (ds.len() - 1)) as f64 * per as f64;
                let keep = share > 0.5 + ci(0.5, n) * 0.6;
                if keep {
                    best = cand;
                }
                println!(
                    "round {r:>3}: w[{k}] -> {:.2}  {:.1}%  {}  [{:.0}s]  best = [{}]",
                    cand[k],
                    share * 100.0,
                    if keep { "KEEP" } else { "    " },
                    t.elapsed().as_secs_f64(),
                    best.iter().map(|x| format!("{x:.2}")).collect::<Vec<_>>().join(", ")
                );
            }
        }
        Some("collect") => {
            // positions + results for fitting the evaluation (tools/fit_eval.py)
            let n: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(4000);
            let out = args.get(3).cloned().unwrap_or("/tmp/positions.csv".into());
            let ds = decks(args.get(4));
            let threads = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(2) as u64;
            let t = Instant::now();
            let rows: Vec<String> = std::thread::scope(|sc| {
                let hs: Vec<_> = (0..threads)
                    .map(|th| {
                        let ds = &ds;
                        sc.spawn(move || {
                            let pol = Policy::default();
                            let mut rng = Rng(0xC011 + th);
                            let mut rows = vec![];
                            for _ in (th..n).step_by(threads as usize) {
                                let (a, b) = loop {
                                    let (a, b) = (rng.below(ds.len()), rng.below(ds.len()));
                                    if a != b {
                                        break (a, b);
                                    }
                                };
                                let mut g =
                                    Game::with_decks([ds[a].1.clone(), ds[b].1.clone()], ["A", "B"], rng.next(), None);
                                let mut seen = vec![];
                                let mut last = 0;
                                let mut steps = 0;
                                while g.winner.is_none() && steps < 20000 && g.turn_num < 150 {
                                    if g.turn_num != last
                                        && g.phase == Phase::Main
                                        && g.pending.is_none()
                                        && g.chain.is_empty()
                                    {
                                        last = g.turn_num;
                                        for pi in 0..2 {
                                            seen.push((pi, ai::eval_features(&g, pi), g.turn_num));
                                        }
                                    }
                                    if !ai::ai_step_with(&mut g, [&pol, &pol]) {
                                        break;
                                    }
                                    steps += 1;
                                }
                                let Some(w) = g.winner else { continue };
                                for (pi, f, turn) in seen {
                                    rows.push(format!(
                                        "{},{},{}",
                                        (w == pi) as u8,
                                        turn,
                                        f.iter().map(|x| format!("{x}")).collect::<Vec<_>>().join(",")
                                    ));
                                }
                            }
                            rows
                        })
                    })
                    .collect();
                hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
            });
            std::fs::write(
                &out,
                format!(
                    "win,turn,{}\n{}\n",
                    (0..ai::N_FEAT).map(|i| format!("f{i}")).collect::<Vec<_>>().join(","),
                    rows.join("\n")
                ),
            )
            .unwrap();
            println!("{} positions from {n} games -> {out} ({:.0}s)", rows.len(), t.elapsed().as_secs_f64());
        }
        Some("hardn") => {
            // Hard vs Normal on `n` random meta matchups (Hard alternates seats)
            let n: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(40);
            let old = args.get(3).is_some_and(|s| s == "old");
            let ds = decks(None);
            let mut hard = Policy::new(Level::Hard);
            if let Some(x) = args.get(4).and_then(|s| s.parse().ok()) {
                hard.samples = x;
            }
            if let Some(x) = args.get(5).and_then(|s| s.parse().ok()) {
                hard.horizon = x;
            }
            if let Some(x) = args.get(6).and_then(|s| s.parse().ok()) {
                hard.prescreen = x;
            }
            if let Some(x) = args.get(7).and_then(|s| s.parse().ok()) {
                hard.future_smart = x;
            }
            if let Some(x) = args.get(8).and_then(|s| s.parse().ok()) {
                hard.win_cap = x;
            }
            let normal = if old { Policy::with(AiParams { smart: 0, ..AiParams::TUNED }) } else { Policy::default() };
            let t = Instant::now();
            let threads = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(2) as u64;
            let wins: u64 = std::thread::scope(|sc| {
                let hs: Vec<_> = (0..threads)
                    .map(|th| {
                        let (hard, normal, ds) = (&hard, &normal, &ds);
                        sc.spawn(move || {
                            let mut w = 0;
                            let mut rng = Rng(0x4A4D + th);
                            for k in (th..n).step_by(threads as usize) {
                                let (a, b) = loop {
                                    let (a, b) = (rng.below(ds.len()), rng.below(ds.len()));
                                    if a != b {
                                        break (a, b);
                                    }
                                };
                                let hs = (k % 2) as usize;
                                let mut g =
                                    Game::with_decks([ds[a].1.clone(), ds[b].1.clone()], ["A", "B"], rng.next(), None);
                                let pols = if hs == 0 { [hard, normal] } else { [normal, hard] };
                                if ai::play_out(&mut g, pols, 20000) == Some(hs) {
                                    w += 1;
                                }
                            }
                            w
                        })
                    })
                    .collect();
                hs.into_iter().map(|h| h.join().unwrap()).sum()
            });
            let r = wins as f64 / n as f64;
            println!(
                "Hard wins {:.1}% ± {:.1} of {n} meta games vs {} Normal ({:.0}s)",
                r * 100.0,
                ci(r, n as f64) * 100.0,
                if old { "old" } else { "new" },
                t.elapsed().as_secs_f64()
            );
        }
        Some("hardab") => {
            // two Hard set-ups against the same Normal on the same random meta matchups and seeds:
            // `hardab n presetA presetB` (presets: old, peek, new, own, wide, deep, b20, b80)
            let n: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(40);
            let ds = decks(None);
            let preset = |name: &str| -> Policy {
                let h = Policy::new(Level::Hard);
                let cheap = ai::SMART_CHOICES | ai::SMART_AMBUSH | ai::SMART_FLIPS;
                match name {
                    "old" => Policy::quick(Level::Hard),
                    "t300" => Policy { think_ms: 300, ..h },
                    "t300f" => Policy { think_ms: 300, future_smart: cheap, ..h },
                    "t300o" => Policy {
                        think_ms: 300,
                        future_smart: cheap,
                        own_smart: cheap | ai::SMART_TURNPLAN | ai::SMART_GREEDY,
                        ..h
                    },
                    "t300h4" => Policy { think_ms: 300, future_smart: cheap, horizon: 4, ..h },
                    "peek" => Policy {
                        halving: 0,
                        prescreen: 6,
                        samples: 12,
                        p: AiParams { smart: h.p.smart | ai::SMART_PEEK, ..h.p },
                        ..h
                    },
                    "own" => Policy { own_smart: ai::SMART_CHOICES | ai::SMART_GREEDY, ..h },
                    "wide" => Policy { prescreen: 12, ..h },
                    "deep" => Policy { horizon: 8, ..h },
                    "b20" => Policy { budget: 20_000, ..h },
                    "b80" => Policy { budget: 80_000, ..h },
                    _ => h,
                }
            };
            let names = [args.get(3).cloned().unwrap_or("new".into()), args.get(4).cloned().unwrap_or("old".into())];
            let normal = Policy::default();
            let threads = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(2) as u64;
            for name in &names {
                let hard = preset(name);
                let t = Instant::now();
                let (wins, lat): (u64, Vec<f64>) = std::thread::scope(|sc| {
                    let hs: Vec<_> = (0..threads)
                        .map(|th| {
                            let (hard, normal, ds) = (&hard, &normal, &ds);
                            sc.spawn(move || {
                                let mut w = 0;
                                let mut lat = vec![];
                                for k in (th..n).step_by(threads as usize) {
                                    let mut rng = Rng(0x4A4D ^ k.wrapping_mul(0x9E37_79B9));
                                    let (a, b) = loop {
                                        let (a, b) = (rng.below(ds.len()), rng.below(ds.len()));
                                        if a != b {
                                            break (a, b);
                                        }
                                    };
                                    let hs = (k % 2) as usize;
                                    let mut g = Game::with_decks(
                                        [ds[a].1.clone(), ds[b].1.clone()],
                                        ["A", "B"],
                                        rng.next(),
                                        None,
                                    );
                                    let mut steps = 0;
                                    while g.winner.is_none() && steps < 20000 {
                                        steps += 1;
                                        let mine =
                                            g.pending.is_none() && g.priority == Some(hs) && g.phase != Phase::Mulligan;
                                        if mine {
                                            let t = Instant::now();
                                            let act = ai::ai_act_with(&g, hs, hard);
                                            lat.push(t.elapsed().as_secs_f64());
                                            if g.dispatch(hs, act).is_err()
                                                && !ai::ai_step_with(
                                                    &mut g,
                                                    if hs == 0 { [hard, normal] } else { [normal, hard] },
                                                )
                                            {
                                                break;
                                            }
                                            continue;
                                        }
                                        if !ai::ai_step_with(
                                            &mut g,
                                            if hs == 0 { [hard, normal] } else { [normal, hard] },
                                        ) {
                                            break;
                                        }
                                    }
                                    if g.winner == Some(hs) {
                                        w += 1;
                                    }
                                }
                                (w, lat)
                            })
                        })
                        .collect();
                    hs.into_iter().map(|h| h.join().unwrap()).fold((0, vec![]), |mut acc, (w, l)| {
                        acc.0 += w;
                        acc.1.extend(l);
                        acc
                    })
                });
                let mut lat = lat;
                lat.sort_by(|a, b| a.total_cmp(b));
                let m = lat.len().max(1);
                let r = wins as f64 / n as f64;
                println!("{name:>5}: Hard wins {:.1}% ± {:.1} of {n} vs Normal · think avg {:.0} ms, p90 {:.0} ms, p99 {:.0} ms, worst {:.0} ms ({:.0}s)", r * 100.0, ci(r, n as f64) * 100.0, lat.iter().sum::<f64>() / m as f64 * 1000.0, lat[m * 9 / 10] * 1000.0, lat[(m * 99 / 100).min(m - 1)] * 1000.0, lat[m - 1] * 1000.0, t.elapsed().as_secs_f64());
            }
        }
        Some("hardvs") => {
            // the new Hard against the previous release's Hard (flat search, Normal's old habits,
            // and it knew the opponent's exact list), head to head on random meta matchups
            let n: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(40);
            let ds = decks(None);
            let new = Policy::new(Level::Hard);
            let old = Policy {
                halving: 0,
                prescreen: 6,
                samples: 12,
                think_ms: 0,
                future_smart: ai::SMART_CHOICES,
                p: AiParams {
                    smart: ai::SMART_CHOICES | ai::SMART_GREEDY | ai::SMART_AMBUSH | ai::SMART_PEEK,
                    ..AiParams::TUNED
                },
                ..Policy::new(Level::Hard)
            };
            let threads = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(2) as u64;
            let t = Instant::now();
            let wins: u64 = std::thread::scope(|sc| {
                let hs: Vec<_> = (0..threads)
                    .map(|th| {
                        let (new, old, ds) = (&new, &old, &ds);
                        sc.spawn(move || {
                            let mut w = 0;
                            for k in (th..n).step_by(threads as usize) {
                                let mut rng = Rng(0x7E57 ^ k.wrapping_mul(0x9E37_79B9));
                                let (a, b) = loop {
                                    let (a, b) = (rng.below(ds.len()), rng.below(ds.len()));
                                    if a != b {
                                        break (a, b);
                                    }
                                };
                                let ns = (k % 2) as usize;
                                let mut g =
                                    Game::with_decks([ds[a].1.clone(), ds[b].1.clone()], ["A", "B"], rng.next(), None);
                                if ai::play_out(&mut g, if ns == 0 { [new, old] } else { [old, new] }, 20000)
                                    == Some(ns)
                                {
                                    w += 1;
                                }
                            }
                            w
                        })
                    })
                    .collect();
                hs.into_iter().map(|h| h.join().unwrap()).sum()
            });
            let r = wins as f64 / n as f64;
            println!(
                "new Hard wins {:.1}% ± {:.1} of {n} games against the previous Hard ({:.0}s)",
                r * 100.0,
                ci(r, n as f64) * 100.0,
                t.elapsed().as_secs_f64()
            );
        }
        Some("hardlat") => {
            // Hard's think time on the meta decks for a config: samples horizon prescreen future_smart
            let mut hard = Policy::new(Level::Hard);
            if let Some(x) = args.get(2).and_then(|s| s.parse().ok()) {
                hard.samples = x;
            }
            if let Some(x) = args.get(3).and_then(|s| s.parse().ok()) {
                hard.horizon = x;
            }
            if let Some(x) = args.get(4).and_then(|s| s.parse().ok()) {
                hard.prescreen = x;
            }
            if let Some(x) = args.get(5).and_then(|s| s.parse().ok()) {
                hard.future_smart = x;
            }
            let ds = decks(None);
            let normal = Policy::default();
            let mut ts: Vec<f64> = vec![];
            for k in 0..6u64 {
                let mut g = Game::with_decks(
                    [ds[(k as usize * 3) % ds.len()].1.clone(), ds[(k as usize * 7 + 5) % ds.len()].1.clone()],
                    ["A", "B"],
                    k,
                    None,
                );
                let mut steps = 0;
                while g.winner.is_none() && steps < 4000 {
                    steps += 1;
                    if g.pending.is_none() && g.priority == Some(0) {
                        let t = Instant::now();
                        let a = ai::ai_act_with(&g, 0, &hard);
                        ts.push(t.elapsed().as_secs_f64());
                        let _ = g.dispatch(0, a);
                        continue;
                    }
                    if !ai::ai_step_with(&mut g, [&hard, &normal]) {
                        break;
                    }
                }
            }
            ts.sort_by(|a, b| a.total_cmp(b));
            let n = ts.len();
            println!(
                "Hard s={} h={} pre={} fs={}: avg {:.0} ms, p90 {:.0} ms, worst {:.0} ms over {n} decisions",
                hard.samples,
                hard.horizon,
                hard.prescreen,
                hard.future_smart,
                ts.iter().sum::<f64>() / n as f64 * 1000.0,
                ts[n * 9 / 10] * 1000.0,
                ts[n - 1] * 1000.0
            );
        }
        Some("latency") => {
            let ds = decks(None);
            let normal = Policy::default();
            let (mut n, mut worst, mut tot) = (0u32, 0f64, 0f64);
            for k in 0..20u64 {
                let mut g = Game::with_decks(
                    [ds[(k as usize) % ds.len()].1.clone(), ds[(k as usize * 7 + 3) % ds.len()].1.clone()],
                    ["A", "B"],
                    k,
                    None,
                );
                let mut steps = 0;
                while g.winner.is_none() && steps < 4000 {
                    steps += 1;
                    if g.pending.is_none() {
                        if let Some(pi) = g.priority {
                            let t = Instant::now();
                            let _ = ai::ai_act_with(&g, pi, &normal);
                            let e = t.elapsed().as_secs_f64();
                            tot += e;
                            n += 1;
                            if e > worst {
                                worst = e;
                            }
                        }
                    }
                    if !ai::ai_step_with(&mut g, [&normal, &normal]) {
                        break;
                    }
                }
            }
            println!("Normal decision: avg {:.2} ms, worst {:.1} ms over {n}", tot / n as f64 * 1000.0, worst * 1000.0);
        }
        Some("sanity") => {
            let ds = decks(None);
            let easy = Policy::new(Level::Easy);
            let normal = Policy::default();
            let (r, st, _) = arena(&normal, &easy, 1, &ds, 7);
            let mut g = Game::with_decks([ds[0].1.clone(), ds[1].1.clone()], ["A", "B"], 3, None);
            let w = ai::play_out(&mut g, [&normal, &normal], 20000);
            println!(
                "normal vs easy seat0: {:.1}% stalls {st}; sample game: winner {w:?} turn {} log {}",
                r * 100.0,
                g.turn_num,
                g.log.len()
            );
        }
        _ => eprintln!("usage: coach diagnose|ab|hard ..."),
    }
}
#[allow(dead_code)]
fn sanity() {}
