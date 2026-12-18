//! QA regression tests: deck formats round-trip, invariants hold in sample games, fixed bugs stay fixed.
use rb_engine::decks::{self, Deck};
use rb_engine::*;

fn norm(
    d: &Deck,
) -> (Option<usize>, Option<usize>, Vec<(usize, u32)>, Vec<usize>, Vec<(usize, u32)>, Vec<(usize, u32)>) {
    let mut m = d.main_with_champion();
    m.sort();
    let mut b = d.bfs.clone();
    b.sort();
    let mut r = d.runes.clone();
    r.sort();
    let mut s = d.side.clone();
    s.sort();
    (d.legend, d.champion, m, b, r, s)
}

#[test]
fn every_meta_deck_round_trips_through_text_code_and_tts() {
    for e in meta::entries() {
        let d = e.deck();
        let t = decks::from_text(&d.to_text()).unwrap_or_else(|x| panic!("{}: text {x}", e.legend)).deck;
        assert_eq!(norm(&t), norm(&d), "{} via text", e.legend);
        let code = d.to_code().unwrap_or_else(|x| panic!("{}: code {x}", e.legend));
        let c = decks::import(&code).unwrap_or_else(|x| panic!("{}: decode {x}", e.legend)).deck;
        let (a, b) = (norm(&c), norm(&d));
        assert_eq!(
            (a.0, a.2.clone(), a.3.clone(), a.4.clone()),
            (b.0, b.2.clone(), b.3.clone(), b.4.clone()),
            "{} via code",
            e.legend
        );
        let tts = decks::import(&d.to_tts()).unwrap_or_else(|x| panic!("{}: tts {x}", e.legend)).deck;
        assert_eq!(norm(&tts).2.iter().map(|x| x.1).sum::<u32>(), 40, "{} via TTS keeps 40 main-deck cards", e.legend);
        assert!(d.is_legal(), "{} should be legal: {:?}", e.legend, d.validate());
    }
}

#[test]
fn invariants_hold_through_meta_games() {
    let ds: Vec<DeckList> = meta::entries().iter().map(|e| e.deck().playable().unwrap()).collect();
    let p = ai::Policy::default();
    for k in 0..12usize {
        let mut g = Game::with_decks(
            [ds[k % ds.len()].clone(), ds[(k * 7 + 3) % ds.len()].clone()],
            ["A", "B"],
            k as u64,
            None,
        );
        let c0 = qa::card_count(&g);
        let mut steps = 0;
        while g.winner.is_none() && steps < 20000 {
            assert!(ai::ai_step_with(&mut g, [&p, &p]), "game {k} stuck");
            steps += 1;
            if g.pending.is_none() {
                let v = qa::check(&g, c0);
                assert!(v.is_empty(), "game {k}: {v:?}");
            }
        }
        assert!(g.winner.is_some(), "game {k} didn't finish");
    }
}

/// A Reflection token that became a copy and is banished must not turn into a real card.
#[test]
fn banished_copy_token_ceases_to_exist() {
    let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 7, Some(0));
    g.dispatch(0, Action::Mulligan(vec![])).unwrap();
    g.dispatch(1, Action::Mulligan(vec![])).unwrap();
    let uid = g.uid();
    let mut u = Unit::new(uid, Cid::named("Arena Kingpin"), 1);
    u.copy = true;
    g.bfs[0].units.push(u);
    for d in Dom::ALL {
        for _ in 0..2 {
            let r = g.uid();
            g.players[0].runes.push(Rune { uid: r, dom: d, exhausted: false });
        }
    }
    let c0 = qa::card_count(&g) + 1; // + Burn Away, given below
    let before = g.players[1].banished.len();
    let c = g.uid();
    g.players[0].hand.push(Card { uid: c, id: Cid::named("Burn Away") });
    g.dispatch(
        0,
        Action::Play {
            uid: Some(c),
            from_hidden: None,
            loc: None,
            targets: vec![uid],
            accelerate: false,
            discount: false,
            discard_uid: None,
            sac: None,
        },
    )
    .unwrap();
    for _ in 0..40 {
        if let Some(r) = g.pending_req().cloned() {
            let a = ai::ai_choose(&g, &r);
            g.answer(r.player(), a).unwrap();
            continue;
        }
        if g.chain.is_empty() && g.showdown.is_none() {
            break;
        }
        let p = g.priority.unwrap();
        g.dispatch(p, Action::Pass).unwrap();
    }
    assert!(g.unit(uid).is_none());
    assert_eq!(g.players[1].banished.len(), before, "the copy is a token: nothing goes to the banished zone");
    assert_eq!(qa::card_count(&g), c0);
}

