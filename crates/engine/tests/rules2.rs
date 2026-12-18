//! Second QA round: rules probes against the Core Rules (Oct 9, 2026). Rule numbers in test names.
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
fn mv(uids: Vec<u32>, d: Dest) -> Action {
    Action::Move { uids, dest: d }
}
fn n(s: &str) -> Cid {
    Cid::named(s)
}
/// Pass/answer (with the AI) until no chain, showdown or prompt remains.
fn settle_all(g: &mut Game) {
    for _ in 0..80 {
        if g.winner.is_some() {
            break;
        }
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
fn clear_board(g: &mut Game) {
    for p in 0..2 {
        g.players[p].base.clear();
        g.players[p].hand.clear();
    }
    for b in g.bfs.iter_mut() {
        b.units.clear();
        b.ctrl = None;
    }
}

// ------------------------------------------------------------------ combat results (468.3)

#[test]
fn both_sides_left_is_no_result_468_3_d() {
    // A stunned defender deals no damage (424.1.b); a 2-Might attacker can't kill it. Both remain:
    // attackers are recalled and nobody wins the combat, so "When I win a combat, draw 1" doesn't fire.
    let mut g = jv();
    clear_board(&mut g);
    g.bfs[0].ctrl = Some(1);
    let d = unit_at(&mut g, 1, n("Corrupt Enforcer"), Dest::Bf(0));
    g.unit_mut(d).unwrap().stunned = true;
    let a = unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Base);
    let hand = g.players[1].hand.len();
    g.dispatch(0, mv(vec![a], Dest::Bf(0))).unwrap();
    settle_all(&mut g);
    assert!(g.unit(d).is_some() && g.unit(a).is_some());
    assert_eq!(g.bfs[0].ctrl, Some(1));
    assert!(g.players[0].base.iter().any(|u| u.uid == a), "attacker recalled");
    assert_eq!(g.players[1].hand.len(), hand, "defender didn't win the combat, so no draw");
}

#[test]
fn defender_wiping_attackers_wins_468_3_a() {
    let mut g = jv();
    clear_board(&mut g);
    g.bfs[0].ctrl = Some(1);
    let d = unit_at(&mut g, 1, n("Corrupt Enforcer"), Dest::Bf(0));
    let m = g.might(g.unit(d).unwrap());
    let a = unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Base);
    assert!(m > 2, "Corrupt Enforcer kills the Poro");
    let hand = g.players[1].hand.len();
    g.dispatch(0, mv(vec![a], Dest::Bf(0))).unwrap();
    settle_all(&mut g);
    assert!(g.unit(a).is_none());
    assert_eq!(g.players[1].hand.len(), hand + 1, "only the defender's units remain: it wins, draw 1");
}

// ------------------------------------------------------------------ scoring (471-473)

#[test]
fn hold_can_give_the_final_point_473_1_a_1() {
    let mut g = jv();
    clear_board(&mut g);
    g.players[0].points = 7;
    g.bfs[0].ctrl = Some(0);
    unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Bf(0));
    g.dispatch(0, Action::EndTurn).unwrap();
    to_my_turn(&mut g);
    assert_eq!(g.winner, Some(0), "holding gives the 8th point: the Final Point rule covers conquering only");
}

#[test]
fn final_point_rule_applies_at_or_above_victory_minus_one_473_1_b() {
    // Tied at 8 (no winner yet): conquering without having scored every battlefield draws instead.
    let mut g = jv();
    clear_board(&mut g);
    g.players[0].points = 8;
    g.players[1].points = 8;
    let u = unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Base);
    g.dispatch(0, mv(vec![u], Dest::Bf(0))).unwrap();
    settle_all(&mut g);
    assert_eq!(g.players[0].points, 8);
    assert!(g.winner.is_none());
}

#[test]
fn score_each_battlefield_once_per_turn_472() {
    let mut g = jv();
    clear_board(&mut g);
    let u = unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Base); // any unit; we put it back by hand
    g.dispatch(0, mv(vec![u], Dest::Bf(0))).unwrap();
    settle_all(&mut g);
    assert_eq!(g.players[0].points, 1);
    // lose it and retake it the same turn
    let i = g.bfs[0].units.iter().position(|x| x.uid == u).unwrap();
    let mut x = g.bfs[0].units.remove(i);
    x.exhausted = false;
    g.players[0].base.push(x);
    g.bfs[0].ctrl = None;
    g.dispatch(0, mv(vec![u], Dest::Bf(0))).unwrap();
    settle_all(&mut g);
    assert_eq!(g.players[0].points, 1, "no second point for the same battlefield this turn");
}

// ------------------------------------------------------------------ burn out (432)

#[test]
fn empty_deck_and_trash_burns_out_until_the_opponent_wins_432_3() {
    let mut g = jv();
    g.players[0].deck.clear();
    g.players[0].trash.clear();
    g.dispatch(0, Action::EndTurn).unwrap();
    to_my_turn(&mut g);
    assert_eq!(g.winner, Some(1), "each draw attempt burns out again until the opponent reaches the Victory Score");
}

