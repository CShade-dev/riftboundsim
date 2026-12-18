//! Card-by-card smoke test. For every card:
//!  - units, spells, gear: put it in hand with plenty of runes and a populated board, play it with
//!    each sensible choice of targets, let everything resolve, and check the game invariants;
//!  - units, gear, legends: use each activated ability once;
//!  - battlefields: swap one in and let the AIs play three turns over it.
//!
//! `cargo run --release --example cardcheck -- [name-substring]`
use rb_engine::ai::{self, Policy};
use rb_engine::*;
use std::panic;

fn base_game(seed: u64) -> Game {
    let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["P0", "P1"], seed, Some(0));
    g.dispatch(0, Action::Mulligan(vec![])).unwrap();
    g.dispatch(1, Action::Mulligan(vec![])).unwrap();
    for p in 0..2 {
        for d in Dom::ALL {
            for _ in 0..3 {
                let uid = g.uid();
                g.players[p].runes.push(Rune { uid, dom: d, exhausted: false });
            }
        }
    }
    // a populated board: friendly and enemy units at base and at battlefields, cards in trash
    let put = |g: &mut Game, pi: usize, n: &str, d: Dest| {
        let uid = g.uid();
        let mut u = Unit::new(uid, Cid::named(n), pi);
        u.exhausted = false;
        match d {
            Dest::Base => g.players[pi].base.push(u),
            Dest::Bf(i) => g.bfs[i].units.push(u),
        }
    };
    put(&mut g, 0, "Eager Apprentice", Dest::Base);
    put(&mut g, 0, "Daring Poro", Dest::Base);
    put(&mut g, 0, "Riptide Rex", Dest::Bf(0));
    put(&mut g, 1, "Eager Apprentice", Dest::Base);
    put(&mut g, 1, "Riptide Rex", Dest::Bf(1));
    put(&mut g, 1, "Daring Poro", Dest::Bf(1));
    g.bfs[0].ctrl = Some(0);
    g.bfs[1].ctrl = Some(1);
    for p in 0..2 {
        for n in ["Eager Apprentice", "Falling Star", "Daring Poro"] {
            let uid = g.uid();
            g.players[p].trash.push(Card { uid, id: Cid::named(n) });
        }
    }
    g
}

/// Answer prompts with the AI and pass until nothing is left to resolve. False if it didn't settle.
fn settle(g: &mut Game) -> bool {
    for _ in 0..400 {
        if g.winner.is_some() {
            return true;
        }
        if let Some(r) = g.pending_req().cloned() {
            let a = ai::ai_choose(g, &r);
            if g.answer(r.player(), a).is_err() {
                return false;
            }
            continue;
        }
        if g.chain.is_empty() && g.showdown.is_none() {
            return true;
        }
        let Some(p) = g.priority else { return false };
        if g.dispatch(p, Action::Pass).is_err() {
            return false;
        }
    }
    false
}

/// Target choices worth trying: enemies first, friends first, and both ends of the list.
fn target_sets(g: &Game, t: &TgInfo) -> Vec<Vec<u32>> {
    let n = t.n.max(t.min).max(1).min(t.options.len());
    let mut enemy: Vec<u32> = t.options.clone();
    enemy.sort_by_key(|u| g.unit(*u).map_or(2, |x| if x.ctrl == 1 { 0 } else { 1 }));
    let mut friend: Vec<u32> = t.options.clone();
    friend.sort_by_key(|u| g.unit(*u).map_or(2, |x| if x.ctrl == 0 { 0 } else { 1 }));
    let mut rev = t.options.clone();
    rev.reverse();
    let mut v: Vec<Vec<u32>> = vec![];
    for l in [enemy, friend, t.options.clone(), rev] {
        let s: Vec<u32> = l.into_iter().take(n).collect();
        if !v.contains(&s) {
            v.push(s);
        }
    }
    if t.min == 0 {
        v.push(vec![]);
    }
    v
}

#[derive(Default)]
struct Report {
    ok: u32,
    not_playable: Vec<(String, String)>,
    failed: Vec<(String, String)>,
}