/// A real card that became a copy of a token (Shady Spectacles copying a Recruit) is still a card:
/// killed, it goes to its owner's trash as itself; banished, to the banished pile. (QA pass 6 found
/// Shen vanishing this way.)
#[test]
fn a_card_copying_a_token_is_still_a_card() {
    for spell in ["Void Seeker", "Burn Away"] {
        let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 7, Some(0));
        g.dispatch(0, Action::Mulligan(vec![])).unwrap();
        g.dispatch(1, Action::Mulligan(vec![])).unwrap();
        let uid = g.uid();
        let mut u = Unit::new(uid, Cid::named("Recruit"), 1);
        u.orig_id = Some(Cid::named("Eager Apprentice"));
        g.bfs[0].units.push(u);
        for d in Dom::ALL {
            for _ in 0..2 {
                let r = g.uid();
                g.players[0].runes.push(Rune { uid: r, dom: d, exhausted: false });
            }
        }
        let c = g.uid();
        g.players[0].hand.push(Card { uid: c, id: Cid::named(spell) });
        let c0 = qa::card_count(&g);
        assert!(!g.unit(uid).unwrap().is_token());
        g.dispatch(
            0,
            Action::Play {
                uid: Some(c),
                from_hidden: None,
                loc: None,
                targets: vec![uid],
                accelerate: false,
                discount: false,
                discard_uid: None,
                sac: None,
            },
        )
        .unwrap();
        for _ in 0..40 {
            if let Some(r) = g.pending_req().cloned() {
                let a = ai::ai_choose(&g, &r);
                g.answer(r.player(), a).unwrap();
                continue;
            }
            if g.chain.is_empty() && g.showdown.is_none() {
                break;
            }
            let p = g.priority.unwrap();
            g.dispatch(p, Action::Pass).unwrap();
        }
        assert!(g.unit(uid).is_none(), "{spell}: gone from the board");
        let pile = if spell == "Burn Away" { &g.players[1].banished } else { &g.players[1].trash };
        assert!(
            pile.iter().any(|x| x.uid == uid && x.id == Cid::named("Eager Apprentice")),
            "{spell}: the card itself is in the pile: {pile:?}"
        );
        assert_eq!(qa::card_count(&g), c0, "{spell}: nothing vanished");
    }
}

/// Spells whose later choices can't be made aren't offered as playable (Facebreaker with no enemy beside your unit).
#[test]
fn facebreaker_needs_an_enemy_at_the_same_battlefield() {
    let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 7, Some(0));
    g.dispatch(0, Action::Mulligan(vec![])).unwrap();
    g.dispatch(1, Action::Mulligan(vec![])).unwrap();
    for d in Dom::ALL {
        for _ in 0..2 {
            let r = g.uid();
            g.players[0].runes.push(Rune { uid: r, dom: d, exhausted: false });
        }
    }
    let put = |g: &mut Game, pi: usize, bf: usize| {
        let uid = g.uid();
        let mut u = Unit::new(uid, Cid::named("Eager Apprentice"), pi);
        u.exhausted = false;
        g.bfs[bf].units.push(u);
    };
    put(&mut g, 0, 0);
    put(&mut g, 1, 1);
    let c = g.uid();
    g.players[0].hand.push(Card { uid: c, id: Cid::named("Facebreaker") });
    assert!(!g.play_info(0, &Card { uid: c, id: Cid::named("Facebreaker") }, None).ok);
    put(&mut g, 1, 0);
    assert!(g.play_info(0, &Card { uid: c, id: Cid::named("Facebreaker") }, None).ok);
}

