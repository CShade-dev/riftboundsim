//! XP, Hunt and Level (Unleashed): every XP card against its text, and the rules around them
//! (Dec 17, 2026 QA round). XP is a resource: gained by Hunt (when a unit with Hunt conquers or
//! holds), by "gain N XP" and by combats won; spent as costs; and Level N is on while you have N+.
use rb_engine::script::K;
use rb_engine::*;

fn fresh() -> Game {
    let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 7, Some(0));
    g.dispatch(0, Action::Mulligan(vec![])).unwrap();
    g.dispatch(1, Action::Mulligan(vec![])).unwrap();
    clear(&mut g);
    g
}
fn clear(g: &mut Game) {
    for p in 0..g.players.len() {
        g.players[p].base.clear();
        g.players[p].hand.clear();
        g.players[p].gear.clear();
        g.players[p].runes.clear();
        g.players[p].xp = 0;
    }
    for b in g.bfs.iter_mut() {
        b.units.clear();
        b.ctrl = None;
    }
}
fn n(s: &str) -> Cid {
    Cid::named(s)
}
/// Plenty of runes of every domain.
fn rich(g: &mut Game, pi: usize) {
    for d in [Dom::Fury, Dom::Calm, Dom::Mind, Dom::Body, Dom::Chaos, Dom::Order] {
        for _ in 0..3 {
            let uid = g.uid();
            g.players[pi].runes.push(Rune { uid, dom: d, exhausted: false });
        }
    }
}
fn give(g: &mut Game, pi: usize, name: &str) -> u32 {
    let uid = g.uid();
    g.players[pi].hand.push(Card { uid, id: n(name) });
    uid
}
fn unit_at(g: &mut Game, pi: usize, name: &str, dest: Dest) -> u32 {
    let uid = g.uid();
    let mut u = Unit::new(uid, n(name), pi);
    u.exhausted = false;
    match dest {
        Dest::Base => g.players[pi].base.push(u),
        Dest::Bf(i) => g.bfs[i].units.push(u),
    }
    uid
}
fn gear(g: &mut Game, pi: usize, name: &str) -> u32 {
    let uid = g.uid();
    g.players[pi].gear.push(Gear {
        uid,
        id: n(name),
        owner: pi,
        ctrl: pi,
        exhausted: false,
        temporary: false,
        attached: None,
        at: None,
        empowered: false,
    });
    uid
}
fn play(uid: u32, loc: Option<Dest>, targets: Vec<u32>, extra: bool) -> Action {
    Action::Play {
        uid: Some(uid),
        from_hidden: None,
        loc,
        targets,
        accelerate: false,
        discount: extra,
        discard_uid: None,
        sac: None,
    }
}
/// Pass and answer prompts (the AI answers, or `pick` for a pick-a-unit prompt) until nothing is left.
fn settle_with(g: &mut Game, pick: Option<u32>) {
    for _ in 0..120 {
        if g.winner.is_some() {
            break;
        }
        if let Some(r) = g.pending_req().cloned() {
            let a = match (&r, pick) {
                (Req::PickUnit { options, .. }, Some(x)) if options.contains(&x) => Ans::Uid(Some(x)),
                _ => ai::ai_choose(g, &r),
            };
            g.answer(r.player(), a).unwrap();
            continue;
        }
        if g.chain.is_empty() && g.showdown.is_none() {
            break;
        }
        let p = g.priority.unwrap();
        g.dispatch(p, Action::Pass).unwrap();
    }
}
fn settle(g: &mut Game) {
    settle_with(g, None)
}
fn to_my_turn(g: &mut Game) {
    for _ in 0..400 {
        if g.winner.is_some() {
            return;
        }
        if g.active == 0 && g.step == Step::Main && g.chain.is_empty() && g.pending.is_none() && g.showdown.is_none() {
            return;
        }
        if let Some(r) = g.pending_req().cloned() {
            let a = ai::ai_choose(g, &r);
            g.answer(r.player(), a).unwrap();
            continue;
        }
        let p = g.priority.unwrap();
        let a = if !g.chain.is_empty() || g.showdown.is_some() { Action::Pass } else { Action::EndTurn };
        g.dispatch(p, a).unwrap();
    }
}
fn might(g: &Game, u: u32) -> i32 {
    g.might(g.unit(u).unwrap())
}
fn has(g: &Game, u: (u32,), k: K) -> bool {
    g.kw_n(g.unit(u.0).unwrap(), k) > 0
}
/// Kill a unit as the rules do (deathknells and "when a unit dies" fire).
fn kill(g: &mut Game, u: u32) {
    g.debug_kill(u);
}
fn ability(g: &Game, payer: u32, label: &str) -> AbEntry {
    g.abilities_of(payer).into_iter().find(|e| e.ab.label.contains(label)).unwrap_or_else(|| {
        panic!(
            "no '{label}' on {payer}: {:?}",
            g.abilities_of(payer).iter().map(|e| e.ab.label.clone()).collect::<Vec<_>>()
        )
    })
}
fn use_ab(g: &mut Game, pi: usize, e: &AbEntry, targets: Vec<u32>) -> Result<(), String> {
    let r = g.dispatch(pi, Action::Ability { payer: e.payer, src: e.src, idx: e.idx, targets });
    if r.is_ok() {
        settle(g);
    }
    r
}