#[test]
fn burn_n_past_the_deck_burns_out_432_1() {
    // Burn 3 with 1 card left: move 1, burn out (trash shuffled in, opponent +1), then move 2 more.
    let mut g = jv();
    clear_board(&mut g);
    runes(&mut g, 0, Dom::Chaos, 6);
    let keep: Vec<Card> = g.players[0].deck.drain(..).collect();
    g.players[0].deck.push(keep[0].clone());
    g.players[0].trash.extend(keep[1..6].iter().cloned());
    let c = give(&mut g, 0, n("Death Mark"));
    let before = g.players[1].points;
    g.dispatch(0, Action::play(c)).unwrap();
    settle_all(&mut g);
    assert_eq!(g.players[1].points, before + 1, "Burning past the deck is a burn out");
}

// ------------------------------------------------------------------ keywords

#[test]
fn deflect_taxes_opponents_only_809() {
    let mut g = jv();
    clear_board(&mut g);
    let p = unit_at(&mut g, 0, n("Pouty Poro"), Dest::Base);
    assert_eq!(g.deflect_tax(0, p), 0, "your own spells don't pay Deflect");
    assert_eq!(g.deflect_tax(1, p), 1);
}

#[test]
fn ganking_needed_for_battlefield_to_battlefield_810() {
    let mut g = jv();
    clear_board(&mut g);
    let a = unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Bf(0));
    assert!(!g.can_move_to(a, Dest::Bf(1)));
    assert!(g.can_move_to(a, Dest::Base));
}

#[test]
fn stun_ends_at_end_of_turn_424_1_a_2() {
    let mut g = jv();
    clear_board(&mut g);
    let a = unit_at(&mut g, 1, n("Stalwart Poro"), Dest::Base);
    g.unit_mut(a).unwrap().stunned = true;
    g.dispatch(0, Action::EndTurn).unwrap();
    assert!(!g.unit(a).unwrap().stunned);
}

#[test]
fn hidden_card_not_playable_the_turn_it_was_hidden_811() {
    let mut g = jv();
    clear_board(&mut g);
    runes(&mut g, 0, Dom::Body, 3);
    g.bfs[0].ctrl = Some(0);
    unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Bf(0));
    let c = give(&mut g, 0, n("Pakaa Cub"));
    g.dispatch(0, Action::Hide { uid: c, bf: 0 }).unwrap();
    let card = g.bfs[0].facedown.as_ref().unwrap().card.clone();
    assert!(!g.play_info(0, &card, Some(0)).ok, "gains Reaction only from the next turn");
}

#[test]
fn hide_needs_a_battlefield_you_control_811() {
    let mut g = jv();
    clear_board(&mut g);
    runes(&mut g, 0, Dom::Body, 3);
    let c = give(&mut g, 0, n("Pakaa Cub"));
    let card = g.players[0].hand.iter().find(|x| x.uid == c).unwrap().clone();
    assert!(g.hide_info(0, &card).is_err());
}

#[test]
fn accelerate_costs_one_energy_and_one_matching_power_805() {
    let mut g = jv();
    clear_board(&mut g);
    g.players[0].runes.clear();
    runes(&mut g, 0, Dom::Fury, 6);
    let c = give(&mut g, 0, n("Blazing Scorcher"));
    let a = Action::Play {
        uid: Some(c),
        from_hidden: None,
        loc: None,
        targets: vec![],
        accelerate: true,
        discount: false,
        discard_uid: None,
        sac: None,
    };
    g.dispatch(0, a).unwrap();
    let u = g.players[0].base.iter().find(|u| u.uid == c).unwrap();
    assert!(!u.exhausted, "accelerated units enter ready");
    let used = g.players[0].runes.iter().filter(|r| r.exhausted).count() + (6 - g.players[0].runes.len());
    assert_eq!(used, 6, "5 Energy + [1][Fury] = 6 runes' worth");
}

#[test]
fn units_enter_exhausted_gear_enters_ready_143_149() {
    let mut g = jv();
    clear_board(&mut g);
    runes(&mut g, 0, Dom::Fury, 6);
    let c = give(&mut g, 0, n("Serrated Dirk"));
    g.dispatch(0, Action::play(c)).unwrap();
    settle_all(&mut g);
    let gr = g.players[0].gear.iter().find(|x| x.uid == c).unwrap();
    assert!(!gr.exhausted);
}

#[test]
fn mighty_is_five_or_more_708() {
    let mut g = jv();
    clear_board(&mut g);
    let a = unit_at(&mut g, 0, n("Petty Officer"), Dest::Base);
    assert_eq!(g.might(g.unit(a).unwrap()), 5);
    assert!(g.mighty(g.unit(a).unwrap()));
}