/// "Move any number of units" loops (Emperor's Divide and friends) offer each unit once: a unit
/// that can't go (Minotaur Reckoner: units can't move to base) used to be offered again forever,
/// hanging the game when the AI kept choosing it.
#[test]
fn a_unit_that_cant_move_isnt_offered_again() {
    let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 11, Some(0));
    g.dispatch(0, Action::Mulligan(vec![])).unwrap();
    g.dispatch(1, Action::Mulligan(vec![])).unwrap();
    let mk = |g: &mut Game, pi: usize, name: &str, bf: Option<usize>| {
        let uid = g.uid();
        let mut u = Unit::new(uid, Cid::named(name), pi);
        u.exhausted = false;
        match bf {
            Some(i) => g.bfs[i].units.push(u),
            None => g.players[pi].base.push(u),
        }
        uid
    };
    let a = mk(&mut g, 0, "Recruit", Some(0));
    let b = mk(&mut g, 0, "Recruit", Some(0));
    mk(&mut g, 1, "Minotaur Reckoner", None);
    g.bfs[0].ctrl = Some(0);
    for d in Dom::ALL {
        for _ in 0..2 {
            let r = g.uid();
            g.players[0].runes.push(Rune { uid: r, dom: d, exhausted: false });
        }
    }
    let c = g.uid();
    g.players[0].hand.push(Card { uid: c, id: Cid::named("Emperor's Divide") });
    g.dispatch(0, Action::play(c)).unwrap();
    let mut picks = 0;
    for _ in 0..60 {
        if let Some(r) = g.pending_req().cloned() {
            if let Req::PickUnit { options, .. } = &r {
                picks += 1;
                assert!(picks <= 2, "a unit was offered again: {options:?}");
                g.answer(0, Ans::Uid(options.first().copied())).unwrap();
                continue;
            }
            let a = ai::ai_choose(&g, &r);
            g.answer(r.player(), a).unwrap();
            continue;
        }
        if g.chain.is_empty() && g.showdown.is_none() {
            break;
        }
        let p = g.priority.unwrap();
        g.dispatch(p, Action::Pass).unwrap();
    }
    assert!(g.chain.is_empty() && g.pending.is_none(), "the spell resolved");
    assert!([a, b].iter().all(|&u| matches!(g.loc_of(u), Some(Loc::Bf(0)))), "nobody moved to base past the Reckoner");
}

/// An ability another card gives a unit (Dominus: "[A][A]: Ready me") is its own ability, not the
/// unit's own one with the same number: Zed's "Swap with a Shadow Clone" used to be what ran (or
/// was refused) when you tapped Dominus's "Ready me" on Zed.
#[test]
fn a_granted_ability_is_not_the_units_own() {
    let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 13, Some(0));
    g.dispatch(0, Action::Mulligan(vec![])).unwrap();
    g.dispatch(1, Action::Mulligan(vec![])).unwrap();
    let zed = g.uid();
    let mut u = Unit::new(zed, Cid::named("Zed, Without a Sound"), 0);
    u.exhausted = true;
    g.players[0].base.push(u);
    for d in [Dom::Fury, Dom::Mind, Dom::Chaos, Dom::Calm] {
        for _ in 0..2 {
            let r = g.uid();
            g.players[0].runes.push(Rune { uid: r, dom: d, exhausted: false });
        }
    }
    let c = g.uid();
    g.players[0].hand.push(Card { uid: c, id: Cid::named("Dominus") });
    g.dispatch(
        0,
        Action::Play {
            uid: Some(c),
            from_hidden: None,
            loc: None,
            targets: vec![zed],
            accelerate: false,
            discount: false,
            discard_uid: None,
            sac: None,
        },
    )
    .unwrap();
    for _ in 0..20 {
        if let Some(r) = g.pending_req().cloned() {
            let a = ai::ai_choose(&g, &r);
            g.answer(r.player(), a).unwrap();
            continue;
        }
        if g.chain.is_empty() && g.showdown.is_none() {
            break;
        }
        let p = g.priority.unwrap();
        g.dispatch(p, Action::Pass).unwrap();
    }
    let ready =
        g.abilities_of(zed).into_iter().find(|e| e.ab.label == "Ready me").expect("Dominus gave Zed \"Ready me\"");
    assert!(g.ability_info(0, &ready).is_ok(), "offered");
    g.dispatch(0, Action::Ability { payer: ready.payer, src: ready.src, idx: ready.idx, targets: vec![] })
        .expect("and it's the one that runs");
    for _ in 0..20 {
        if let Some(r) = g.pending_req().cloned() {
            let a = ai::ai_choose(&g, &r);
            g.answer(r.player(), a).unwrap();
            continue;
        }
        if g.chain.is_empty() && g.showdown.is_none() {
            break;
        }
        let p = g.priority.unwrap();
        g.dispatch(p, Action::Pass).unwrap();
    }
    assert!(!g.unit(zed).unwrap().exhausted, "Zed is ready");
}