// ------------------------------------------------------------------ Hunt

#[test]
fn hunt_gains_xp_when_its_unit_conquers() {
    let mut g = fresh();
    let h = unit_at(&mut g, 0, "Gemhand Hunter", Dest::Base);
    g.dispatch(0, Action::Move { uids: vec![h], dest: Dest::Bf(0) }).unwrap();
    settle(&mut g);
    assert_eq!(g.bfs[0].ctrl, Some(0));
    assert_eq!(g.players[0].xp, 1, "Hunt: conquer gives 1 XP");
    assert!(g.players[0].xp_gained, "Hunt XP counts as XP gained this turn");
}
#[test]
fn hunt_gains_xp_when_its_unit_holds() {
    let mut g = fresh();
    unit_at(&mut g, 0, "Voracious Gromp", Dest::Bf(0));
    g.bfs[0].ctrl = Some(0);
    g.dispatch(0, Action::EndTurn).unwrap();
    to_my_turn(&mut g);
    assert_eq!(g.players[0].xp, 3, "Hunt 3: hold gives 3 XP");
}
#[test]
fn hunt_values_add_up_and_only_units_there_count() {
    let mut g = fresh();
    let a = unit_at(&mut g, 0, "Voracious Gromp", Dest::Base);
    let b = unit_at(&mut g, 0, "Mosstomper", Dest::Base);
    unit_at(&mut g, 0, "Gemhand Hunter", Dest::Base); // stays home: no XP from it
    g.dispatch(0, Action::Move { uids: vec![a, b], dest: Dest::Bf(0) }).unwrap();
    settle(&mut g);
    assert_eq!(g.players[0].xp, 5, "Hunt 3 + Hunt 2 at the battlefield conquered; the Hunter at base adds nothing");
}
#[test]
fn hunt_keywords_are_read_from_the_cards() {
    for (name, h) in [
        ("Scorchclaw", 2),
        ("Herald of Spring", 1),
        ("Wuju Apprentice", 1),
        ("Mosstomper", 2),
        ("Gustwalker", 2),
        ("Gemhand Hunter", 1),
        ("Voracious Gromp", 3),
        ("Crowd Favorite", 1),
        ("Master Yi, Tempered", 2),
        ("Arachnoid Horror", 2),
        ("Kha'Zix, Evolving Hunter", 1),
        ("Enthralling Protector", 1),
    ] {
        assert_eq!(def(n(name)).kw.hunt, h, "{name}");
    }
}
#[test]
fn wily_newtfish_sees_xp_from_any_source() {
    // Hunt
    let mut g = fresh();
    let w = unit_at(&mut g, 0, "Wily Newtfish", Dest::Base);
    let base = might(&g, w);
    let h = unit_at(&mut g, 0, "Gemhand Hunter", Dest::Base);
    g.dispatch(0, Action::Move { uids: vec![h], dest: Dest::Bf(0) }).unwrap();
    settle(&mut g);
    assert_eq!(might(&g, w), base + 1, "+1 Might after Hunt XP");
    assert!(has(&g, (w,), K::Ganking), "and Ganking");
    // a combat won (Grim Resolve)
    let mut g = fresh();
    rich(&mut g, 0);
    let w = unit_at(&mut g, 0, "Wily Newtfish", Dest::Base);
    let a = unit_at(&mut g, 0, "Mosstomper", Dest::Base);
    let e = unit_at(&mut g, 1, "Stalwart Poro", Dest::Bf(0));
    g.bfs[0].ctrl = Some(1);
    let gr = give(&mut g, 0, "Grim Resolve");
    g.dispatch(0, play(gr, None, vec![a], false)).unwrap();
    settle(&mut g);
    g.dispatch(0, Action::Move { uids: vec![a], dest: Dest::Bf(0) }).unwrap();
    settle(&mut g);
    assert!(g.unit(e).is_none(), "the Poro dies");
    assert!(g.players[0].xp >= 2, "Grim Resolve: 2 XP for the combat won (plus Hunt)");
    assert!(g.players[0].xp_gained);
    assert_eq!(might(&g, w), base + 1);
    // and not before any XP this turn, and not next turn
    let mut g = fresh();
    let w = unit_at(&mut g, 0, "Wily Newtfish", Dest::Base);
    g.players[0].xp = 9;
    assert_eq!(might(&g, w), base, "having XP isn't gaining it this turn");
}

// ------------------------------------------------------------------ Level: on while you have N+ XP

