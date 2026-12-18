//! Card text vs behaviour. `tools/text_spec.py` turns simple card text ("Draw 2.", "Deal 3 to a
//! unit at a battlefield.", "When you play me, give a unit +2 [S] this turn.") into expected,
//! measurable effects; this plays each card on a quiet board and measures what actually happened.
//! `python3 tools/text_spec.py > /tmp/text_spec.json && cargo run --release --example textcheck -- /tmp/text_spec.json`
use rb_engine::ai;
use rb_engine::*;
use serde_json::Value;

const BIG: &str = "Mountain Drake"; // vanilla 10 Might
const SMALL: &str = "Shipyard Skulker"; // vanilla 3 Might
const FRIEND: &str = "Vanguard Sergeant"; // vanilla 4 Might

struct Board {
    g: Game,
    big: u32,
    small: u32,
    friend: u32,
}

fn board() -> Board {
    let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["P0", "P1"], 11, Some(0));
    g.dispatch(0, Action::Mulligan(vec![])).unwrap();
    g.dispatch(1, Action::Mulligan(vec![])).unwrap();
    for p in 0..2 {
        g.players[p].base.clear();
        g.players[p].hand.clear();
        g.players[p].runes.clear();
    }
    for b in g.bfs.iter_mut() {
        b.units.clear();
        b.ctrl = None;
    }
    for d in Dom::ALL {
        for _ in 0..4 {
            let uid = g.uid();
            g.players[0].runes.push(Rune { uid, dom: d, exhausted: false });
        }
    }
    let put = |g: &mut Game, pi: usize, n: &str, d: Dest, ex: bool| {
        let uid = g.uid();
        let mut u = Unit::new(uid, Cid::named(n), pi);
        u.exhausted = ex;
        match d {
            Dest::Base => g.players[pi].base.push(u),
            Dest::Bf(i) => g.bfs[i].units.push(u),
        }
        uid
    };
    let friend = put(&mut g, 0, FRIEND, Dest::Bf(0), true);
    let big = put(&mut g, 1, BIG, Dest::Bf(1), false);
    let small = put(&mut g, 1, SMALL, Dest::Bf(1), false);
    g.bfs[0].ctrl = Some(0);
    g.bfs[1].ctrl = Some(1);
    Board { g, big, small, friend }
}

fn settle(g: &mut Game, want: Option<u32>) {
    for _ in 0..200 {
        if g.winner.is_some() {
            return;
        }
        if let Some(r) = g.pending_req().cloned() {
            // a unit's play trigger picks its target now: pick the one the test measures
            if let (Req::PickUnit { p, options, .. }, Some(w)) = (&r, want) {
                if options.contains(&w) {
                    let _ = g.answer(*p, Ans::Uid(Some(w)));
                    continue;
                }
            }
            let a = ai::ai_choose(g, &r);
            let _ = g.answer(r.player(), a);
            continue;
        }
        if g.chain.is_empty() && g.showdown.is_none() {
            return;
        }
        let Some(p) = g.priority else { return };
        let _ = g.dispatch(p, Action::Pass);
    }
}