#[test]
fn assault_only_attacking_shield_only_defending_807_814() {
    let mut g = jv();
    clear_board(&mut g);
    let a = unit_at(&mut g, 0, n("Daring Poro"), Dest::Base);
    let d = unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Base);
    let (ua, ud) = (g.unit(a).unwrap().clone(), g.unit(d).unwrap().clone());
    assert_eq!(g.might_with(&ua, Some(Some(Role::Att)), None), 3);
    assert_eq!(g.might_with(&ua, Some(Some(Role::Def)), None), 2);
    assert_eq!(g.might_with(&ud, Some(Some(Role::Def)), None), 3);
    assert_eq!(g.might_with(&ud, Some(Some(Role::Att)), None), 2);
}

#[test]
fn tank_and_backline_on_one_unit_assigner_picks_467_2_c_8() {
    let l = vec![
        AssignEntry { uid: 1, name: "", might: 3, damage: 0, lethal: 3, tank: true, backline: true },
        AssignEntry { uid: 2, name: "", might: 2, damage: 0, lethal: 2, tank: false, backline: false },
    ];
    assert!(assign_error(&l, 3, &[(1, 3)]).is_none(), "treat it as Tank");
    assert!(assign_error(&l, 2, &[(2, 2)]).is_none(), "or as Backline");
    assert!(assign_error(&l, 3, &[(2, 2), (1, 1)]).is_none(), "Backline reading");
}

#[test]
fn equipment_recalled_when_its_unit_dies_at_a_battlefield_436_4_a() {
    let mut g = jv();
    clear_board(&mut g);
    runes(&mut g, 0, Dom::Fury, 8);
    g.bfs[0].ctrl = Some(1);
    let a = unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Base);
    let c = give(&mut g, 0, n("Serrated Dirk"));
    g.dispatch(0, Action::play(c)).unwrap();
    settle_all(&mut g);
    g.dispatch(0, Action::Ability { payer: c, src: c, idx: AB_EQUIP, targets: vec![a] }).unwrap();
    settle_all(&mut g);
    assert_eq!(g.attached_to(a).len(), 1, "equipped");
    unit_at(&mut g, 1, n("Petty Officer"), Dest::Bf(0));
    g.dispatch(0, mv(vec![a], Dest::Bf(0))).unwrap();
    settle_all(&mut g);
    assert!(g.unit(a).is_none());
    let gr = g.players[0].gear.iter().find(|x| x.uid == c).expect("the Dirk stays on the board");
    assert!(gr.attached.is_none() && gr.at.is_none(), "detached and recalled to base");
}

#[test]
fn deathknell_not_on_banish_or_bounce_808() {
    let mut g = jv();
    clear_board(&mut g);
    runes(&mut g, 0, Dom::Order, 6);
    g.bfs[0].ctrl = Some(1);
    let s = unit_at(&mut g, 1, n("Watchful Sentry"), Dest::Bf(0));
    let hand = g.players[1].hand.len();
    let c = give(&mut g, 0, n("Burn Away"));
    g.dispatch(
        0,
        Action::Play {
            uid: Some(c),
            from_hidden: None,
            loc: None,
            targets: vec![s],
            accelerate: false,
            discount: false,
            discard_uid: None,
            sac: None,
        },
    )
    .unwrap();
    settle_all(&mut g);
    assert!(g.unit(s).is_none());
    assert_eq!(g.players[1].hand.len(), hand, "banished, not killed: no Deathknell draw");
}

#[test]
fn temporary_only_at_its_controllers_beginning_816() {
    let mut g = jv();
    clear_board(&mut g);
    let s = unit_at(&mut g, 1, n("Sprite"), Dest::Base);
    g.unit_mut(s).unwrap().temporary = true;
    // ending player 0's turn starts player 1's: the Sprite dies at the start of *their* Beginning Phase
    let t = unit_at(&mut g, 0, n("Sprite"), Dest::Base);
    g.unit_mut(t).unwrap().temporary = true;
    g.dispatch(0, Action::EndTurn).unwrap();
    settle_all(&mut g);
    assert!(g.unit(s).is_none());
    assert!(g.unit(t).is_some());
}

#[test]
fn mulligan_at_most_two_117() {
    let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 7, Some(0));
    assert_eq!(g.players[0].hand.len(), 4, "opening hand of 4 (116)");
    let ids: Vec<u32> = g.players[0].hand.iter().map(|c| c.uid).collect();
    g.dispatch(0, Action::Mulligan(ids.clone())).unwrap();
    let kept = g.players[0].hand.iter().filter(|c| ids.contains(&c.uid)).count();
    assert_eq!(kept, 2, "only 2 set aside");
    assert_eq!(g.players[0].hand.len(), 4);
}

#[test]
fn rune_pool_empties_at_end_of_turn_317_2_d() {
    let mut g = jv();
    g.players[0].pool_e = 3;
    g.players[0].pool_p = 1;
    g.dispatch(0, Action::EndTurn).unwrap();
    assert_eq!((g.players[0].pool_e, g.players[0].pool_p), (0, 0));
}