#[test]
fn level_turns_on_at_the_threshold_and_off_when_spent() {
    let mut g = fresh();
    rich(&mut g, 0);
    let h = unit_at(&mut g, 0, "Gemhand Hunter", Dest::Base);
    let base = def(n("Gemhand Hunter")).might;
    g.players[0].xp = 5;
    assert_eq!(might(&g, h), base);
    g.players[0].xp = 6;
    assert_eq!(might(&g, h), base + 1, "Level 6: +1 Might");
    // spend below 6 and it's off again
    let c = unit_at(&mut g, 0, "Crowd Favorite", Dest::Base);
    {
        let e = ability(&g, c, "Buff");
        use_ab(&mut g, 0, &e, vec![])
    }
    .unwrap();
    assert_eq!(g.players[0].xp, 4);
    assert_eq!(might(&g, h), base, "4 XP: Level 6 is off");
}
#[test]
fn level_follows_the_controller() {
    let mut g = fresh();
    let h = unit_at(&mut g, 1, "Gemhand Hunter", Dest::Base);
    g.players[0].xp = 6;
    g.players[1].xp = 0;
    assert_eq!(might(&g, h), def(n("Gemhand Hunter")).might, "the opponent's XP doesn't count for my unit");
    g.players[1].xp = 6;
    assert_eq!(might(&g, h), def(n("Gemhand Hunter")).might + 1);
}
#[test]
fn level_3_bodies() {
    let mut g = fresh();
    let m = unit_at(&mut g, 0, "Mosstomper", Dest::Base);
    let gw = unit_at(&mut g, 0, "Gustwalker", Dest::Base);
    let sc = unit_at(&mut g, 0, "Scorchclaw", Dest::Base);
    g.players[0].xp = 2;
    assert!(!has(&g, (m,), K::Deflect(1)) && !has(&g, (gw,), K::Ganking));
    let (m0, g0, s0) = (might(&g, m), might(&g, gw), might(&g, sc));
    g.players[0].xp = 3;
    assert_eq!((might(&g, m), might(&g, gw), might(&g, sc)), (m0 + 1, g0 + 1, s0 + 1), "Level 3: +1 Might each");
    assert!(has(&g, (m,), K::Deflect(1)), "Mosstomper: Deflect");
    assert!(has(&g, (gw,), K::Ganking), "Gustwalker: Ganking");
}
#[test]
fn scorchclaw_and_bandle_soldier_enter_ready_at_level_3() {
    for (name, xp, ready) in
        [("Scorchclaw", 3, true), ("Scorchclaw", 2, false), ("Bandle Soldier", 3, true), ("Bandle Soldier", 2, false)]
    {
        let mut g = fresh();
        rich(&mut g, 0);
        g.players[0].xp = xp;
        let c = give(&mut g, 0, name);
        g.dispatch(0, play(c, Some(Dest::Base), vec![], false)).unwrap();
        settle(&mut g);
        let u = g.players[0].base.iter().find(|u| u.id == n(name)).expect("played");
        assert_eq!(!u.exhausted, ready, "{name} at {xp} XP");
    }
}
#[test]
fn level_11_and_6_bodies() {
    let mut g = fresh();
    let t = unit_at(&mut g, 0, "Targonian Visionary", Dest::Base);
    let y = unit_at(&mut g, 0, "Master Yi, Tempered", Dest::Base);
    let t0 = might(&g, t);
    g.players[0].xp = 10;
    assert_eq!(might(&g, t), t0);
    assert!(has(&g, (y,), K::Ganking), "10 XP is past Level 6");
    g.players[0].xp = 11;
    assert_eq!(might(&g, t), t0 + 4, "Targonian Visionary: Level 11 +4");
    g.players[0].xp = 5;
    assert!(!has(&g, (y,), K::Ganking) && !has(&g, (y,), K::Deflect(1)));
    g.players[0].xp = 6;
    assert!(
        has(&g, (y,), K::Ganking) && has(&g, (y,), K::Deflect(1)),
        "Master Yi, Tempered: Level 6 Deflect and Ganking"
    );
}
#[test]
fn master_yi_unstoppable_costs_less_at_each_level() {
    // 12 energy, then [2][C], [4][C][C], [6][C][C][C] less
    for (xp, e) in [(0, 12), (3, 10), (6, 8), (11, 6), (16, 6)] {
        let mut g = fresh();
        g.players[0].xp = xp;
        let c = give(&mut g, 0, "Master Yi, Unstoppable");
        assert_eq!(g.base_cost(0, n("Master Yi, Unstoppable"), false, false).energy, e, "{xp} XP");
        let _ = c;
    }
    let mut g = fresh();
    let y = unit_at(&mut g, 0, "Master Yi, Unstoppable", Dest::Base);
    g.players[0].xp = 15;
    assert!(g.can_choose(1, y));
    g.players[0].xp = 16;
    assert!(!g.can_choose(1, y), "Level 16: can't be chosen by enemy spells and abilities");
}
#[test]
fn concentrate_costs_less_at_6_and_11() {
    for (xp, e) in [(5, 5), (6, 3), (10, 3), (11, 1)] {
        let mut g = fresh();
        g.players[0].xp = xp;
        assert_eq!(g.base_cost(0, n("Concentrate"), false, false).energy, e, "{xp} XP");
    }
}
#[test]
fn combat_experience_gives_3_at_level_6() {
    for (xp, plus) in [(5, 1), (6, 3)] {
        let mut g = fresh();
        rich(&mut g, 0);
        g.players[0].xp = xp;
        let u = unit_at(&mut g, 0, "Stalwart Poro", Dest::Base);
        let m0 = might(&g, u);
        let c = give(&mut g, 0, "Combat Experience");
        g.dispatch(0, play(c, None, vec![u], false)).unwrap();
        settle(&mut g);
        assert_eq!(might(&g, u), m0 + plus, "{xp} XP");
    }
}
#[test]
fn skyward_strike_stuns_at_level_6() {
    for (xp, stun) in [(5, false), (6, true)] {
        let mut g = fresh();
        rich(&mut g, 0);
        g.players[0].xp = xp;
        let e = unit_at(&mut g, 1, "Stalwart Poro", Dest::Bf(0));
        g.bfs[0].ctrl = Some(1);
        let c = give(&mut g, 0, "Skyward Strike");
        g.dispatch(0, play(c, None, vec![e], false)).unwrap();
        settle(&mut g);
        assert_eq!(g.unit(e).unwrap().stunned, stun, "{xp} XP");
    }
}
#[test]
fn wuju_apprentice_draws_at_level_6() {
    for (xp, drew) in [(5, 0), (6, 1)] {
        let mut g = fresh();
        rich(&mut g, 0);
        g.players[0].xp = xp;
        let c = give(&mut g, 0, "Wuju Apprentice");
        g.dispatch(0, play(c, Some(Dest::Base), vec![], false)).unwrap();
        settle(&mut g);
        assert_eq!(g.players[0].hand.len(), drew, "{xp} XP");
    }
}
#[test]
fn honeyfruit_adds_more_at_level_6() {
    for (xp, energy) in [(5, 0), (6, 1)] {
        let mut g = fresh();
        g.players[0].xp = xp;
        let h = gear(&mut g, 0, "Honeyfruit");
        let abs: Vec<AbEntry> = g.abilities_of(h).into_iter().filter(|e| e.ab.mana).collect();
        // the one that works now
        let ok: Vec<&AbEntry> = abs
            .iter()
            .filter(|e| {
                let mut t = g.clone();
                t.dispatch(0, Action::Ability { payer: e.payer, src: e.src, idx: e.idx, targets: vec![] }).is_ok()
            })
            .collect();
        assert_eq!(ok.len(), 1, "{xp} XP: one Honeyfruit ability works");
        let e = ok[0].clone();
        use_ab(&mut g, 0, &e, vec![]).unwrap();
        assert_eq!((g.players[0].pool_e, g.players[0].pool_p), (energy, 1), "{xp} XP");
    }
}
#[test]
fn master_yi_wuju_master_levels() {
    let mut g = fresh();
    rich(&mut g, 0);
    g.players[0].legend.id = n("Master Yi, Wuju Master");
    let u = unit_at(&mut g, 0, "Stalwart Poro", Dest::Base);
    let m0 = might(&g, u);
    g.players[0].xp = 6;
    assert_eq!(might(&g, u), m0 + 1, "Level 6: your units +1");
    let e = unit_at(&mut g, 1, "Stalwart Poro", Dest::Base);
    assert_eq!(might(&g, e), m0, "not the opponent's");
    for (xp, ready) in [(10, false), (11, true)] {
        g.players[0].xp = xp;
        let c = give(&mut g, 0, "Stalwart Poro");
        g.dispatch(0, play(c, Some(Dest::Base), vec![], false)).unwrap();
        settle(&mut g);
        assert_eq!(!g.unit(c).unwrap().exhausted, ready, "Level 11: units enter ready ({xp} XP)");
    }
}