fn check_after(g: &Game, c0: usize, name: &str, what: &str, rep: &mut Report) -> bool {
    let v: Vec<String> = qa::check(g, c0).into_iter().filter(|m| !m.ends_with(" runes")).collect(); // the test setup gives extra runes
    if !v.is_empty() {
        rep.failed.push((name.into(), format!("{what}: {}", v.join("; "))));
        return false;
    }
    true
}

fn try_card(id: Cid, rep: &mut Report) {
    let d = def(id);
    let mut g = base_game(id.0 as u64);
    let uid = g.uid();
    g.players[0].hand.push(Card { uid, id });
    let mut info = g.play_info(0, &Card { uid, id }, None);
    if !info.ok && info.reason.contains("No valid targets") {
        // a richer board: gear on both sides, and a spell of ours on the chain to respond to
        let gears: Vec<Cid> = defs()
            .iter()
            .filter(|x| x.ctype == CType::Gear && !x.token && x.scripted && !x.kw.deploy)
            .map(|x| x.id)
            .take(2)
            .collect();
        for (p, gid) in [(0usize, gears[0]), (1, gears[1])] {
            let u = g.uid();
            g.players[p].gear.push(Gear {
                uid: u,
                id: gid,
                owner: p,
                ctrl: p,
                exhausted: false,
                temporary: false,
                attached: None,
                at: None,
                empowered: false,
            });
        }
        let fs = g.uid();
        g.players[0].hand.push(Card { uid: fs, id: Cid::named("Falling Star") });
        let tgt = g.bfs[1].units[0].uid;
        let _ = g.dispatch(
            0,
            Action::Play {
                uid: Some(fs),
                from_hidden: None,
                loc: None,
                targets: vec![tgt],
                accelerate: false,
                discount: false,
                discard_uid: None,
                sac: None,
            },
        );
        info = g.play_info(0, &Card { uid, id }, None);
    }
    let c0 = qa::card_count(&g);
    if !info.ok {
        rep.not_playable.push((d.name.to_string(), info.reason.clone()));
        return;
    }
    let sets = match &info.tg {
        Some(t) => target_sets(&g, t),
        None => vec![vec![]],
    };
    let locs: Vec<Option<Dest>> = match &info.locs {
        Some(l) if !l.is_empty() => l.iter().take(2).map(|x| Some(*x)).collect(),
        _ => vec![None],
    };
    let sacs: Vec<Option<u32>> = match &info.sac {
        Some(s) if !s.is_empty() => vec![None, Some(s[0])],
        _ => vec![None],
    };
    let discards: Vec<Option<u32>> =
        if info.discard_opts.is_empty() { vec![None] } else { vec![None, Some(info.discard_opts[0])] };
    let mut errs = vec![];
    for targets in &sets {
        for loc in &locs {
            for sac in &sacs {
                for dis in &discards {
                    let mut t = g.clone();
                    let a = Action::Play {
                        uid: Some(uid),
                        from_hidden: None,
                        loc: *loc,
                        targets: targets.clone(),
                        accelerate: false,
                        discount: info.must_discount,
                        discard_uid: *dis,
                        sac: *sac,
                    };
                    match t.dispatch(0, a) {
                        Err(e) => errs.push(e),
                        Ok(()) => {
                            if !settle(&mut t) {
                                rep.failed.push((d.name.into(), "play didn't resolve (stuck prompt or chain)".into()));
                                return;
                            }
                            if t.players[0].hand.iter().any(|c| c.uid == uid) {
                                rep.failed.push((d.name.into(), "still in hand after being played".into()));
                                return;
                            }
                            if check_after(&t, c0, d.name, "after play", rep) {
                                rep.ok += 1;
                            }
                            // and its activated abilities, if it's now on the board
                            abilities(&mut t, uid, d.name, c0, rep);
                            return;
                        }
                    }
                }
            }
        }
    }
    rep.failed.push((
        d.name.into(),
        format!("playable, but every attempt was refused: {}", errs.first().cloned().unwrap_or_default()),
    ));
}