#[test]
fn standard_move_exhausts_and_exhausted_units_cant_move_144() {
    let mut g = jv();
    clear_board(&mut g);
    let a = unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Base);
    let b = unit_at(&mut g, 0, n("Daring Poro"), Dest::Base);
    g.unit_mut(b).unwrap().exhausted = true;
    assert!(g.dispatch(0, mv(vec![b], Dest::Bf(0))).is_err());
    g.dispatch(0, mv(vec![a], Dest::Bf(0))).unwrap();
    assert!(g.unit(a).unwrap().exhausted);
}

#[test]
fn units_cant_move_during_a_showdown_144() {
    let mut g = jv();
    clear_board(&mut g);
    let a = unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Base);
    let b = unit_at(&mut g, 0, n("Daring Poro"), Dest::Base);
    g.dispatch(0, mv(vec![a], Dest::Bf(0))).unwrap();
    assert!(g.showdown.is_some());
    assert!(g.dispatch(0, mv(vec![b], Dest::Bf(0))).is_err());
}

#[test]
fn normal_speed_cards_not_in_showdowns_358() {
    let mut g = jv();
    clear_board(&mut g);
    runes(&mut g, 0, Dom::Fury, 6);
    let a = unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Base);
    let c = give(&mut g, 0, n("Blazing Scorcher"));
    g.dispatch(0, mv(vec![a], Dest::Bf(0))).unwrap();
    assert!(g.showdown.is_some());
    let card = g.players[0].hand.iter().find(|x| x.uid == c).unwrap().clone();
    assert!(!g.play_info(0, &card, None).ok);
}

#[test]
fn tie_at_victory_score_is_not_a_win_194_2_b() {
    let mut g = jv();
    g.players[0].points = 8;
    g.players[1].points = 8;
    g.dispatch(0, Action::EndTurn).unwrap();
    assert!(g.winner.is_none());
}

#[test]
fn buff_only_one_counter_702_3() {
    let mut g = jv();
    clear_board(&mut g);
    let a = unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Base);
    g.unit_mut(a).unwrap().buff = true;
    assert_eq!(g.might(g.unit(a).unwrap()), 3);
}

#[test]
fn repeat_c_is_the_spells_domain_power() {
    // Bellows Breath (Mind): [Repeat] [1][C]. Fury runes can't pay the [C].
    let mut g = jv();
    clear_board(&mut g);
    g.players[0].runes.clear();
    runes(&mut g, 0, Dom::Mind, 2);
    runes(&mut g, 0, Dom::Fury, 2);
    unit_at(&mut g, 1, n("Stalwart Poro"), Dest::Bf(0));
    g.bfs[0].ctrl = Some(1);
    let c = give(&mut g, 0, n("Bellows Breath"));
    let card = g.players[0].hand.iter().find(|x| x.uid == c).unwrap().clone();
    let info = g.play_info(0, &card, None);
    eprintln!("{:?} {:?} {:?}", info.reason, info.can_discount, info.extra_label);
    assert!(info.ok && info.can_discount, "2 Mind + 2 Fury runes: [1][Mind] + [1][Mind] works");
    g.players[0].runes.clear();
    runes(&mut g, 0, Dom::Mind, 1);
    runes(&mut g, 0, Dom::Fury, 3);
    let info = g.play_info(0, &card, None);
    assert!(info.ok && !info.can_discount, "only one Mind rune: the Repeat [C] can't be paid with Fury");
}

#[test]
fn flow_a_is_any_domain_c_is_the_cards() {
    // Brittle Steel (Fury): [Flow] [4][C]. From trash: 4 Energy + Fury power.
    let mut g = jv();
    clear_board(&mut g);
    g.players[0].runes.clear();
    runes(&mut g, 0, Dom::Mind, 6);
    let uid = g.uid();
    g.players[0].trash.push(Card { uid, id: n("Brittle Steel") });
    runes(&mut g, 1, Dom::Fury, 1);
    let gid = g.uid();
    g.players[1].gear.push(Gear {
        uid: gid,
        id: n("Serrated Dirk"),
        owner: 1,
        ctrl: 1,
        exhausted: false,
        temporary: false,
        attached: None,
        at: None,
        empowered: false,
    });
    let card = g.players[0].trash.iter().find(|x| x.uid == uid).unwrap().clone();
    assert!(!g.play_info(0, &card, None).ok, "Mind runes can't pay Flow [C] for a Fury card");
    runes(&mut g, 0, Dom::Fury, 1);
    assert!(g.play_info(0, &card, None).ok);
}

#[test]
fn unique_one_copy_per_deck_825() {
    let lib = DeckId::Jinx.list();
    let mut d = rb_engine::decks::Deck::from_list(&lib);
    let cape = rb_engine::catalog::catalog().by_name("Forgefire Cape").unwrap();
    d.main.push((cape, 2));
    assert!(d.validate().iter().any(|i| i.error && i.msg.contains("Unique")));
}