// ------------------------------------------------------------------ gaining XP

#[test]
fn cards_that_gain_xp_when_played() {
    for (name, xp) in [("Herald of Spring", 2), ("Demacian Diplomat", 1), ("Shepherd's Heirloom", 1)] {
        let mut g = fresh();
        rich(&mut g, 0);
        let c = give(&mut g, 0, name);
        g.dispatch(0, play(c, Some(Dest::Base), vec![], false)).unwrap();
        settle(&mut g);
        assert_eq!(g.players[0].xp, xp, "{name}");
        assert!(g.players[0].xp_gained);
    }
}
#[test]
fn scrutinizing_sergeant_counts_friendly_units_itself_included() {
    let mut g = fresh();
    rich(&mut g, 0);
    unit_at(&mut g, 0, "Stalwart Poro", Dest::Base);
    unit_at(&mut g, 0, "Stalwart Poro", Dest::Bf(1));
    unit_at(&mut g, 1, "Stalwart Poro", Dest::Base);
    let c = give(&mut g, 0, "Scrutinizing Sergeant");
    g.dispatch(0, play(c, Some(Dest::Base), vec![], false)).unwrap();
    settle(&mut g);
    assert_eq!(g.players[0].xp, 3, "two Poros and the Sergeant");
}
#[test]
fn scryers_bloom_gains_1() {
    let mut g = fresh();
    rich(&mut g, 0);
    let b = gear(&mut g, 0, "Scryer's Bloom");
    {
        let e = ability(&g, b, "Predict");
        use_ab(&mut g, 0, &e, vec![])
    }
    .unwrap();
    assert_eq!(g.players[0].xp, 1);
    assert!(g.gear(b).is_none(), "killed as its cost");
}
#[test]
fn vicious_snapjaws_gains_when_another_friendly_unit_dies() {
    let mut g = fresh();
    rich(&mut g, 0);
    let s = unit_at(&mut g, 0, "Vicious Snapjaws", Dest::Base);
    let p = unit_at(&mut g, 0, "Stalwart Poro", Dest::Base);
    let e = unit_at(&mut g, 1, "Stalwart Poro", Dest::Base);
    kill(&mut g, e);
    settle(&mut g);
    assert_eq!(g.players[0].xp, 0, "an enemy dying doesn't count");
    kill(&mut g, p);
    settle(&mut g);
    assert_eq!(g.players[0].xp, 1);
    kill(&mut g, s);
    settle(&mut g);
    assert_eq!(g.players[0].xp, 1, "not itself");
}
#[test]
fn mister_root_and_nilah_gain_when_they_move() {
    let mut g = fresh();
    let r = unit_at(&mut g, 0, "Mister Root", Dest::Base);
    g.dispatch(0, Action::Move { uids: vec![r], dest: Dest::Bf(0) }).unwrap();
    settle(&mut g);
    assert_eq!(g.players[0].xp, 2, "Mister Root: moving to a battlefield");
    let mut g = fresh();
    let x = unit_at(&mut g, 0, "Nilah, Joyful Ascetic", Dest::Base);
    g.dispatch(0, Action::Move { uids: vec![x], dest: Dest::Bf(1) }).unwrap();
    settle(&mut g);
    assert_eq!(g.players[0].xp, 1, "Nilah: when I move");
}
#[test]
fn scuttle_crab_deathknell_gains_1() {
    let mut g = fresh();
    let s = unit_at(&mut g, 0, "Scuttle Crab", Dest::Base);
    kill(&mut g, s);
    settle(&mut g);
    assert_eq!(g.players[0].xp, 1);
}
#[test]
fn stare_down_gains_1() {
    let mut g = fresh();
    rich(&mut g, 0);
    let me = unit_at(&mut g, 0, "Mosstomper", Dest::Bf(0));
    let e = unit_at(&mut g, 1, "Stalwart Poro", Dest::Bf(0));
    let c = give(&mut g, 0, "Stare Down");
    g.dispatch(0, play(c, None, vec![me], false)).unwrap();
    settle(&mut g);
    assert_eq!(g.players[0].xp, 1);
    assert!(g.players[1].base.iter().any(|u| u.uid == e), "the smaller enemy is sent home");
}
#[test]
fn alpha_strike_gains_1_per_kill() {
    let mut g = fresh();
    rich(&mut g, 0);
    let me = unit_at(&mut g, 0, "Targonian Visionary", Dest::Base);
    unit_at(&mut g, 1, "Stalwart Poro", Dest::Bf(0));
    unit_at(&mut g, 1, "Stalwart Poro", Dest::Bf(1));
    let c = give(&mut g, 0, "Alpha Strike");
    g.dispatch(0, play(c, None, vec![me], false)).unwrap();
    settle(&mut g);
    let dead = 2 - g.units().iter().filter(|u| u.ctrl == 1).count() as i32;
    assert!(dead >= 1);
    assert_eq!(g.players[0].xp, dead, "1 XP for each unit it kills");
}
#[test]
fn poppy_paragon_gains_3_only_near_the_end() {
    for (opp_pts, xp) in [(3, 0), (5, 3)] {
        let mut g = fresh();
        rich(&mut g, 0);
        g.players[1].points = opp_pts;
        let c = give(&mut g, 0, "Poppy, Paragon");
        g.dispatch(0, play(c, Some(Dest::Base), vec![], false)).unwrap();
        settle(&mut g);
        assert_eq!(g.players[0].xp, xp, "opponent at {opp_pts} of {}", g.victory());
        assert_eq!(!g.unit(c).unwrap().exhausted, xp > 0, "readied too");
    }
}
#[test]
fn khazix_mutating_horror_gains_2_against_a_lone_enemy() {
    let mut g = fresh();
    let k = unit_at(&mut g, 0, "Kha'Zix, Mutating Horror", Dest::Base);
    unit_at(&mut g, 1, "Stalwart Poro", Dest::Bf(0));
    g.bfs[0].ctrl = Some(1);
    g.dispatch(0, Action::Move { uids: vec![k], dest: Dest::Bf(0) }).unwrap();
    settle(&mut g);
    assert!(g.players[0].xp >= 2, "+2 XP attacking a lone enemy (got {})", g.players[0].xp);
}
#[test]
fn khazix_voidreaver_gains_when_you_win_a_combat() {
    let mut g = fresh();
    g.players[0].legend.id = n("Kha'Zix, Voidreaver");
    let a = unit_at(&mut g, 0, "Targonian Visionary", Dest::Base);
    unit_at(&mut g, 1, "Stalwart Poro", Dest::Bf(0));
    g.bfs[0].ctrl = Some(1);
    g.dispatch(0, Action::Move { uids: vec![a], dest: Dest::Bf(0) }).unwrap();
    settle(&mut g);
    assert_eq!(g.players[0].xp, 1);
}
#[test]
fn poppy_keeper_gains_when_you_hold() {
    let mut g = fresh();
    g.players[0].legend.id = n("Poppy, Keeper of the Hammer");
    unit_at(&mut g, 0, "Stalwart Poro", Dest::Bf(0));
    g.bfs[0].ctrl = Some(0);
    g.dispatch(0, Action::EndTurn).unwrap();
    to_my_turn(&mut g);
    assert_eq!(g.players[0].xp, 1);
}
#[test]
fn gardens_of_becoming_gives_its_units_a_tap_for_xp() {
    let mut g = fresh();
    g.bfs[0].id = n("Gardens of Becoming");
    let u = unit_at(&mut g, 0, "Stalwart Poro", Dest::Bf(0));
    let e = unit_at(&mut g, 1, "Stalwart Poro", Dest::Bf(0));
    let ab = ability(&g, u, "Gain 1 XP");
    use_ab(&mut g, 0, &ab, vec![]).unwrap();
    assert_eq!(g.players[0].xp, 1);
    assert!(g.unit(u).unwrap().exhausted);
    assert!(g.abilities_of(e).iter().any(|x| x.ab.label.contains("Gain 1 XP")), "every unit there has it");
    let b = unit_at(&mut g, 0, "Stalwart Poro", Dest::Base);
    assert!(!g.abilities_of(b).iter().any(|x| x.ab.label.contains("Gain 1 XP")), "not units elsewhere");
}
#[test]
fn blood_rose_pays_1_for_1_xp() {
    let mut g = fresh();
    rich(&mut g, 0);
    gear(&mut g, 0, "Blood Rose");
    let c = give(&mut g, 0, "Stalwart Poro");
    g.dispatch(0, play(c, Some(Dest::Base), vec![], false)).unwrap();
    // the AI answers "pay 1 to gain 1 XP": take it
    for _ in 0..20 {
        if let Some(r) = g.pending_req().cloned() {
            let a = if matches!(r, Req::YesNo { .. }) { Ans::Bool(true) } else { ai::ai_choose(&g, &r) };
            g.answer(r.player(), a).unwrap();
        } else {
            break;
        }
    }
    settle(&mut g);
    assert_eq!(g.players[0].xp, 1);
}

