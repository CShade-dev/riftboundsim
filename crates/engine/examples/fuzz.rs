//! Robustness check for card scripts: AI-vs-AI games with random decks built from every scripted
//! card (legality ignored). Reports panics, stalled games and which cards were in them.
//! `cargo run --release --example fuzz -- [games] [seed] [only-this-substring]`
use rb_engine::ai::{play_out, Policy};
use rb_engine::*;
use std::panic;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let games: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(200);
    let seed0: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let only = args.get(3).cloned();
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
    println!("pool: {} cards, {} legends, {} battlefields", pool.len(), legends.len(), bfs.len());
    let focus: Vec<Cid> = match &only {
        Some(s) => pool.iter().copied().filter(|&c| def(c).name.to_lowercase().contains(&s.to_lowercase())).collect(),
        None => vec![],
    };
    let mut bad = 0;
    let mut stalls = 0;
    panic::set_hook(Box::new(|_| {}));
    let pick: Option<u64> = std::env::var("FUZZ_GAME").ok().and_then(|v| v.parse().ok());
    for gi in 0..games {
        let mut s = seed0.wrapping_mul(1_000_003).wrapping_add(gi * 7919);
        let mut rnd = |n: usize| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s % n as u64) as usize
        };
        let mut mk = |name: &str| {
            let mut main: Vec<(Cid, usize)> = vec![];
            for &f in &focus {
                main.push((f, 3));
            }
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
        let decks = [mk("A"), mk("B")];
        if pick.is_some_and(|p| p != gi) {
            continue;
        }
        let names: Vec<String> = decks.iter().flat_map(|d| d.main.iter().map(|x| def(x.0).name.to_string())).collect();
        // FUZZ_PROGRESS=1: each game's number and time on stderr (to find a game that never ends)
        if std::env::var("FUZZ_PROGRESS").is_ok() {
            eprintln!(
                "game {gi} at {:?}",
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
            );
        }
        let r = panic::catch_unwind(|| {
            let mut g = Game::with_decks(decks.clone(), ["P1", "P2"], gi, None);
            let p = Policy::default();
            let p0 = Policy::default();
            let w = play_out(&mut g, [&p, &p], 20000);
            if pick.is_some() {
                for l in g.log.iter().rev().take(40).collect::<Vec<_>>().into_iter().rev() {
                    println!("  {}", l.text);
                }
                println!("pending: {:?}", g.pending_req());
                println!("chain: {:?}", g.chain.iter().map(|c| c.name.clone()).collect::<Vec<_>>());
                println!(
                    "prio {:?} step {:?} phase {:?} active {} sd {:?}",
                    g.priority,
                    g.step,
                    g.phase,
                    g.active,
                    g.showdown.is_some()
                );
                if let Some(p) = g.priority {
                    let a = rb_engine::ai::ai_act_with(&g, p, &p0);
                    {
                        let mut g2 = g.clone();
                        let r = g2.dispatch(p, a.clone());
                        println!(
                            "ai wants {:?} {:?} -> {:?} pending {:?}",
                            a,
                            if let Action::Play { uid: Some(u), .. } = &a {
                                g.find_card(*u).map(|c| def(c).name)
                            } else {
                                None
                            },
                            r,
                            g2.pending_req()
                        );
                        for l in g2.log.iter().rev().take(5) {
                            println!("   {}", l.text);
                        }
                        let r2 = g2.answer(1, Ans::Uid(Some(90)));
                        println!("answer -> {:?} pending {:?}", r2, g2.pending_req());
                        for l in g2.log.iter().rev().take(4) {
                            println!("   {}", l.text);
                        }
                    }
                    println!(
                        "endturn: {:?} pass: {:?}",
                        g.clone().dispatch(p, Action::EndTurn),
                        g.clone().dispatch(p, Action::Pass)
                    );
                }
            }
            (w, g.turn_num, g.log.iter().rev().take(6).map(|l| l.text.clone()).collect::<Vec<_>>())
        });
        match r {
            Err(e) => {
                bad += 1;
                let msg = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                println!("game {gi}: PANIC {msg}\n   cards: {}", names.join(", "));
            }
            Ok((None, t, log)) => {
                stalls += 1;
                if stalls <= 5 {
                    println!("game {gi}: stalled at turn {t}; last log: {}", log.join(" | "));
                }
            }
            Ok(_) => {}
        }
    }
    println!("{games} games: {bad} panics, {stalls} stalled");
}