#[test]
fn legion_needs_another_card_this_turn_812() {
    let mut g = jv();
    clear_board(&mut g);
    g.players[0].runes.clear();
    runes(&mut g, 0, Dom::Fury, 3);
    let c = give(&mut g, 0, n("Noxus Hopeful"));
    let card = g.players[0].hand.iter().find(|x| x.uid == c).unwrap().clone();
    assert!(!g.play_info(0, &card, None).ok, "4 Energy without Legion; only 3 runes");
    let d = give(&mut g, 0, n("Stupefy"));
    runes(&mut g, 0, Dom::Mind, 1);
    let s = unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Base);
    g.dispatch(
        0,
        Action::Play {
            uid: Some(d),
            from_hidden: None,
            loc: None,
            targets: vec![s],
            accelerate: false,
            discount: false,
            discard_uid: None,
            sac: None,
        },
    )
    .unwrap();
    settle_all(&mut g);
    assert!(g.play_info(0, &card, None).ok, "Legion: costs 2 less after another card");
}

#[test]
fn hidden_plays_for_free_next_turn_811() {
    let mut g = jv();
    clear_board(&mut g);
    runes(&mut g, 0, Dom::Body, 3);
    g.bfs[0].ctrl = Some(0);
    unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Bf(0));
    let c = give(&mut g, 0, n("Pakaa Cub"));
    g.dispatch(0, Action::Hide { uid: c, bf: 0 }).unwrap();
    g.dispatch(0, Action::EndTurn).unwrap();
    // opponent's turn: the facedown card has Reaction now; it can be played when we get priority
    let card = g.bfs[0].facedown.as_ref().map(|f| f.card.clone());
    if let Some(card) = card {
        let info = g.play_info(0, &card, Some(0));
        assert!(
            info.cost.as_ref().is_none_or(|c| c.energy == 0 && c.power == 0 && c.rainbow == 0),
            "costs [0] from hidden"
        );
    }
}

#[test]
fn hunt_gains_xp_on_conquer_and_hold_823() {
    let mut g = jv();
    clear_board(&mut g);
    let h = unit_at(&mut g, 0, n("Gemhand Hunter"), Dest::Base);
    g.dispatch(0, mv(vec![h], Dest::Bf(0))).unwrap();
    settle_all(&mut g);
    assert_eq!(g.players[0].xp, 1, "conquer");
    g.dispatch(0, Action::EndTurn).unwrap();
    to_my_turn(&mut g);
    if g.bfs[0].ctrl == Some(0) {
        assert_eq!(g.players[0].xp, 2, "hold");
    }
}

#[test]
fn level_is_active_at_n_xp_824() {
    let mut g = jv();
    clear_board(&mut g);
    let h = unit_at(&mut g, 0, n("Gemhand Hunter"), Dest::Base);
    g.players[0].xp = 5;
    assert_eq!(g.might(g.unit(h).unwrap()), 2);
    g.players[0].xp = 6;
    assert_eq!(g.might(g.unit(h).unwrap()), 3);
}

#[test]
fn disarm_shrinks_an_enemy_when_attacking_831() {
    let mut g = jv();
    clear_board(&mut g);
    g.bfs[0].ctrl = Some(1);
    let d = unit_at(&mut g, 1, n("Petty Officer"), Dest::Bf(0));
    let a = unit_at(&mut g, 0, n("Trinket Peddler"), Dest::Base);
    g.dispatch(0, mv(vec![a], Dest::Bf(0))).unwrap();
    for _ in 0..20 {
        if let Some(r) = g.pending_req().cloned() {
            let x = ai::ai_choose(&g, &r);
            g.answer(r.player(), x).unwrap();
            continue;
        }
        if g.chain.is_empty() {
            break;
        }
        let p = g.priority.unwrap();
        g.dispatch(p, Action::Pass).unwrap();
    }
    assert_eq!(g.might(g.unit(d).unwrap()), 4, "Disarm: -1 this turn when I attack");
}

#[test]
fn ambush_is_a_reaction_to_a_battlefield_with_your_units_822() {
    let mut g = jv();
    clear_board(&mut g);
    runes(&mut g, 0, Dom::Order, 4);
    let c = give(&mut g, 0, n("Soulspinner"));
    unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Bf(1));
    g.bfs[1].ctrl = Some(0);
    let card = g.players[0].hand.iter().find(|x| x.uid == c).unwrap().clone();
    let info = g.play_info(0, &card, None);
    assert!(
        info.ok && info.locs.as_ref().is_some_and(|l| l.contains(&Dest::Bf(1))),
        "may go to the battlefield with my units"
    );
    assert!(!info.locs.as_ref().unwrap().contains(&Dest::Bf(0)), "not to one without my units");
}

#[test]
fn quick_draw_attaches_on_play_819() {
    let mut g = jv();
    clear_board(&mut g);
    runes(&mut g, 0, Dom::Fury, 4);
    let a = unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Base);
    let c = give(&mut g, 0, n("Long Sword"));
    g.dispatch(
        0,
        Action::Play {
            uid: Some(c),
            from_hidden: None,
            loc: None,
            targets: vec![a],
            accelerate: false,
            discount: false,
            discard_uid: None,
            sac: None,
        },
    )
    .unwrap();
    settle_all(&mut g);
    assert_eq!(g.attached_to(a).len(), 1);
}