// ------------------------------------------------------------------ spending XP

#[test]
fn spend_xp_abilities_need_the_xp_and_take_it() {
    for (name, cost) in [("Crowd Favorite", 2), ("Enthralling Protector", 2)] {
        let mut g = fresh();
        let u = unit_at(&mut g, 0, name, Dest::Base);
        let ab = ability(&g, u, "Buff");
        assert_eq!(ab.ab.xp, cost, "{name}: the ability shows its XP cost");
        g.players[0].xp = cost - 1;
        assert!(use_ab(&mut g, 0, &ab, vec![]).is_err(), "{name}: not enough XP");
        g.players[0].xp = cost + 1;
        use_ab(&mut g, 0, &ab, vec![]).unwrap();
        assert_eq!(g.players[0].xp, 1, "{name}");
        assert!(g.unit(u).unwrap().buff, "{name}: buffed");
    }
}
#[test]
fn megatusk_gives_units_here_ganking() {
    let mut g = fresh();
    g.players[0].xp = 3;
    let m = unit_at(&mut g, 0, "Megatusk", Dest::Bf(0));
    let a = unit_at(&mut g, 0, "Stalwart Poro", Dest::Bf(0));
    let b = unit_at(&mut g, 0, "Stalwart Poro", Dest::Bf(1));
    {
        let e = ability(&g, m, "Ganking");
        use_ab(&mut g, 0, &e, vec![])
    }
    .unwrap();
    assert_eq!(g.players[0].xp, 0);
    assert!(has(&g, (a,), K::Ganking) && !has(&g, (b,), K::Ganking));
}
#[test]
fn blood_rose_spends_3_to_ready_a_unit() {
    let mut g = fresh();
    g.players[0].xp = 3;
    let r = gear(&mut g, 0, "Blood Rose");
    let u = unit_at(&mut g, 0, "Stalwart Poro", Dest::Base);
    g.unit_mut(u).unwrap().exhausted = true;
    {
        let e = ability(&g, r, "Ready");
        use_ab(&mut g, 0, &e, vec![u])
    }
    .unwrap();
    assert_eq!(g.players[0].xp, 0);
    assert!(!g.unit(u).unwrap().exhausted);
}
#[test]
fn legend_spend_abilities() {
    // Kha'Zix, Voidreaver: Spend 1 XP, [T]: Buff a unit
    let mut g = fresh();
    g.players[0].legend.id = n("Kha'Zix, Voidreaver");
    g.players[0].xp = 1;
    let l = g.players[0].legend.uid;
    let u = unit_at(&mut g, 0, "Stalwart Poro", Dest::Base);
    {
        let e = ability(&g, l, "Buff");
        use_ab(&mut g, 0, &e, vec![u])
    }
    .unwrap();
    assert!(g.unit(u).unwrap().buff);
    assert_eq!(g.players[0].xp, 0);
    // Poppy, Keeper of the Hammer: Spend 3 XP, [T]: Draw 1
    let mut g = fresh();
    g.players[0].legend.id = n("Poppy, Keeper of the Hammer");
    g.players[0].xp = 3;
    let l = g.players[0].legend.uid;
    {
        let e = ability(&g, l, "Draw");
        use_ab(&mut g, 0, &e, vec![])
    }
    .unwrap();
    assert_eq!((g.players[0].hand.len(), g.players[0].xp), (1, 0));
}
#[test]
fn khazix_evolving_hunter_spends_3_to_hit() {
    let mut g = fresh();
    g.players[0].xp = 3;
    let k = unit_at(&mut g, 0, "Kha'Zix, Evolving Hunter", Dest::Base);
    let e = unit_at(&mut g, 1, "Targonian Visionary", Dest::Bf(0));
    g.bfs[0].ctrl = Some(1);
    unit_at(&mut g, 1, "Stalwart Poro", Dest::Bf(0));
    let m = might(&g, k);
    let hp = might(&g, e);
    g.dispatch(0, Action::Move { uids: vec![k], dest: Dest::Bf(0) }).unwrap();
    settle_with(&mut g, Some(e));
    assert_eq!(g.players[0].xp, 0, "3 XP spent");
    assert!(g.unit(e).is_none() || m >= hp, "the Visionary took Kha'Zix's Might before combat (Might {m} into {hp})");
    assert!(g.log.iter().any(|l| l.text.contains("spend 3 XP") || l.text.contains("spends 3 XP")), "logged");
}
#[test]
fn insightful_investigator_spends_2_to_make_them_discard() {
    let mut g = fresh();
    rich(&mut g, 0);
    g.players[0].xp = 2;
    let x = give(&mut g, 1, "Stalwart Poro");
    let c = give(&mut g, 0, "Insightful Investigator");
    g.dispatch(0, play(c, Some(Dest::Base), vec![], false)).unwrap();
    for _ in 0..10 {
        let Some(r) = g.pending_req().cloned() else { break };
        let a = match &r {
            Req::PickCard { .. } | Req::PickUnit { .. } if r.player() == 0 => match &r {
                Req::PickUnit { options, .. } if options.contains(&x) => Ans::Uid(Some(x)),
                _ => ai::ai_choose(&g, &r),
            },
            _ => ai::ai_choose(&g, &r),
        };
        g.answer(r.player(), a).unwrap();
    }
    settle(&mut g);
    assert_eq!(g.players[0].xp, 0);
    assert!(g.players[1].trash.iter().any(|c| c.uid == x), "the Poro was discarded");
}
#[test]
fn conscription_spends_5_xp_to_take_anything() {
    // unpaid: only 3 Might or less
    let mut g = fresh();
    rich(&mut g, 0);
    g.players[0].xp = 5;
    let big = unit_at(&mut g, 1, "Targonian Visionary", Dest::Bf(0));
    let c = give(&mut g, 0, "Conscription");
    let _ = g.dispatch(0, play(c, None, vec![big], false));
    settle(&mut g);
    assert_eq!(g.unit(big).map(|u| u.ctrl), Some(1), "too big without the XP");
    // paid
    let mut g = fresh();
    rich(&mut g, 0);
    g.players[0].xp = 5;
    let big = unit_at(&mut g, 1, "Targonian Visionary", Dest::Bf(0));
    let c = give(&mut g, 0, "Conscription");
    assert_eq!(
        g.play_info(0, g.players[0].hand.last().unwrap(), None).extra_label.as_deref().map(|s| s.contains("5 XP")),
        Some(true)
    );
    g.dispatch(0, play(c, None, vec![big], true)).unwrap();
    settle(&mut g);
    assert_eq!(g.players[0].xp, 0);
    let u = g.unit(big).unwrap();
    assert_eq!(u.ctrl, 0, "taken");
    assert!(u.exhausted);
    assert!(g.players[0].base.iter().any(|x| x.uid == big), "recalled to my base");
    // can't pay it with 4
    let mut g = fresh();
    rich(&mut g, 0);
    g.players[0].xp = 4;
    let c = give(&mut g, 0, "Conscription");
    assert!(!g.play_info(0, g.players[0].hand.last().unwrap(), None).can_discount, "4 XP can't pay 5");
    let _ = c;
}
#[test]
fn poppy_defender_spends_3_to_cost_3_less() {
    let mut g = fresh();
    g.players[0].xp = 3;
    for _ in 0..3 {
        let uid = g.uid();
        g.players[0].runes.push(Rune { uid, dom: Dom::Order, exhausted: false });
    }
    let d = def(n("Poppy, Defender of the Meek"));
    let c = give(&mut g, 0, "Poppy, Defender of the Meek");
    assert_eq!(d.energy, 6);
    g.dispatch(0, play(c, Some(Dest::Base), vec![], true)).unwrap();
    settle(&mut g);
    assert!(g.unit(c).is_some(), "played for 3 with 3 XP");
    assert_eq!(g.players[0].xp, 0);
}
#[test]
fn safety_inspector_xp_is_an_additional_cost() {
    // paid: you don't kill a unit, they do
    let mut g = fresh();
    rich(&mut g, 0);
    g.players[0].xp = 3;
    let mine = unit_at(&mut g, 0, "Stalwart Poro", Dest::Base);
    let theirs = unit_at(&mut g, 1, "Stalwart Poro", Dest::Base);
    let c = give(&mut g, 0, "Safety Inspector");
    g.dispatch(0, play(c, Some(Dest::Base), vec![], true)).unwrap();
    settle(&mut g);
    assert_eq!(g.players[0].xp, 0, "spent as it was played");
    assert!(g.unit(mine).is_some() && g.unit(c).is_some(), "you kill nothing");
    assert!(g.unit(theirs).is_none(), "they kill their unit");
    // unpaid: you kill one of yours too (the Inspector counts)
    let mut g = fresh();
    rich(&mut g, 0);
    g.players[0].xp = 3;
    let mine = unit_at(&mut g, 0, "Stalwart Poro", Dest::Base);
    unit_at(&mut g, 1, "Stalwart Poro", Dest::Base);
    let c = give(&mut g, 0, "Safety Inspector");
    g.dispatch(0, play(c, Some(Dest::Base), vec![], false)).unwrap();
    settle(&mut g);
    assert_eq!(g.players[0].xp, 3);
    assert!(g.unit(mine).is_none() || g.unit(c).is_none(), "you killed one of yours");
}
#[test]
fn safety_inspector_reaches_every_player_at_a_table() {
    let lists: Vec<DeckList> = meta::bundled().iter().filter_map(|e| e.deck().playable().ok()).take(3).collect();
    let mut g = Game::with_mode(lists, &["You", "B", "C"], 7, Some(0), Mode::Ffa3);
    for p in 0..3 {
        let _ = g.dispatch(p, Action::Mulligan(vec![]));
    }
    settle(&mut g);
    clear(&mut g);
    rich(&mut g, 0);
    let us: Vec<u32> = (0..3).map(|p| unit_at(&mut g, p, "Stalwart Poro", Dest::Base)).collect();
    let c = give(&mut g, 0, "Safety Inspector");
    assert_eq!(g.active, 0);
    g.dispatch(0, play(c, Some(Dest::Base), vec![], false)).unwrap();
    settle(&mut g);
    assert!(g.unit(us[1]).is_none() && g.unit(us[2]).is_none(), "both opponents kill a unit");
    assert!(g.unit(us[0]).is_none() || g.unit(c).is_none(), "and so do you");
}
#[test]
fn shepherds_heirloom_equip_costs_1_xp() {
    let mut g = fresh();
    let h = gear(&mut g, 0, "Shepherd's Heirloom");
    let u = unit_at(&mut g, 0, "Stalwart Poro", Dest::Base);
    let eq = g.abilities_of(h).into_iter().find(|e| e.idx == AB_EQUIP).expect("Equip");
    assert_eq!(eq.ab.xp, 1, "Equip — Spend 1 XP");
    assert!(
        g.dispatch(0, Action::Ability { payer: h, src: h, idx: AB_EQUIP, targets: vec![u] }).is_err(),
        "no XP, no equip"
    );
    g.players[0].xp = 1;
    g.dispatch(0, Action::Ability { payer: h, src: h, idx: AB_EQUIP, targets: vec![u] }).unwrap();
    settle(&mut g);
    assert_eq!(g.gear(h).unwrap().attached, Some(u));
    assert_eq!(g.players[0].xp, 0);
}