fn abilities(g: &mut Game, src: u32, name: &str, c0: usize, rep: &mut Report) {
    if let Some(u) = g.unit_mut(src) {
        u.exhausted = false;
    }
    for e in g.abilities_of(src) {
        if e.ab.mana {
            continue;
        }
        let mut t = g.clone();
        if let Some(u) = t.unit_mut(src) {
            u.exhausted = false;
        }
        let info = match t.ability_info(0, &e) {
            Ok(i) => i,
            Err(_) => continue,
        }; // not usable right now: fine
        let sets = match &info {
            Some(ti) => target_sets(&t, ti),
            None => vec![vec![]],
        };
        let mut done = false;
        let mut last = String::new();
        for targets in sets {
            let mut s = t.clone();
            match s.dispatch(0, Action::Ability { payer: e.payer, src: e.src, idx: e.idx, targets }) {
                Err(er) => last = er,
                Ok(()) => {
                    if !settle(&mut s) {
                        rep.failed.push((name.into(), format!("ability \"{}\" didn't resolve", e.ab.label)));
                    } else {
                        check_after(&s, c0, name, &format!("after ability \"{}\"", e.ab.label), rep);
                    }
                    done = true;
                    break;
                }
            }
        }
        if !done {
            rep.failed.push((name.into(), format!("ability \"{}\" looked usable but was refused: {last}", e.ab.label)));
        }
    }
}

fn try_legend(id: Cid, rep: &mut Report) {
    let d = def(id);
    let mut g = base_game(id.0 as u64);
    g.players[0].legend.id = id;
    let c0 = qa::card_count(&g);
    let l = g.players[0].legend.uid;
    abilities(&mut g, l, d.name, c0, rep);
    rep.ok += 1;
}

fn try_battlefield(id: Cid, rep: &mut Report) {
    let d = def(id);
    let mut g = base_game(id.0 as u64);
    g.bfs[0].id = id;
    let c0 = qa::card_count(&g);
    let p = Policy::default();
    let t0 = g.turn_num;
    let mut steps = 0;
    while g.winner.is_none() && g.turn_num < t0 + 6 && steps < 3000 {
        if !ai::ai_step_with(&mut g, [&p, &p]) {
            rep.failed.push((d.name.into(), "AIs got stuck playing over it".into()));
            return;
        }
        steps += 1;
        if g.pending.is_none() {
            let v: Vec<String> = qa::check(&g, c0).into_iter().filter(|m| !m.ends_with(" runes")).collect();
            if !v.is_empty() {
                rep.failed.push((d.name.into(), v.join("; ")));
                return;
            }
        }
    }
    rep.ok += 1;
}

fn main() {
    let only = std::env::args().nth(1).map(|s| s.to_lowercase());
    panic::set_hook(Box::new(|_| {}));
    let mut rep = Report::default();
    let mut n = 0;
    for d in defs() {
        if d.token || !d.scripted {
            continue;
        }
        if let Some(o) = &only {
            if !d.name.to_lowercase().contains(o) {
                continue;
            }
        }
        n += 1;
        let id = d.id;
        let r = panic::catch_unwind(panic::AssertUnwindSafe(|| {
            let mut r2 = Report::default();
            match d.ctype {
                CType::Legend => try_legend(id, &mut r2),
                CType::Battlefield => try_battlefield(id, &mut r2),
                CType::Unit | CType::Spell | CType::Gear => try_card(id, &mut r2),
                _ => r2.ok += 1,
            }
            r2
        }));
        match r {
            Ok(r2) => {
                rep.ok += r2.ok;
                rep.not_playable.extend(r2.not_playable);
                rep.failed.extend(r2.failed);
            }
            Err(e) => {
                let msg = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                rep.failed.push((d.name.into(), format!("PANIC {msg}")));
            }
        }
    }
    println!(
        "{n} cards checked: {} clean, {} not playable in the test setup, {} problems\n",
        rep.ok,
        rep.not_playable.len(),
        rep.failed.len()
    );
    for (nm, why) in &rep.failed {
        println!("PROBLEM  {nm}: {why}");
    }
    let mut reasons: std::collections::HashMap<String, Vec<String>> = Default::default();
    for (nm, why) in &rep.not_playable {
        reasons.entry(why.clone()).or_default().push(nm.clone());
    }
    let mut rv: Vec<_> = reasons.into_iter().collect();
    rv.sort_by_key(|x| std::cmp::Reverse(x.1.len()));
    println!();
    for (why, ns) in rv {
        println!("not playable ({}): {why}\n    {}", ns.len(), ns.join(", "));
    }
}