#[test]
fn action_cards_not_on_the_opponents_turn_outside_showdowns_806() {
    let mut g = jv();
    clear_board(&mut g);
    runes(&mut g, 1, Dom::Fury, 4);
    unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Bf(0));
    g.bfs[0].ctrl = Some(0);
    let c = give(&mut g, 1, n("Void Seeker"));
    // player 0 plays a spell, player 1 gets priority on the chain (closed state): Action isn't enough
    runes(&mut g, 0, Dom::Mind, 2);
    let s = give(&mut g, 0, n("Stupefy"));
    let tgt = g.bfs[0].units[0].uid;
    g.dispatch(
        0,
        Action::Play {
            uid: Some(s),
            from_hidden: None,
            loc: None,
            targets: vec![tgt],
            accelerate: false,
            discount: false,
            discard_uid: None,
            sac: None,
        },
    )
    .unwrap();
    g.dispatch(0, Action::Pass).unwrap();
    assert_eq!(g.priority, Some(1));
    let card = g.players[1].hand.iter().find(|x| x.uid == c).unwrap().clone();
    assert!(!g.play_info(1, &card, None).ok, "closed state needs Reaction (358)");
}

#[test]
fn showdown_ends_when_both_pass_in_a_row_347_2() {
    let mut g = jv();
    clear_board(&mut g);
    let a = unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Base);
    g.dispatch(0, mv(vec![a], Dest::Bf(0))).unwrap();
    assert!(g.showdown.is_some());
    g.dispatch(0, Action::Pass).unwrap();
    assert!(g.showdown.is_some(), "one pass isn't enough");
    g.dispatch(1, Action::Pass).unwrap();
    assert!(g.showdown.is_none());
    assert_eq!(g.bfs[0].ctrl, Some(0));
}

// ------------------------------------------------------------------ cost rulings re-checked against card text

#[test]
fn raging_firebrand_discounts_the_next_spell_not_a_unit() {
    let mut g = jv();
    clear_board(&mut g);
    g.players[0].runes.clear();
    runes(&mut g, 0, Dom::Fury, 6);
    let f = give(&mut g, 0, n("Raging Firebrand"));
    let fe = def(n("Raging Firebrand")).energy as usize;
    g.dispatch(0, Action::play(f)).unwrap();
    settle_all(&mut g);
    let u = give(&mut g, 0, n("Blazing Scorcher"));
    let card = g.players[0].hand.iter().find(|x| x.uid == u).unwrap().clone();
    assert_eq!(
        g.play_info(0, &card, None).cost.unwrap().energy,
        def(n("Blazing Scorcher")).energy,
        "a unit isn't discounted (text: next spell)"
    );
    let s = give(&mut g, 0, n("Void Seeker"));
    let card = g.players[0].hand.iter().find(|x| x.uid == s).unwrap().clone();
    assert_eq!(g.base_cost(0, card.id, false, false).energy, 0, "Void Seeker (3) costs 0 after -5");
    let _ = fe;
}

#[test]
fn hunters_circle_discount_lets_an_exact_play_through() {
    let mut g = jv();
    clear_board(&mut g);
    g.players[0].runes.clear();
    g.bfs[0].id = n("Hunters' Circle");
    g.bfs[0].ctrl = Some(0);
    unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Bf(0));
    let e = def(n("Vanguard Sergeant")).energy as usize;
    runes(&mut g, 0, Dom::Order, e - 1);
    let c = give(&mut g, 0, n("Vanguard Sergeant"));
    let card = g.players[0].hand.iter().find(|x| x.uid == c).unwrap().clone();
    let info = g.play_info(0, &card, None);
    assert!(info.ok, "{} runes pay a {}-cost unit played to Hunters' Circle", e - 1, e);
    assert_eq!(info.locs.clone().unwrap(), vec![Dest::Bf(0)]);
    g.dispatch(
        0,
        Action::Play {
            uid: Some(c),
            from_hidden: None,
            loc: Some(Dest::Bf(0)),
            targets: vec![],
            accelerate: false,
            discount: false,
            discard_uid: None,
            sac: None,
        },
    )
    .unwrap();
    assert!(g.unit(c).is_some());
    assert_eq!(g.players[0].pool_e, 0, "no refund on top of the discount");
}