fn run(spec: &Value) -> Result<(), String> {
    let name = spec["full"].as_str().unwrap();
    let Some(id) = Cid::find(name) else { return Err("not in the catalog".into()) };
    if !def(id).scripted {
        return Err("not scripted".into());
    }
    let mut b = board();
    let g = &mut b.g;
    let uid = g.uid();
    g.players[0].hand.push(Card { uid, id });
    let card = Card { uid, id };
    let info = g.play_info(0, &card, None);
    if !info.ok {
        return Err(format!("not playable: {}", info.reason));
    }
    let want = spec["target"].as_str();
    let tgt = match want {
        Some("enemy") => Some(b.big),
        Some("small") => Some(b.small),
        Some("friend") => Some(b.friend),
        _ => None,
    };
    let mut targets = vec![];
    if let Some(t) = &info.tg {
        let pick = tgt.filter(|x| t.options.contains(x)).or_else(|| t.options.first().copied());
        if let Some(p) = pick {
            targets.push(p);
        }
    }
    let target = targets.first().copied().or(if def(id).ctype == CType::Unit { tgt } else { None });
    let m0 = target.and_then(|t| g.unit(t).map(|u| g.might(u)));
    let (hand0, deck0, runes0, xp0, gear0) = (
        g.players[0].hand.len() as i32,
        g.players[0].deck.len() as i32,
        g.players[0].runes.len() as i32,
        g.players[0].xp,
        g.players[0].gear.len() as i32,
    );
    let units0: Vec<u32> = g.units().iter().map(|u| u.uid).collect();
    let loc = info.locs.as_ref().and_then(|l| l.iter().find(|d| **d == Dest::Base).or(l.first()).copied());
    let a = Action::Play {
        uid: Some(uid),
        from_hidden: None,
        loc,
        targets,
        accelerate: false,
        discount: false,
        discard_uid: None,
        sac: None,
    };
    g.dispatch(0, a).map_err(|e| format!("play refused: {e}"))?;
    settle(g, target);
    let mut errs = vec![];
    let played_unit = def(id).ctype == CType::Unit;
    let hand_base = hand0 - 1; // the card left the hand
    let mut drawn_expected = 0;
    for ch in spec["checks"].as_array().unwrap() {
        let k = ch[0].as_str().unwrap();
        let n = |i: usize| ch[i].as_i64().unwrap_or(0) as i32;
        let t = target.and_then(|t| g.unit(t).cloned());
        match k {
            "draw" => drawn_expected += n(1),
            "draw+channel" => {
                drawn_expected += n(1);
                let got = g.players[0].runes.len() as i32 - runes0;
                if got != n(2) {
                    errs.push(format!("channel {} but got {got}", n(2)));
                }
            }
            "dmg" => match &t {
                Some(u) => {
                    if u.damage != n(1) {
                        errs.push(format!("deal {} but the target has {} damage", n(1), u.damage));
                    }
                }
                None => {
                    if n(1) < 10 {
                        errs.push(format!("deal {}: the 10-Might target died", n(1)))
                    }
                }
            },
            "might" => match (&t, m0) {
                (Some(u), Some(m)) => {
                    let d = g.might(u) - m;
                    if d != n(1) {
                        errs.push(format!("Might {:+} but changed {d:+}", n(1)));
                    }
                }
                _ => errs.push("Might change: target gone".into()),
            },
            "kill" | "banish" | "bounce" => {
                if t.is_some() {
                    errs.push(format!("{k}: the target is still on the board"));
                }
            }
            "stun" => {
                if !t.as_ref().is_some_and(|u| u.stunned) {
                    errs.push("stun: target not stunned".into());
                }
            }
            "ready" => {
                if t.as_ref().is_none_or(|u| u.exhausted) {
                    errs.push("ready: target still exhausted".into());
                }
            }
            "buff" => {
                if !t.as_ref().is_some_and(|u| u.buff) {
                    errs.push("buff: no buff".into());
                }
            }
            "token" => {
                let tn = ch[1].as_str().unwrap();
                let (m, cnt) = (n(2), n(3));
                let new: Vec<Unit> =
                    g.units().into_iter().filter(|u| !units0.contains(&u.uid) && u.uid != uid).cloned().collect();
                let ok: Vec<&Unit> = new.iter().filter(|u| def(u.id).name == tn).collect();
                if ok.len() as i32 != cnt {
                    errs.push(format!("{cnt} {tn} token(s) expected, got {}", ok.len()));
                }
                for u in ok {
                    if g.might(u) != m {
                        errs.push(format!("{tn} token has {} Might, text says {m}", g.might(u)));
                    }
                }
            }
            "gold" => {
                let got = g.players[0].gear.len() as i32 - gear0;
                if got != 1 {
                    errs.push(format!("Gold token: {got} new gear"));
                }
            }
            "channel" => {
                let got = g.players[0].runes.len() as i32 - runes0;
                if got != n(1) {
                    errs.push(format!("channel {} but got {got}", n(1)));
                }
            }
            "xp" => {
                let got = g.players[0].xp - xp0;
                if got != n(1) {
                    errs.push(format!("gain {} XP but got {got}", n(1)));
                }
            }
            "burn" => {
                let got = deck0 - g.players[0].deck.len() as i32 - drawn_expected;
                if got != n(1) {
                    errs.push(format!("burn {} but the deck lost {got}", n(1)));
                }
            }
            _ => {}
        }
    }
    let drawn = g.players[0].hand.len() as i32 - hand_base;
    let bounced_back = spec["checks"].as_array().unwrap().iter().any(|c| c[0] == "bounce")
        && target.is_some_and(|t| g.players[0].hand.iter().any(|c| c.uid == t));
    if drawn - bounced_back as i32 != drawn_expected {
        errs.push(format!("draw {drawn_expected} but hand changed by {drawn}"));
    }
    if played_unit && g.unit(uid).is_none() && !spec["checks"].as_array().unwrap().iter().any(|c| c[0] == "kill") {
        errs.push("the unit itself isn't on the board".into());
    }
    if errs.is_empty() {
        Ok(())
    } else {
        Err(errs.join("; "))
    }
}

fn main() {
    let path = std::env::args().nth(1).unwrap_or_else(|| "/tmp/text_spec.json".into());
    let specs: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&path).expect("spec file")).unwrap();
    let (mut ok, mut bad) = (0, 0);
    for s in &specs {
        match std::panic::catch_unwind(|| run(s)) {
            Ok(Ok(())) => ok += 1,
            Ok(Err(e)) => {
                bad += 1;
                println!("✗ {}: {e}\n    text: {}", s["full"].as_str().unwrap(), s["text"].as_str().unwrap());
            }
            Err(_) => {
                bad += 1;
                println!("✗ {}: PANIC", s["full"].as_str().unwrap());
            }
        }
    }
    println!("\n{ok} match their text, {bad} to look at ({} specs)", specs.len());
}
