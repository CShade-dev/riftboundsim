//! Rule-by-rule tests against the Core Rules (rule numbers in test names/comments).
use rb_engine::*;

fn fresh(first: usize, decks: [DeckId; 2]) -> Game {
    let mut g = Game::new(decks, ["You", "Opponent"], 7, Some(first));
    g.dispatch(0, Action::Mulligan(vec![])).unwrap();
    g.dispatch(1, Action::Mulligan(vec![])).unwrap();
    g
}
fn jv() -> Game {
    fresh(0, [DeckId::Jinx, DeckId::Viktor])
}
fn vj() -> Game {
    fresh(0, [DeckId::Viktor, DeckId::Jinx])
}
fn give(g: &mut Game, pi: usize, id: Cid) -> u32 {
    let uid = g.uid();
    g.players[pi].hand.push(Card { uid, id });
    uid
}
fn runes(g: &mut Game, pi: usize, dom: Dom, n: usize) {
    for _ in 0..n {
        let uid = g.uid();
        g.players[pi].runes.push(Rune { uid, dom, exhausted: false });
    }
}
fn unit_at(g: &mut Game, pi: usize, id: Cid, dest: Dest) -> u32 {
    let uid = g.uid();
    let mut u = Unit::new(uid, id, pi);
    u.exhausted = false;
    match dest {
        Dest::Base => g.players[pi].base.push(u),
        Dest::Bf(i) => g.bfs[i].units.push(u),
    }
    uid
}
fn tgt(uid: u32, targets: Vec<u32>) -> Action {
    Action::Play {
        uid: Some(uid),
        from_hidden: None,
        loc: None,
        targets,
        accelerate: false,
        discount: false,
        discard_uid: None,
        sac: None,
    }
}
fn mv(uids: Vec<u32>, d: Dest) -> Action {
    Action::Move { uids, dest: d }
}
/// Pass/answer (with the AI) until no chain, showdown or prompt remains.
fn settle_all(g: &mut Game) {
    for _ in 0..60 {
        if let Some(r) = g.pending_req().cloned() {
            let a = ai::ai_choose(g, &r);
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
/// Advance (AI plays for both) until it's player 0's main phase again.
fn to_my_turn(g: &mut Game) {
    for _ in 0..400 {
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

#[test]
fn units_resolve_immediately_337_2() {
    let mut g = jv();
    runes(&mut g, 0, Dom::Fury, 6);
    let c = give(&mut g, 0, Cid::named("Blazing Scorcher"));
    g.dispatch(0, Action::play(c)).unwrap();
    assert!(g.chain.is_empty() && g.priority == Some(0));
    let u = g.players[0].base.iter().find(|u| u.id == Cid::named("Blazing Scorcher")).unwrap();
    assert!(u.exhausted, "units enter exhausted (359.2.c)");
}
#[test]
fn caster_gets_priority_then_opponent_337_4() {
    let mut g = jv();
    runes(&mut g, 0, Dom::Fury, 4);
    g.bfs[0].ctrl = Some(1);
    let e = unit_at(&mut g, 1, Cid::named("Eager Apprentice"), Dest::Bf(0));
    let c = give(&mut g, 0, Cid::named("Void Seeker"));
    g.dispatch(0, tgt(c, vec![e])).unwrap();
    assert_eq!((g.chain.len(), g.priority), (1, Some(0)));
    g.dispatch(0, Action::Pass).unwrap();
    assert_eq!((g.chain.len(), g.priority), (1, Some(1)));
    g.dispatch(1, Action::Pass).unwrap();
    assert!(g.chain.is_empty() && g.unit(e).is_none(), "resolves after both pass; lethal kill in cleanup");
}
#[test]
fn move_to_empty_battlefield_showdown_then_conquer_344_348() {
    let mut g = jv();
    let u = unit_at(&mut g, 0, Cid::named("Blazing Scorcher"), Dest::Base);
    g.dispatch(0, mv(vec![u], Dest::Bf(0))).unwrap();
    let sd = g.showdown.clone().unwrap();
    assert!(!sd.combat && sd.focus == 0, "mover has focus (345)");
    settle_all(&mut g);
    assert_eq!((g.bfs[0].ctrl, g.players[0].points), (Some(0), 1));
}
#[test]
fn move_trigger_before_showdown_383() {
    let mut g = jv();
    let u = unit_at(&mut g, 0, Cid::named("Traveling Merchant"), Dest::Base);
    give(&mut g, 0, Cid::named("Gust"));
    g.dispatch(0, mv(vec![u], Dest::Bf(0))).unwrap();
    assert!(g.chain.len() == 1 && g.chain[0].is_trigger() && g.showdown.is_none());
    settle_all(&mut g);
    assert_eq!(g.bfs[0].ctrl, Some(0));
}
#[test]
fn combat_defenders_hold_attackers_recalled_and_all_healed_468() {
    let mut g = jv();
    g.bfs[0].ctrl = Some(1);
    let d = unit_at(&mut g, 1, Cid::named("Jeweled Colossus"), Dest::Bf(0));
    let a = unit_at(&mut g, 0, Cid::named("Chemtech Enforcer"), Dest::Base);
    g.dispatch(0, mv(vec![a], Dest::Bf(0))).unwrap();
    let sd = g.showdown.clone().unwrap();
    assert!(sd.combat && sd.att == 0, "attacker = contester (466.2.c.1)");
    settle_all(&mut g);
    assert_eq!(g.bfs[0].ctrl, Some(1));
    assert_eq!(g.unit(d).unwrap().damage, 0);
}
#[test]
fn final_point_needs_every_battlefield_473_1_b() {
    let mut g = jv();
    g.players[0].points = 7;
    let u = unit_at(&mut g, 0, Cid::named("Blazing Scorcher"), Dest::Base);
    g.dispatch(0, mv(vec![u], Dest::Bf(0))).unwrap();
    settle_all(&mut g);
    assert_eq!(g.players[0].points, 7);
    assert!(g.winner.is_none());
    assert!(g.log.iter().any(|l| l.text.contains("draw 1 instead")), "draws instead of the final point");
}
#[test]
fn hidden_choices_restricted_to_that_battlefield_811() {
    let mut g = vj();
    g.bfs[0].ctrl = Some(0);
    unit_at(&mut g, 0, Cid::named("Soaring Scout"), Dest::Bf(0));
    let there = unit_at(&mut g, 1, Cid::named("Chemtech Enforcer"), Dest::Bf(1));
    g.bfs[1].ctrl = Some(1);
    let uid = g.uid();
    g.bfs[0].facedown = Some(Facedown { card: Card { uid, id: Cid::named("Hidden Blade") }, owner: 0, turn: 0 });
    let card = g.bfs[0].facedown.as_ref().unwrap().card.clone();
    let info = g.play_info(0, &card, Some(0));
    assert!(info.ok && !info.tg.unwrap().options.contains(&there));
}
#[test]
fn abilities_main_phase_only_381() {
    let mut g = vj();
    runes(&mut g, 0, Dom::Mind, 3);
    let u = unit_at(&mut g, 0, Cid::named("Soaring Scout"), Dest::Base);
    g.dispatch(0, mv(vec![u], Dest::Bf(0))).unwrap();
    let e = g.abilities_of(g.players[0].legend.uid)[0].clone();
    assert!(g.ability_info(0, &e).is_err());
}
#[test]
fn leaving_loses_control_323_5() {
    let mut g = jv();
    g.bfs[0].ctrl = Some(0);
    let u = unit_at(&mut g, 0, Cid::named("Blazing Scorcher"), Dest::Bf(0));
    g.dispatch(0, mv(vec![u], Dest::Base)).unwrap();
    assert_eq!(g.bfs[0].ctrl, None);
}
#[test]
fn temporary_dies_before_scoring_816() {
    let mut g = jv();
    g.bfs[0].ctrl = Some(0);
    let s = unit_at(&mut g, 0, Cid::named("Sprite"), Dest::Bf(0));
    g.unit_mut(s).unwrap().temporary = true;
    g.dispatch(0, Action::EndTurn).unwrap();
    to_my_turn(&mut g);
    assert!(g.unit(s).is_none());
    assert_eq!(g.players[0].points, 0);
    assert_eq!(g.bfs[0].ctrl, None);
}
#[test]
fn focus_passes_after_spell_chain_346() {
    let mut g = vj();
    runes(&mut g, 0, Dom::Mind, 3);
    let u = unit_at(&mut g, 0, Cid::named("Soaring Scout"), Dest::Base);
    let c = give(&mut g, 0, Cid::named("Stupefy"));
    g.dispatch(0, mv(vec![u], Dest::Bf(0))).unwrap();
    assert_eq!(g.showdown.as_ref().unwrap().focus, 0);
    g.dispatch(0, tgt(c, vec![u])).unwrap();
    g.dispatch(0, Action::Pass).unwrap();
    g.dispatch(1, Action::Pass).unwrap();
    assert_eq!(g.showdown.as_ref().unwrap().focus, 1);
    assert_eq!(g.priority, Some(1));
}
#[test]
fn burn_out_432() {
    let mut g = jv();
    let d = std::mem::take(&mut g.players[0].deck);
    g.players[0].trash.extend(d);
    let before = g.players[1].points;
    g.dispatch(0, Action::EndTurn).unwrap();
    to_my_turn(&mut g);
    assert!(g.players[1].points > before);
    assert!(!g.players[0].deck.is_empty());
}
#[test]
fn hidden_card_trashed_when_control_lost_323_6_a() {
    let mut g = jv();
    g.bfs[0].ctrl = Some(0);
    let u = unit_at(&mut g, 0, Cid::named("Blazing Scorcher"), Dest::Bf(0));
    let uid = g.uid();
    g.bfs[0].facedown = Some(Facedown { card: Card { uid, id: Cid::named("Fight or Flight") }, owner: 0, turn: 0 });
    g.dispatch(0, mv(vec![u], Dest::Base)).unwrap();
    assert!(g.bfs[0].facedown.is_none() && g.players[0].trash.iter().any(|c| c.id == Cid::named("Fight or Flight")));
}
#[test]
fn second_player_extra_rune_487_7() {
    let mut g = jv();
    g.dispatch(0, Action::EndTurn).unwrap();
    assert_eq!(g.players[1].runes.len(), 3);
}
#[test]
fn deathknell_uses_the_chain_383() {
    let mut g = jv();
    runes(&mut g, 0, Dom::Fury, 4);
    g.bfs[0].ctrl = Some(1);
    let s = unit_at(&mut g, 1, Cid::named("Soaring Scout"), Dest::Bf(0));
    let c = give(&mut g, 0, Cid::named("Void Seeker"));
    g.dispatch(0, tgt(c, vec![s])).unwrap();
    g.dispatch(0, Action::Pass).unwrap();
    g.dispatch(1, Action::Pass).unwrap();
    assert!(g.chain.len() == 1 && g.chain[0].is_trigger() && g.priority == Some(1));
}
#[test]
fn combat_damage_is_the_players_choice_467_2_c() {
    let mut g = jv();
    g.bfs[0].ctrl = Some(1);
    let big = unit_at(&mut g, 1, Cid::named("Blazing Scorcher"), Dest::Bf(0));
    let small = unit_at(&mut g, 1, Cid::named("Soaring Scout"), Dest::Bf(0));
    let a = unit_at(&mut g, 0, Cid::named("Blazing Scorcher"), Dest::Base);
    g.dispatch(0, mv(vec![a], Dest::Bf(0))).unwrap();
    for _ in 0..10 {
        if g.pending.is_some() {
            break;
        }
        let p = g.priority.unwrap();
        g.dispatch(p, Action::Pass).unwrap();
    }
    let Some(Req::Assign { p, total, list, .. }) = g.pending_req().cloned() else { panic!("expected assign prompt") };
    assert_eq!((p, total), (0, 5), "attacker assigns first");
    assert!(assign_error(&list, 5, &[(big, 3), (small, 2)]).is_some(), "lethal in full before the next unit");
    assert!(assign_error(&list, 5, &[(big, 5)]).is_none());
    g.answer(0, Ans::Assign(vec![(big, 5)])).unwrap();
    assert!(matches!(g.pending_req(), Some(Req::Assign { p: 1, .. })), "then the defender");
    g.answer(1, Ans::Assign(vec![(a, 5)])).unwrap();
    assert!(g.unit(big).is_none() && g.unit(small).is_some());
}
#[test]
fn tank_first_and_excess_rules() {
    let l = vec![
        AssignEntry { uid: 1, name: "", might: 2, damage: 0, lethal: 2, tank: true, backline: false },
        AssignEntry { uid: 2, name: "", might: 1, damage: 0, lethal: 1, tank: false, backline: false },
    ];
    assert!(assign_error(&l, 2, &[(2, 1), (1, 1)]).is_some());
    assert!(assign_error(&l, 4, &[(1, 2), (2, 2)]).is_none());
}
#[test]
fn rune_exhaust_and_recycle_same_rune_164() {
    let mut g = jv();
    g.players[0].runes.clear();
    runes(&mut g, 0, Dom::Fury, 2);
    let plan = g.pay_plan(0, &Cost { energy: 2, power: 1, dom: Some(Dom::Fury), dom2: None, rainbow: 0 });
    assert!(plan.is_some(), "2 runes pay 2 Energy + 1 Fury power");
}
#[test]
fn ai_vs_ai_games_finish() {
    for s in 1..=40 {
        let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], s, None);
        let mut n = 0;
        while g.winner.is_none() && n < 6000 {
            assert!(ai::ai_step(&mut g), "stuck at seed {s}");
            n += 1;
        }
        assert!(g.winner.is_some(), "seed {s} unfinished");
    }
}

// ---------------------------------------------------------------- meta-batch mechanics
fn cast(g: &mut Game, pi: usize, name: &str, targets: Vec<u32>) {
    let c = give(g, pi, Cid::named(name));
    g.dispatch(pi, tgt(c, targets)).unwrap();
    settle_all(g);
}
#[test]
fn void_gate_adds_one_bonus_damage() {
    let mut g = jv();
    runes(&mut g, 0, Dom::Fury, 4);
    g.bfs[0].id = Cid::named("Void Gate");
    let e = unit_at(&mut g, 1, Cid::named("Riptide Rex"), Dest::Bf(0));
    cast(&mut g, 0, "Falling Star", vec![e]);
    assert_eq!(g.unit(e).unwrap().damage, 4);
}
#[test]
fn imperial_decree_kills_anything_damaged() {
    let mut g = jv();
    runes(&mut g, 0, Dom::Order, 6);
    runes(&mut g, 0, Dom::Fury, 3);
    let e = unit_at(&mut g, 1, Cid::named("Riptide Rex"), Dest::Base);
    cast(&mut g, 0, "Imperial Decree", vec![]);
    cast(&mut g, 0, "Falling Star", vec![e]);
    assert!(g.unit(e).is_none(), "3 damage to a 6-Might unit kills it under the Decree");
}
#[test]
fn time_warp_takes_another_turn() {
    let mut g = jv();
    runes(&mut g, 0, Dom::Mind, 10);
    let t0 = g.players[0].turns;
    cast(&mut g, 0, "Time Warp", vec![]);
    assert!(g.players[0].banished.iter().any(|c| c.id == Cid::named("Time Warp")), "banished, not trashed");
    g.dispatch(0, Action::EndTurn).unwrap();
    settle_all(&mut g);
    assert_eq!((g.active, g.players[0].turns), (0, t0 + 1));
}
#[test]
fn tactical_retreat_saves_and_recalls() {
    let mut g = jv();
    runes(&mut g, 0, Dom::Order, 3);
    runes(&mut g, 0, Dom::Fury, 3);
    let u = unit_at(&mut g, 0, Cid::named("Eager Apprentice"), Dest::Bf(0));
    cast(&mut g, 0, "Tactical Retreat", vec![u]);
    cast(&mut g, 0, "Falling Star", vec![u]);
    let x = g.unit(u).expect("saved");
    assert!(matches!(g.loc_of(u), Some(Loc::Base(0))) && x.exhausted && x.damage == 0);
}

// ---------------------------------------------------------------- Origins hooks
#[test]
fn aspirants_climb_raises_the_victory_score() {
    let mut g = jv();
    assert_eq!(g.victory(), 8);
    g.bfs[0].id = Cid::named("Aspirant's Climb");
    assert_eq!(g.victory(), 9);
}
#[test]
fn zhonyas_hourglass_dies_instead() {
    let mut g = jv();
    runes(&mut g, 1, Dom::Fury, 3);
    let u = unit_at(&mut g, 0, Cid::named("Eager Apprentice"), Dest::Bf(0));
    let z = g.uid();
    g.players[0].gear.push(Gear {
        uid: z,
        id: Cid::named("Zhonya's Hourglass"),
        owner: 0,
        ctrl: 0,
        exhausted: false,
        temporary: false,
        attached: None,
        at: None,
        empowered: false,
    });
    g.active = 1;
    g.priority = Some(1);
    cast(&mut g, 1, "Falling Star", vec![u]);
    assert!(g.unit(u).is_some() && matches!(g.loc_of(u), Some(Loc::Base(0))), "saved and recalled");
    assert!(g.gear(z).is_none(), "the Hourglass is killed instead");
}
#[test]
fn unyielding_spirit_prevents_spell_damage() {
    let mut g = jv();
    runes(&mut g, 0, Dom::Body, 2);
    runes(&mut g, 0, Dom::Fury, 3);
    let e = unit_at(&mut g, 1, Cid::named("Riptide Rex"), Dest::Bf(0));
    cast(&mut g, 0, "Unyielding Spirit", vec![]);
    cast(&mut g, 0, "Falling Star", vec![e]);
    assert_eq!(g.unit(e).unwrap().damage, 0);
}
#[test]
fn brynhir_locks_the_opponent_out() {
    let mut g = jv();
    runes(&mut g, 0, Dom::Fury, 6);
    let b = give(&mut g, 0, Cid::named("Brynhir Thundersong"));
    g.dispatch(0, Action::play(b)).unwrap();
    settle_all(&mut g);
    assert!(g.players[1].locked);
    let c = give(&mut g, 1, Cid::named("Stupefy"));
    assert!(!g.play_info(1, &Card { uid: c, id: Cid::named("Stupefy") }, None).ok);
}
#[test]
fn lux_legend_draws_on_big_spells() {
    let mut g = jv();
    runes(&mut g, 0, Dom::Mind, 8);
    g.players[0].legend.id = Cid::named("Lux, Lady of Luminosity");
    let e = unit_at(&mut g, 1, Cid::named("Riptide Rex"), Dest::Bf(0));
    let h0 = g.players[0].hand.len();
    cast(&mut g, 0, "Final Spark", vec![e]);
    assert_eq!(
        g.players[0].hand.len(),
        h0 + 1,
        "Final Spark leaves hand (-1), Lux draws (+1) — the given card isn't counted in h0"
    );
    assert!(g.unit(e).is_none());
}

// ---------------------------------------------------------------- batch-2 hooks
fn all_runes(g: &mut Game, pi: usize, n: usize) {
    for d in Dom::ALL {
        runes(g, pi, d, n);
    }
}
#[test]
fn smite_banishes_what_it_kills() {
    let mut g = jv();
    all_runes(&mut g, 0, 2);
    let e = unit_at(&mut g, 1, Cid::named("Eager Apprentice"), Dest::Bf(0));
    cast(&mut g, 0, "Smite", vec![e]);
    assert!(g.unit(e).is_none());
    assert!(g.players[1].banished.iter().any(|c| c.uid == e) && !g.players[1].trash.iter().any(|c| c.uid == e));
}
#[test]
fn fanfare_draws_for_the_next_three_units() {
    let mut g = jv();
    all_runes(&mut g, 0, 4);
    cast(&mut g, 0, "Fanfare", vec![]);
    let h0 = g.players[0].hand.len();
    for _ in 0..4 {
        let c = give(&mut g, 0, Cid::named("Eager Apprentice"));
        g.dispatch(0, Action::play(c)).unwrap();
        settle_all(&mut g);
    }
    assert_eq!(g.players[0].hand.len(), h0 + 3, "4 given and played (net 0), 3 draws");
}
#[test]
fn ol_poro_waits_for_the_fourth_turn() {
    let mut g = jv();
    all_runes(&mut g, 0, 2);
    let c = give(&mut g, 0, Cid::named("Ol' Poro"));
    assert!(!g.play_info(0, &Card { uid: c, id: Cid::named("Ol' Poro") }, None).ok);
    g.players[0].turns = 4;
    assert!(g.play_info(0, &Card { uid: c, id: Cid::named("Ol' Poro") }, None).ok);
}
#[test]
fn kayle_grows_with_each_empower() {
    let mut g = jv();
    let k = unit_at(&mut g, 0, Cid::named("Kayle, Justified"), Dest::Base);
    let base = g.might(g.unit(k).unwrap());
    {
        let u = g.unit_mut(k).unwrap();
        u.empowered = true;
        u.emp_n = 2;
    }
    assert_eq!(g.might(g.unit(k).unwrap()), base + 4);
    assert_eq!(g.deflect(g.unit(k).unwrap()), 0);
    g.unit_mut(k).unwrap().emp_n = 3;
    assert_eq!((g.might(g.unit(k).unwrap()), g.deflect(g.unit(k).unwrap())), (base + 6, 3));
}
#[test]
fn brush_pumps_pets_and_ivern() {
    let mut g = jv();
    let p = unit_at(&mut g, 0, Cid::named("Daring Poro"), Dest::Bf(0));
    let m0 = g.might(g.unit(p).unwrap());
    g.bfs[0].id = Cid::named("Brush");
    assert_eq!(g.might(g.unit(p).unwrap()), m0 + 1);
}
#[test]
fn dominus_doubles_and_grants_a_ready_ability() {
    let mut g = jv();
    all_runes(&mut g, 0, 3);
    let u = unit_at(&mut g, 0, Cid::named("Eager Apprentice"), Dest::Base);
    let m0 = g.might(g.unit(u).unwrap());
    cast(&mut g, 0, "Dominus", vec![u]);
    assert_eq!(g.might(g.unit(u).unwrap()), m0 * 2);
    assert!(g.abilities_of(u).iter().any(|a| a.src_id == Cid::named("Dominus")));
}
#[test]
fn jhin_banks_four_big_spells() {
    let mut g = jv();
    all_runes(&mut g, 0, 6);
    g.players[0].legend.id = Cid::named("Jhin, Virtuoso");
    let r0 = g.players[0].runes.len();
    let sparks = |g: &Game| g.players[0].trash.iter().filter(|c| c.id == Cid::named("Final Spark")).count();
    for k in 0..4 {
        if k == 3 {
            assert_eq!(sparks(&g), 0, "held by Jhin, not trashed");
        }
        let e = unit_at(&mut g, 1, Cid::named("Eager Apprentice"), Dest::Bf(0));
        for r in g.players[0].runes.iter_mut() {
            r.exhausted = false;
        }
        cast(&mut g, 0, "Final Spark", vec![e]);
    }
    let n = g.players[0].trash.iter().filter(|c| c.id == Cid::named("Final Spark")).count();
    assert_eq!(n, 4, "the four banked spells go to the trash together");
    assert!(g.players[0].runes.len() > r0.saturating_sub(4 * 2), "channeled runes");
}

// ---------------------------------------------------------------- QA pass 6: offered = playable
/// A hidden spell's target that its own text keeps elsewhere ("another unit you control at a
/// different location") is chosen freely; the other target still comes from that battlefield (811.1.d.2, .4).
#[test]
fn hidden_target_restricted_elsewhere_by_its_text_is_free_811_1_d_2() {
    let mut g = vj();
    g.bfs[0].ctrl = Some(0);
    let here = unit_at(&mut g, 0, Cid::named("Soaring Scout"), Dest::Bf(0));
    let home = unit_at(&mut g, 0, Cid::named("Soaring Scout"), Dest::Base);
    let uid = g.uid();
    g.bfs[0].facedown = Some(Facedown { card: Card { uid, id: Cid::named("Smoke and Mirrors") }, owner: 0, turn: 0 });
    let card = g.bfs[0].facedown.as_ref().unwrap().card.clone();
    let info = g.play_info(0, &card, Some(0));
    assert!(info.ok, "{}", info.reason);
    assert_eq!(info.tg.as_ref().unwrap().options, vec![here], "the first unit comes from this battlefield");
    g.dispatch(
        0,
        Action::Play {
            uid: None,
            from_hidden: Some(0),
            loc: None,
            targets: vec![here, home],
            accelerate: false,
            discount: false,
            discard_uid: None,
            sac: None,
        },
    )
    .expect("the second unit is chosen from anywhere else");
}
/// Hextech Gauntlets' equip cost drops by the chosen unit's Might: only units you can pay for are offered.
#[test]
fn equip_offers_only_targets_you_can_pay_for() {
    let mut g = jv();
    let gid = g.uid();
    g.players[0].gear.push(Gear {
        uid: gid,
        id: Cid::named("Hextech Gauntlets"),
        owner: 0,
        ctrl: 0,
        exhausted: false,
        temporary: false,
        attached: None,
        at: None,
        empowered: false,
    });
    let big = unit_at(&mut g, 0, Cid::named("Blazing Scorcher"), Dest::Base); // Might 5: costs just [A]
    let small = unit_at(&mut g, 0, Cid::named("Soaring Scout"), Dest::Base); // Might 1: [2][A]
    g.players[0].runes.clear();
    runes(&mut g, 0, Dom::Fury, 1);
    let e = g.abilities_of(gid).into_iter().find(|e| e.idx == AB_EQUIP).unwrap();
    let opts = g.ability_info(0, &e).expect("payable for the big unit").expect("targets").options;
    assert!(opts.contains(&big) && !opts.contains(&small), "{opts:?}");
    for &o in &opts {
        let mut h = g.clone();
        h.dispatch(0, Action::Ability { payer: gid, src: gid, idx: AB_EQUIP, targets: vec![o] })
            .expect("every offered target can be paid for");
    }
}
/// Blade of the Ruined King's equip kills a friendly unit as a cost: with only one unit there's
/// nothing to equip after paying, so it isn't offered.
#[test]
fn blade_of_the_ruined_king_needs_two_units() {
    let mut g = jv();
    let gid = g.uid();
    g.players[0].gear.push(Gear {
        uid: gid,
        id: Cid::named("Blade of the Ruined King"),
        owner: 0,
        ctrl: 0,
        exhausted: false,
        temporary: false,
        attached: None,
        at: None,
        empowered: false,
    });
    runes(&mut g, 0, Dom::Order, 3);
    let a = unit_at(&mut g, 0, Cid::named("Soaring Scout"), Dest::Base);
    let e = g.abilities_of(gid).into_iter().find(|e| e.idx == AB_EQUIP).unwrap();
    assert!(g.ability_info(0, &e).is_err(), "one unit: not offered");
    let b = unit_at(&mut g, 0, Cid::named("Soaring Scout"), Dest::Base);
    let opts = g.ability_info(0, &e).unwrap().unwrap().options;
    assert!(opts.contains(&a) && opts.contains(&b));
}