#[test]
fn ornns_forge_discount_is_a_real_cost_reduction() {
    let mut g = jv();
    clear_board(&mut g);
    g.players[0].runes.clear();
    g.bfs[0].id = n("Ornn's Forge");
    g.bfs[0].ctrl = Some(0);
    unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Bf(0));
    let c = give(&mut g, 0, n("Recurve Bow")); // 2 Energy gear
    runes(&mut g, 0, Dom::Fury, 1);
    let card = g.players[0].hand.iter().find(|x| x.uid == c).unwrap().clone();
    assert!(g.play_info(0, &card, None).ok, "2-cost gear with 1 rune while controlling Ornn's Forge");
    g.dispatch(0, Action::play(c)).unwrap();
    settle_all(&mut g);
    let d = give(&mut g, 0, n("Recurve Bow"));
    runes(&mut g, 0, Dom::Fury, 1);
    let card = g.players[0].hand.iter().find(|x| x.uid == d).unwrap().clone();
    assert!(!g.play_info(0, &card, None).ok, "only the first gear each turn");
}

#[test]
fn seal_power_is_its_domain_164_2_b() {
    let mut g = jv();
    g.players[0].runes.clear();
    g.players[0].pool_dom.push(Dom::Fury);
    let mind = Cost { energy: 0, power: 1, dom: Some(Dom::Mind), dom2: None, rainbow: 0 };
    let fury = Cost { energy: 0, power: 1, dom: Some(Dom::Fury), dom2: None, rainbow: 0 };
    let any = Cost { energy: 0, power: 0, dom: None, dom2: None, rainbow: 1 };
    assert!(g.pay_plan(0, &mind).is_none(), "Seal of Rage's Fury Power can't pay a Mind cost");
    assert!(g.pay_plan(0, &fury).is_some());
    assert!(g.pay_plan(0, &any).is_some(), "but it pays [A]");
}

#[test]
fn meta_decks_pass_the_tournament_checks() {
    for e in meta::entries() {
        let d = e.deck();
        let errs: Vec<String> = d.validate().into_iter().filter(|i| i.error).map(|i| i.msg).collect();
        assert!(errs.is_empty(), "{}: {:?}", d.name, errs);
    }
}

#[test]
fn deflect_is_paid_when_playing_from_face_down_809_811() {
    let mut g = jv();
    clear_board(&mut g);
    g.players[0].runes.clear();
    g.bfs[0].ctrl = Some(0);
    unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Bf(0));
    let p = unit_at(&mut g, 1, n("Pouty Poro"), Dest::Bf(0)); // Deflect
    let uid = g.uid();
    g.bfs[0].facedown = Some(Facedown { card: Card { uid, id: n("Hidden Blade") }, owner: 0, turn: 0 });
    assert!(
        g.dispatch(
            0,
            Action::Play {
                uid: None,
                from_hidden: Some(0),
                loc: None,
                targets: vec![p],
                accelerate: false,
                discount: false,
                discard_uid: None,
                sac: None
            }
        )
        .is_err(),
        "no rune for the Deflect [A]"
    );
    runes(&mut g, 0, Dom::Fury, 1);
    g.dispatch(
        0,
        Action::Play {
            uid: None,
            from_hidden: Some(0),
            loc: None,
            targets: vec![p],
            accelerate: false,
            discount: false,
            discard_uid: None,
            sac: None,
        },
    )
    .unwrap();
    assert_eq!(g.players[0].runes.len(), 0, "the rune was recycled for Deflect");
}

#[test]
fn deflect_is_paid_for_a_triggered_choice_809() {
    // Riptide Rex: "When you play me, deal 6 to an enemy unit at a battlefield." The only enemy has Deflect.
    let mut g = jv();
    clear_board(&mut g);
    g.players[0].runes.clear();
    let rex = def(n("Riptide Rex"));
    runes(&mut g, 0, Dom::Mind, (rex.energy.max(rex.power)) as usize);
    let p = unit_at(&mut g, 1, n("Pouty Poro"), Dest::Bf(1));
    g.bfs[1].ctrl = Some(1);
    let c = give(&mut g, 0, n("Riptide Rex"));
    let a = Action::Play {
        uid: Some(c),
        from_hidden: None,
        loc: Some(Dest::Base),
        targets: vec![],
        accelerate: false,
        discount: false,
        discard_uid: None,
        sac: None,
    };
    g.dispatch(0, a).unwrap();
    settle_all(&mut g);
    assert!(g.unit(p).is_none(), "Rex kills the Poro");
    assert_eq!(g.players[0].runes.len(), 6 - 2 - 1, "2 recycled for Rex's Power, 1 more for Deflect");
}

#[test]
fn pyke_can_pay_his_extra_cost_from_face_down() {
    let mut g = jv();
    clear_board(&mut g);
    g.players[0].runes.clear();
    runes(&mut g, 0, Dom::Fury, 1);
    g.bfs[0].ctrl = Some(0);
    unit_at(&mut g, 0, n("Stalwart Poro"), Dest::Bf(0));
    let uid = g.uid();
    g.bfs[0].facedown = Some(Facedown { card: Card { uid, id: n("Pyke, Dockside Butcher") }, owner: 0, turn: 0 });
    let card = g.bfs[0].facedown.as_ref().unwrap().card.clone();
    let info = g.play_info(0, &card, Some(0));
    assert!(info.ok && info.can_discount);
    g.dispatch(
        0,
        Action::Play {
            uid: None,
            from_hidden: Some(0),
            loc: Some(Dest::Bf(0)),
            targets: vec![],
            accelerate: false,
            discount: true,
            discard_uid: None,
            sac: None,
        },
    )
    .unwrap();
    settle_all(&mut g);
    let u = g.unit(uid).unwrap();
    assert!(!u.exhausted && g.might(u) == 4, "paid [C]: ready and +2 (2 Might + 2)");
}