// ------------------------------------------------------------------ the AI

#[test]
fn the_ai_values_xp_only_when_its_cards_use_it() {
    let mut g = fresh();
    let base = ai::evaluate(&g, 0);
    g.players[0].xp = 6;
    let plain = ai::evaluate(&g, 0);
    assert!(plain - base < 1.0, "no XP cards: XP is worth next to nothing");
    g.players[0].legend.id = n("Master Yi, Wuju Master");
    let yi = ai::evaluate(&g, 0);
    assert!(yi - base > 4.0, "a Level 6 legend at 6 XP: worth having ({})", yi - base);
    g.players[0].xp = 5;
    assert!(ai::evaluate(&g, 0) < yi - 1.5, "dropping under Level 6 costs something");
}
#[test]
fn the_ai_pays_conscriptions_xp_for_a_big_unit() {
    let mut g = fresh();
    rich(&mut g, 0);
    g.players[0].xp = 5;
    let big = unit_at(&mut g, 1, "Targonian Visionary", Dest::Bf(0));
    g.bfs[0].ctrl = Some(1);
    give(&mut g, 0, "Conscription");
    let mut took = false;
    for _ in 0..30 {
        if g.winner.is_some() || g.active != 0 {
            break;
        }
        if g.unit(big).is_some_and(|u| u.ctrl == 0) {
            took = true;
            break;
        }
        if !g.players[0].hand.iter().any(|c| c.id == n("Conscription")) && g.chain.is_empty() {
            break;
        }
        if !ai::ai_step(&mut g) {
            break;
        }
    }
    assert!(took || g.unit(big).is_some_and(|u| u.ctrl == 0), "the AI spent 5 XP to take the Visionary");
}
