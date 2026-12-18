//! QA sweep: AI-vs-AI games that check the game-state invariants (rb_engine::qa) after every step.
//! `cargo run --release --example qa -- [games] [seed] [random|meta]`
//! Prints each distinct kind of violation once, with the game, the last log lines and the decks.
use rb_engine::ai::{ai_step_with, Level, Policy};
use rb_engine::*;
use std::collections::HashMap;
use std::panic;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let games: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(300);
    let seed0: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let mode = args.get(3).cloned().unwrap_or("random".into());
    let only: Option<u64> = std::env::var("QA_GAME").ok().and_then(|v| v.parse().ok());
    let ds = defs();
    let pool: Vec<Cid> = ds
        .iter()
        .filter(|d| d.scripted && !d.token && matches!(d.ctype, CType::Unit | CType::Spell | CType::Gear))
        .map(|d| d.id)
        .collect();
    let legends: Vec<Cid> = ds.iter().filter(|d| d.scripted && d.ctype == CType::Legend).map(|d| d.id).collect();
    let bfs: Vec<Cid> =
        ds.iter().filter(|d| d.scripted && d.ctype == CType::Battlefield && !d.token).map(|d| d.id).collect();
    let champs: Vec<Cid> = pool.iter().copied().filter(|&c| def(c).champion).collect();
    let meta: Vec<DeckList> = meta::entries().iter().map(|e| e.deck().playable().unwrap()).collect();
    panic::set_hook(Box::new(|_| {}));
    let mut kinds: HashMap<String, u32> = HashMap::new();
    let (mut panics, mut stalls, mut steps_total) = (0, 0, 0u64);
    for gi in 0..games {
        if only.is_some_and(|o| o != gi) {
            continue;
        }
        let mut s = seed0.wrapping_mul(1_000_003).wrapping_add(gi * 7919) | 1;
        let mut rnd = |n: usize| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s % n as u64) as usize
        };
        let decks = if mode == "meta" {
            let a = rnd(meta.len());
            let mut b = rnd(meta.len());
            if b == a {
                b = (a + 1) % meta.len();
            }
            [meta[a].clone(), meta[b].clone()]
        } else {
            let mut mk = |name: &str| {
                let mut main: Vec<(Cid, usize)> = vec![];
                while main.iter().map(|x| x.1).sum::<usize>() < 40 {
                    let c = pool[rnd(pool.len())];
                    if !main.iter().any(|x| x.0 == c) {
                        main.push((c, 2));
                    }
                }
                let champion = champs[rnd(champs.len())];
                main.push((champion, 1));
                let doms = [Dom::ALL[rnd(6)], Dom::ALL[rnd(6)]];
                DeckList {
                    name: name.into(),
                    legend: legends[rnd(legends.len())],
                    champion,
                    main,
                    runes: vec![(doms[0], 6), (doms[1], 6)],
                    bfs: (0..3).map(|_| bfs[rnd(bfs.len())]).collect(),
                }
            };
            [mk("A"), mk("B")]
        };
        let lv = [Level::Normal, Level::Easy][rnd(2)];
        let r = panic::catch_unwind(|| {
            let mut g = Game::with_decks(decks.clone(), ["P1", "P2"], gi ^ seed0, None);
            let a = Policy::default();
            let b = Policy::quick(lv);
            let c0 = qa::card_count(&g);
            let mut found: Vec<(String, String)> = vec![];
            let mut steps = 0u64;
            let mut last_turn = 0;
            let mut prev: Vec<(u32, rb_engine::cards::Cid, String)> = vec![];
            while g.winner.is_none() && steps < 20000 {
                if !ai_step_with(&mut g, [&a, &b]) {
                    break;
                }
                steps += 1;
                let fresh =
                    g.pending.is_none() && g.chain.is_empty() && g.phase == Phase::Main && g.turn_num != last_turn;
                if fresh {
                    last_turn = g.turn_num;
                }
                if g.pending.is_none() {
                    // QA_DIFF: on a count change, which cards appeared or vanished since the last good step
                    if std::env::var("QA_DIFF").is_ok() {
                        let now: Vec<_> = qa::all_cards(&g);
                        if qa::card_count(&g) != c0 && !prev.is_empty() {
                            for (u, id, w) in &prev {
                                if !now.iter().any(|x| x.0 == *u) {
                                    println!("  gone: uid {u} {} (was in {w})", rb_engine::cards::def(*id).name);
                                }
                            }
                            for (u, id, w) in &now {
                                if !prev.iter().any(|x| x.0 == *u) {
                                    println!("  new: uid {u} {} (in {w})", rb_engine::cards::def(*id).name);
                                }
                            }
                            prev.clear();
                        } else if qa::card_count(&g) == c0 {
                            prev = now;
                        }
                    }
                    let mut vs = qa::check(&g, c0);
                    if fresh {
                        vs.extend(qa::check_turn_start(&g));
                    }
                    for v in vs {
                        let key: String = v.chars().map(|ch| if ch.is_ascii_digit() { '#' } else { ch }).collect();
                        if !found.iter().any(|f| f.0 == key) {
                            let tail: Vec<String> = g
                                .log
                                .iter()
                                .rev()
                                .take(std::env::var("QA_LOG").ok().and_then(|v| v.parse().ok()).unwrap_or(8))
                                .map(|l| l.text.clone())
                                .collect::<Vec<_>>()
                                .into_iter()
                                .rev()
                                .collect();
                            found.push((
                                key,
                                format!("game {gi} turn {}: {v}\n      log: {}", g.turn_num, tail.join(" | ")),
                            ));
                        }
                    }
                }
            }
            if g.winner.is_none() {
                // a stalled game: what it was doing at the end (QA_LOG lines, default 40)
                let n = std::env::var("QA_LOG").ok().and_then(|v| v.parse().ok()).unwrap_or(40);
                let tail: Vec<String> =
                    g.log.iter().rev().take(n).map(|l| l.text.clone()).collect::<Vec<_>>().into_iter().rev().collect();
                found.push(("stall".into(), format!("stalled at turn {} (active {}, priority {:?}, pending {}, chain {}, showdown {}):\n      {}\n      decks: {} / {}", g.turn_num, g.active, g.priority, g.pending.is_some(), g.chain.len(), g.showdown.is_some(), tail.join("\n      "), rb_engine::cards::def(decks[0].legend).name, rb_engine::cards::def(decks[1].legend).name)));
            }
            (g.winner, steps, found)
        });
        match r {
            Err(e) => {
                panics += 1;
                let msg = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                println!("game {gi}: PANIC {msg}");
            }
            Ok((w, steps, found)) => {
                steps_total += steps;
                if w.is_none() {
                    stalls += 1;
                    println!("game {gi}: no winner after {steps} steps");
                }
                for (k, msg) in found {
                    let n = kinds.entry(k).or_default();
                    *n += 1;
                    if *n <= 2 || std::env::var("QA_ALL").is_ok() {
                        println!("{msg}");
                    }
                }
            }
        }
    }
    println!("\n{games} games ({mode}), {steps_total} steps: {panics} panics, {stalls} without a winner");
    let mut v: Vec<_> = kinds.into_iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1));
    for (k, n) in v {
        println!("  {n:>4} games: {k}");
    }
}