// ------------------------------------------------------------------ Chosen Champion (108.3)

#[test]
fn a_dead_chosen_champion_stays_in_the_trash_108_3_c() {
    let mut g = jv();
    clear_board(&mut g);
    for d in [Dom::Fury, Dom::Chaos] {
        runes(&mut g, 0, d, 6);
    }
    let champ = g.players[0].champion.clone().expect("champion in its zone");
    g.dispatch(
        0,
        Action::Play {
            uid: Some(champ.uid),
            from_hidden: None,
            loc: Some(Dest::Base),
            targets: vec![],
            accelerate: false,
            discount: false,
            discard_uid: None,
            sac: None,
        },
    )
    .unwrap();
    settle_all(&mut g);
    assert!(g.players[0].champion.is_none(), "played out of the zone");
    assert!(g.unit(champ.uid).is_some(), "on the board");
    // walk it into a 7-Might defender
    g.bfs[0].ctrl = Some(1);
    unit_at(&mut g, 1, n("Thousand-Tailed Watcher"), Dest::Bf(0));
    g.unit_mut(champ.uid).unwrap().exhausted = false;
    g.dispatch(0, mv(vec![champ.uid], Dest::Bf(0))).unwrap();
    settle_all(&mut g);
    assert!(g.unit(champ.uid).is_none(), "killed in combat");
    assert!(g.players[0].trash.iter().any(|c| c.uid == champ.uid), "in the trash");
    assert!(g.players[0].champion.is_none(), "the zone stays empty (108.3.c)");
    assert!(g.dispatch(0, Action::play(champ.uid)).is_err(), "it can't be played again");
}

#[test]
fn a_free_play_out_of_the_trash_says_so() {
    let mut g = jv();
    clear_board(&mut g);
    let dead = Card { uid: g.uid(), id: n("Stalwart Poro") };
    g.players[0].trash.push(dead.clone());
    g.bfs[0].ctrl = Some(1);
    unit_at(&mut g, 1, n("Thousand-Tailed Watcher"), Dest::Bf(0));
    let m = unit_at(&mut g, 0, n("Glasc Mixologist"), Dest::Base);
    g.dispatch(0, mv(vec![m], Dest::Bf(0))).unwrap();
    settle_all(&mut g);
    assert!(g.unit(m).is_none(), "Mixologist died");
    assert!(
        g.log.iter().any(|l| l.text.contains("Stalwart Poro from the trash")),
        "{:?}",
        g.log.iter().rev().take(8).map(|l| l.text.clone()).collect::<Vec<_>>()
    );
}

#[test]
fn a_prompt_knows_which_card_is_asking() {
    // a play: Lightning Rush asks which card to draw
    let mut g = jv();
    clear_board(&mut g);
    for d in [Dom::Fury, Dom::Chaos] {
        runes(&mut g, 0, d, 4);
    }
    let lr = give(&mut g, 0, n("Lightning Rush"));
    g.dispatch(0, Action::play(lr)).unwrap();
    for _ in 0..10 {
        if g.pending.is_some() {
            break;
        }
        let p = g.priority.unwrap();
        g.dispatch(p, Action::Pass).unwrap();
    }
    assert!(g.pending_req().is_some(), "Lightning Rush asks");
    assert_eq!(g.ask_src, Some(n("Lightning Rush")));
    // a trigger: Glasc Mixologist's Deathknell
    let mut g = jv();
    clear_board(&mut g);
    let pu = g.uid();
    g.players[0].trash.push(Card { uid: pu, id: n("Stalwart Poro") });
    g.bfs[0].ctrl = Some(1);
    unit_at(&mut g, 1, n("Thousand-Tailed Watcher"), Dest::Bf(0));
    let m = unit_at(&mut g, 0, n("Glasc Mixologist"), Dest::Base);
    g.dispatch(0, mv(vec![m], Dest::Bf(0))).unwrap();
    for _ in 0..40 {
        if let Some(r) = g.pending_req().cloned() {
            if r.player() == 0 && r.prompt().starts_with("Glasc") {
                break;
            }
            let a = ai::ai_choose(&g, &r);
            g.answer(r.player(), a).unwrap();
            continue;
        }
        let Some(p) = g.priority else { break };
        g.dispatch(p, Action::Pass).unwrap();
    }
    assert!(g.pending_req().is_some_and(|r| r.prompt().starts_with("Glasc")), "the Deathknell asks you");
    assert_eq!(g.ask_src, Some(n("Glasc Mixologist")));
}
