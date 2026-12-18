//! "Shown as playable, then refused": during AI-vs-AI games, at every point where a player has
//! priority, try every card, ability, move and hide the engine says is available (on a copy of the
//! game) and report the ones `dispatch` then rejects. In the app these are buttons that light up and
//! then do nothing.
//! `cargo run --release --example offerfuzz -- [games] [seed]`
use rb_engine::ai::{ai_step_with, Level, Policy};
use rb_engine::*;
use std::collections::HashMap;
use std::panic;

fn first_targets(t: &Option<TgInfo>) -> Vec<u32> {
    match t {
        Some(t) => t.options.iter().take(t.n.max(t.min)).copied().collect(),
        None => vec![],
    }
}

fn probe(g: &Game, p: usize, out: &mut HashMap<String, (u32, String)>) {
    // trash cards the engine can't play from there come back as "Card not found": not offered in the app
    let mut note = |k: String, why: String| {
        if why == "Card not found" {
            return;
        }
        let e = out.entry(k).or_insert((0, why));
        e.0 += 1;
    };
    // cards in hand, in the trash (Flow and friends) and face down
    let mut cards: Vec<(Card, Option<usize>)> = g.players[p].hand.iter().map(|c| (c.clone(), None)).collect();
    cards.extend(g.players[p].trash.iter().map(|c| (c.clone(), None)));
    for (i, b) in g.bfs.iter().enumerate() {
        if let Some(f) = &b.facedown {
            if f.owner == p {
                cards.push((f.card.clone(), Some(i)));
            }
        }
    }
    for (c, hid) in cards {
        let info = g.play_info(p, &c, hid);
        if !info.ok {
            continue;
        }
        let loc = info.locs.as_ref().and_then(|l| l.first().copied());
        let disc = info.must_discount;
        let a = Action::Play {
            uid: if hid.is_some() { None } else { Some(c.uid) },
            from_hidden: hid,
            loc,
            targets: first_targets(&info.tg),
            accelerate: false,
            discount: disc,
            discard_uid: if disc { info.discard_opts.first().copied() } else { None },
            sac: info.sac.as_ref().and_then(|s| s.first().copied()),
        };
        let mut h = g.clone();
        if let Err(e) = h.dispatch(p, a) {
            note(format!("play {}{}", def(c.id).name, if hid.is_some() { " (hidden)" } else { "" }), e.to_string());
        }
        // the accelerated version, when offered
        if info.can_accel {
            let a = Action::Play {
                uid: if hid.is_some() { None } else { Some(c.uid) },
                from_hidden: hid,
                loc,
                targets: first_targets(&info.tg),
                accelerate: true,
                discount: disc,
                discard_uid: if disc { info.discard_opts.first().copied() } else { None },
                sac: info.sac.as_ref().and_then(|s| s.first().copied()),
            };
            let mut h = g.clone();
            if let Err(e) = h.dispatch(p, a) {
                note(format!("accelerate {}", def(c.id).name), e.to_string());
            }
        }
        if info.can_discount && !disc {
            let a = Action::Play {
                uid: if hid.is_some() { None } else { Some(c.uid) },
                from_hidden: hid,
                loc,
                targets: first_targets(&info.tg),
                accelerate: false,
                discount: true,
                discard_uid: info.discard_opts.first().copied(),
                sac: info.sac.as_ref().and_then(|s| s.first().copied()),
            };
            let mut h = g.clone();
            if let Err(e) = h.dispatch(p, a) {
                note(format!("extra cost {}", def(c.id).name), e.to_string());
            }
        }
        // every offered location
        if let Some(locs) = &info.locs {
            for l in locs.iter().skip(1) {
                let a = Action::Play {
                    uid: if hid.is_some() { None } else { Some(c.uid) },
                    from_hidden: hid,
                    loc: Some(*l),
                    targets: first_targets(&info.tg),
                    accelerate: false,
                    discount: disc,
                    discard_uid: if disc { info.discard_opts.first().copied() } else { None },
                    sac: info.sac.as_ref().and_then(|s| s.first().copied()),
                };
                let mut h = g.clone();
                if let Err(e) = h.dispatch(p, a) {
                    note(format!("play {} to {:?}", def(c.id).name, l), e.to_string());
                }
            }
        }
    }
    // activated abilities on everything the player controls
    let mut srcs: Vec<u32> = g.units().iter().filter(|u| u.ctrl == p).map(|u| u.uid).collect();
    srcs.extend(g.players[p].gear.iter().filter(|x| x.ctrl == p).map(|x| x.uid));
    srcs.push(g.players[p].legend.uid);
    for s in srcs {
        for e in g.abilities_of(s) {
            let Ok(tg) = g.ability_info(p, &e) else { continue };
            let a = Action::Ability { payer: e.payer, src: e.src, idx: e.idx, targets: first_targets(&tg) };
            let mut h = g.clone();
            if let Err(err) = h.dispatch(p, a) {
                // OFFER_DUMP=1: the position behind each refused ability
                if std::env::var("OFFER_DUMP").is_ok() {
                    let pl = &g.players[p];
                    println!(
                        "REFUSED ability {} #{} on {} ({err}): runes {:?} pool {:?} energy-left? log: {}",
                        def(e.src_id).name,
                        e.idx,
                        g.name_of(e.payer),
                        pl.runes.iter().map(|r| (r.dom, r.exhausted)).collect::<Vec<_>>(),
                        (pl.pool_e, pl.pool_p, &pl.pool_dom),
                        g.log.iter().rev().take(6).map(|l| l.text.clone()).collect::<Vec<_>>().join(" | ")
                    );
                }
                note(format!("ability {} #{} ({})", def(e.src_id).name, e.idx, e.ab.label), err.to_string());
            }
        }
    }
    // standard moves
    for u in g.movable_units(p) {
        let mut dests = vec![Dest::Base];
        dests.extend((0..g.bfs.len()).map(Dest::Bf));
        for d in dests {
            if g.can_move_to(u, d) {
                let mut h = g.clone();
                if let Err(e) = h.dispatch(p, Action::Move { uids: vec![u], dest: d }) {
                    note(format!("move {} to {:?}", g.name_of(u), d), e.to_string());
                }
            }
        }
    }
    // hides
    for c in g.players[p].hand.clone() {
        if let Ok(bfs) = g.hide_info(p, &c) {
            for b in bfs {
                let mut h = g.clone();
                if let Err(e) = h.dispatch(p, Action::Hide { uid: c.uid, bf: b }) {
                    note(format!("hide {}", def(c.id).name), e.to_string());
                }
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let games: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(40);
    let seed0: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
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
    let mut out: HashMap<String, (u32, String)> = HashMap::new();
    let mut probes = 0u64;
    let mut panics = 0;
    for gi in 0..games {
        let mut s = seed0.wrapping_mul(1_000_003).wrapping_add(gi * 7919) | 1;
        let mut rnd = |n: usize| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s % n as u64) as usize
        };
        let decks = if gi % 2 == 0 {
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
        let r = panic::catch_unwind(panic::AssertUnwindSafe(|| {
            let mut g = Game::with_decks(decks.clone(), ["P1", "P2"], gi ^ seed0, None);
            let a = Policy::new(Level::Normal);
            let mut steps = 0;
            while g.winner.is_none() && steps < 4000 {
                if g.pending.is_none() {
                    if let Some(p) = g.priority {
                        probe(&g, p, &mut out);
                        probes += 1;
                    }
                }
                if !ai_step_with(&mut g, [&a, &a]) {
                    break;
                }
                steps += 1;
            }
        }));
        if r.is_err() {
            panics += 1;
        }
    }
    let mut v: Vec<_> = out.into_iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1 .0));
    for (k, (n, why)) in &v {
        println!("{n:5}  {k}: {why}");
    }
    println!("\n{} distinct offered-but-refused actions over {probes} decision points, {panics} panics", v.len());
}
