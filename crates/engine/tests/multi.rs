//! Free-for-all (Skirmish, War) and 2v2 (Magma Chamber): setup, turn order, team points, scoring,
//! the two-player combat limit, choosing an opponent, conceding, replays, and many AI games.
use rb_engine::*;

/// Playable meta lists, one per legend, as deck lists.
fn lists() -> Vec<DeckList> {
    let mut v: Vec<DeckList> = meta::bundled().iter().filter_map(|e| e.deck().playable().ok()).collect();
    v.extend(top::bundled().iter().filter_map(|e| e.deck().playable().ok()));
    v
}
/// `n` decks for a table, picked by `seed`, legal together for `mode`.
fn table(mode: Mode, seed: u64) -> Vec<DeckList> {
    let all = lists();
    let mut k = seed as usize * 7;
    loop {
        let v: Vec<DeckList> = (0..mode.players()).map(|i| all[(k + i * 11) % all.len()].clone()).collect();
        if mode.seat_issues(&v).is_empty() {
            return v;
        }
        k += 1;
    }
}
fn game(mode: Mode, seed: u64, first: Option<usize>) -> Game {
    let decks = table(mode, seed);
    let names: Vec<String> = (0..decks.len()).map(|i| format!("P{}", i + 1)).collect();
    let nr: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
    Game::with_mode(decks, &nr, seed, first, mode)
}
fn keep_all(g: &mut Game) {
    for i in 0..g.players.len() {
        g.dispatch(i, Action::Mulligan(vec![])).unwrap();
    }
    settle(g);
}
/// Answer prompts (AI) and pass until nothing is pending.
fn settle(g: &mut Game) {
    for _ in 0..80 {
        if g.winner.is_some() {
            break;
        }
        if let Some(r) = g.pending_req().cloned() {
            let x = ai::ai_choose(g, &r);
            g.answer(r.player(), x).unwrap();
            continue;
        }
        if g.chain.is_empty() && g.showdown.is_none() {
            break;
        }
        let p = g.priority.unwrap();
        g.dispatch(p, Action::Pass).unwrap();
    }
}
fn n(s: &str) -> Cid {
    Cid::named(s)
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

#[test]
fn setup_follows_each_mode() {
    for mode in Mode::MULTI {
        for seed in 1..6 {
            let decks = table(mode, seed);
            let g = game(mode, seed, Some(1));
            assert_eq!(g.players.len(), mode.players());
            assert_eq!(g.bfs.len(), 3, "{mode:?}: three battlefields");
            assert_eq!(
                g.victory(),
                if mode == Mode::Duo { 11 } else { 8 }
                    + g.bfs.iter().filter(|b| def(b.id).name == "Aspirant's Climb").count() as i32
            );
            // Skirmish: one from each player; War and 2v2: the first player's sit out
            for (k, b) in g.bfs.iter().enumerate() {
                let seat = if mode == Mode::Ffa3 { (1 + k) % 3 } else { (2 + k) % 4 };
                assert!(
                    decks[seat].bfs.contains(&b.id),
                    "{mode:?} seed {seed}: battlefield {k} comes from seat {seat}"
                );
            }
            assert!(g.players.iter().all(|p| p.hand.len() == 4));
            let teams: Vec<usize> = (0..g.players.len()).map(|i| g.team[i]).collect();
            if mode == Mode::Duo {
                assert_eq!(teams, vec![0, 1, 0, 1]);
                assert!(g.same_team(0, 2) && g.foe(0, 1));
            } else {
                assert_eq!(teams, (0..mode.players()).collect::<Vec<_>>());
            }
        }
    }
}

#[test]
fn first_turns_and_turn_order() {
    for mode in Mode::MULTI {
        let mut g = game(mode, 3, Some(1));
        keep_all(&mut g);
        let n = g.players.len();
        // the first player skips their first draw
        assert_eq!(g.active, 1);
        assert_eq!(g.players[1].hand.len(), 4, "{mode:?}: first player doesn't draw on turn 1");
        assert_eq!(g.players[1].runes.len(), 2);
        // turn order goes round; the last player channels one more rune on their first turn
        let mut order = vec![g.active];
        for _ in 0..n - 1 {
            let a = g.active;
            g.dispatch(a, Action::EndTurn).unwrap();
            for _ in 0..50 {
                if let Some(r) = g.pending_req().cloned() {
                    let x = ai::ai_choose(&g, &r);
                    g.answer(r.player(), x).unwrap();
                } else if g.priority != Some(g.active) || !g.chain.is_empty() {
                    let p = g.priority.unwrap();
                    g.dispatch(p, Action::Pass).unwrap();
                } else {
                    break;
                }
            }
            order.push(g.active);
            assert_eq!(g.players[g.active].hand.len(), 5, "{mode:?}: later players draw");
        }
        assert_eq!(order, (0..n).map(|k| (1 + k) % n).collect::<Vec<_>>(), "{mode:?}");
        let last = (1 + n - 1) % n;
        assert_eq!(g.players[last].runes.len(), 3, "{mode:?}: the last player channels 3 on their first turn");
        for &p in &order[1..n - 1] {
            assert_eq!(g.players[p].runes.len(), 2, "{mode:?}: seat {p}");
        }
    }
}

#[test]
fn teammates_share_points_and_score_each_battlefield_once() {
    let mut g = game(Mode::Duo, 2, Some(0));
    keep_all(&mut g);
    // seat 0 conquers battlefield 0: seats 0 and 2 both have the point
    let u = unit_at(&mut g, 0, n("Recruit"), Dest::Base);
    g.dispatch(0, Action::Move { uids: vec![u], dest: Dest::Bf(0) }).unwrap();
    for _ in 0..40 {
        if let Some(r) = g.pending_req().cloned() {
            let x = ai::ai_choose(&g, &r);
            g.answer(r.player(), x).unwrap();
        } else if g.showdown.is_some() || !g.chain.is_empty() {
            let p = g.priority.unwrap();
            g.dispatch(p, Action::Pass).unwrap();
        } else {
            break;
        }
    }
    assert_eq!(g.bfs[0].ctrl, Some(0));
    assert!(
        g.bfs[0].units.iter().any(|x| x.uid == u),
        "{:?}",
        g.log.iter().rev().take(6).map(|l| l.text.clone()).collect::<Vec<_>>()
    );
    assert_eq!((g.players[0].points, g.players[2].points, g.players[1].points, g.players[3].points), (1, 1, 0, 0));
    // the teammate can't score the same battlefield this turn
    assert!(g.team_scored(2, 0));
    // a teammate's units shut the battlefield to you; an enemy's don't
    let a = unit_at(&mut g, 2, n("Recruit"), Dest::Base);
    assert!(
        !g.can_move_to(a, Dest::Bf(0)),
        "seat 0's units are there: open={} units={:?} team={:?} loc={:?}",
        g.bf_open(2, 0),
        g.bfs[0].units.iter().map(|x| (x.uid, x.ctrl)).collect::<Vec<_>>(),
        g.team,
        g.loc_of(a)
    );
    assert!(g.can_move_to(a, Dest::Bf(1)));
    // victory needs 11, and a team wins together
    for p in [1, 3] {
        g.players[p].points = 11;
    }
    let x = unit_at(&mut g, 0, n("Recruit"), Dest::Base);
    g.dispatch(0, Action::Move { uids: vec![x], dest: Dest::Bf(1) }).unwrap();
    for _ in 0..40 {
        if g.winner.is_some() {
            break;
        }
        if let Some(r) = g.pending_req().cloned() {
            let x = ai::ai_choose(&g, &r);
            g.answer(r.player(), x).unwrap();
        } else if g.showdown.is_some() || !g.chain.is_empty() {
            let p = g.priority.unwrap();
            g.dispatch(p, Action::Pass).unwrap();
        } else {
            break;
        }
    }
    assert!(g.winner.is_some_and(|w| w == 1 || w == 3), "the team on 11 wins at the next cleanup: {:?}", g.winner);
}

#[test]
fn combat_is_only_ever_between_two_players() {
    let mut g = game(Mode::Ffa3, 4, Some(0));
    keep_all(&mut g);
    unit_at(&mut g, 1, n("Recruit"), Dest::Bf(0));
    g.bfs[0].ctrl = Some(1);
    let a = unit_at(&mut g, 0, n("Recruit"), Dest::Base);
    let c = unit_at(&mut g, 2, n("Recruit"), Dest::Base);
    assert!(g.can_move_to(a, Dest::Bf(0)) && g.can_move_to(c, Dest::Bf(0)), "one other player there: open");
    g.dispatch(0, Action::Move { uids: vec![a], dest: Dest::Bf(0) }).unwrap();
    assert!(!g.can_move_to(c, Dest::Bf(0)), "two players there: closed to a third");
    assert!(!g.bf_open(2, 0) && g.bf_open(0, 0) && g.bf_open(1, 0));
    // a controlled battlefield with nobody on it, contested by someone: closed to the rest
    g.bfs[1].ctrl = Some(1);
    g.bfs[1].contested = Some(0);
    assert!(!g.bf_open(2, 1));
}

#[test]
fn choosing_an_opponent_asks_when_there_are_several() {
    let mut g = game(Mode::Ffa4, 5, Some(0));
    keep_all(&mut g);
    let o = Cid::named("Mindsplitter");
    let uid = g.uid();
    g.players[0].hand.push(Card { uid, id: o });
    for _ in 0..8 {
        let r = g.uid();
        g.players[0].runes.push(Rune { uid: r, dom: def(o).domain.unwrap(), exhausted: false });
    }
    g.dispatch(0, Action::play(uid)).unwrap();
    let mut asked = false;
    for _ in 0..30 {
        if let Some(r) = g.pending_req().cloned() {
            if let Req::Mode { prompt, options, .. } = &r {
                if prompt.starts_with("Choose an opponent") {
                    asked = true;
                    assert_eq!(options.len(), 3);
                    g.answer(0, Ans::Mode(1)).unwrap();
                    continue;
                }
            }
            let x = ai::ai_choose(&g, &r);
            g.answer(r.player(), x).unwrap();
            continue;
        }
        if !g.chain.is_empty() {
            let p = g.priority.unwrap();
            g.dispatch(p, Action::Pass).unwrap();
        } else {
            break;
        }
    }
    assert!(asked, "Mindsplitter asks which opponent");
    assert_eq!(g.last_opp, Some(2), "the second listed opponent (turn order after seat 0) is seat 2");
}

#[test]
fn conceding_a_free_for_all_removes_the_player() {
    let mut g = game(Mode::Ffa3, 6, Some(0));
    keep_all(&mut g);
    let u = unit_at(&mut g, 1, n("Recruit"), Dest::Bf(0));
    g.bfs[0].ctrl = Some(1);
    g.dispatch(1, Action::Concede).unwrap();
    assert!(g.out[1] && g.winner.is_none());
    assert!(g.unit(u).is_none() && g.bfs[0].ctrl.is_none(), "their units and control leave with them");
    assert_eq!(g.live(), vec![0, 2]);
    assert_eq!(g.next_seat(0), 2, "turns skip them");
    // ending the turn goes to seat 2, then back to 0
    g.dispatch(0, Action::EndTurn).unwrap();
    assert_eq!(g.active, 2);
    // the last opponent conceding hands the win to the one left
    g.dispatch(2, Action::Concede).unwrap();
    assert_eq!(g.winner, Some(0));
    // 2v2: the whole team loses
    let mut g = game(Mode::Duo, 6, Some(0));
    keep_all(&mut g);
    g.dispatch(2, Action::Concede).unwrap();
    assert!(g.winner.is_some_and(|w| w == 1 || w == 3));
    // the active player conceding mid-turn passes the turn on
    let mut g = game(Mode::Ffa4, 7, Some(0));
    keep_all(&mut g);
    g.dispatch(0, Action::Concede).unwrap();
    assert_eq!(g.active, 1);
    assert_eq!(g.priority, Some(1));
}

#[test]
fn the_final_point_needs_every_battlefield_in_a_free_for_all() {
    let mut g = game(Mode::Ffa3, 8, Some(0));
    keep_all(&mut g);
    g.players[0].points = 7;
    let u = unit_at(&mut g, 0, n("Recruit"), Dest::Base);
    let hand = g.players[0].hand.len();
    g.dispatch(0, Action::Move { uids: vec![u], dest: Dest::Bf(0) }).unwrap();
    for _ in 0..40 {
        if let Some(r) = g.pending_req().cloned() {
            let x = ai::ai_choose(&g, &r);
            g.answer(r.player(), x).unwrap();
        } else if g.showdown.is_some() || !g.chain.is_empty() {
            let p = g.priority.unwrap();
            g.dispatch(p, Action::Pass).unwrap();
        } else {
            break;
        }
    }
    assert_eq!(g.bfs[0].ctrl, Some(0));
    assert_eq!(g.players[0].points, 7, "one of three battlefields: no final point");
    assert_eq!(g.players[0].hand.len(), hand + 1, "a card instead");
    assert!(g.winner.is_none());
}

#[test]
fn a_multiplayer_replay_plays_back_the_same() {
    for mode in Mode::MULTI {
        let decks = table(mode, 9);
        let names = ["You", "B", "C", "D"];
        let mut r = replay::Replay::with_mode(&decks, &names[..mode.players()], 9, None, 0, mode);
        let mut g = r.start().unwrap();
        let pol = ai::Policy::new(ai::Level::Normal);
        let mut steps = 0;
        while g.winner.is_none() && steps < 6000 && g.turn_num < 40 {
            if !ai::ai_step_with(&mut g, [&pol]) {
                break;
            }
            steps += 1;
        }
        r.finish(&g);
        let r2 = replay::Replay::from_json(&r.to_json()).unwrap();
        assert_eq!(r2.mode, mode);
        let (states, err) = r2.states().unwrap();
        assert!(err.is_none(), "{mode:?}: {err:?}");
        assert_eq!(states.last().unwrap().state_hash(), g.state_hash(), "{mode:?}");
        assert_eq!(r2.points.len(), mode.players());
    }
}

#[test]
fn table_rules_for_2v2() {
    let all = lists();
    let mut d = vec![all[0].clone(), all[1].clone(), all[0].clone(), all[2].clone()];
    let issues = Mode::Duo.seat_issues(&d);
    assert!(issues.iter().any(|(s, w)| *s == 2 && w.contains("Teammates can't both play")), "{issues:?}");
    assert!(issues.iter().any(|(s, w)| *s == 2 && w.contains("Teammates can't both bring")), "{issues:?}");
    // Master Yi, Wuju Bladesman is banned in 2v2 only
    if let Some(yi) = all.iter().find(|x| def(x.legend).name == "Master Yi, Wuju Bladesman") {
        d[1] = yi.clone();
        assert!(Mode::Duo.seat_issues(&d).iter().any(|(s, w)| *s == 1 && w.contains("banned in 2v2")));
        assert!(Mode::Ffa4.seat_issues(&d).is_empty());
    }
    assert!(!Mode::Ffa3.seat_issues(&all[..2]).is_empty(), "wrong number of decks");
}

/// Many whole AI games in every mode: they end, and the board never breaks the multiplayer rules.
#[test]
fn ai_games_in_every_mode() {
    let seeds: u64 = std::env::var("QA_MULTI_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(6);
    let mut done = 0;
    for mode in Mode::MULTI {
        for seed in 0..seeds {
            let mut g = game(mode, 100 + seed, None);
            let pols = [ai::Policy::new(ai::Level::Normal), ai::Policy::new(ai::Level::Easy)];
            let mut steps = 0;
            while g.winner.is_none() && steps < 20_000 && g.turn_num < 120 {
                if !ai::ai_step_with(&mut g, [&pols[0], &pols[1], &pols[0], &pols[1]]) {
                    break;
                }
                steps += 1;
                if steps % 25 == 0 {
                    for (i, b) in g.bfs.iter().enumerate() {
                        let mut who: Vec<usize> = b.units.iter().map(|u| u.ctrl).collect();
                        who.sort();
                        who.dedup();
                        assert!(who.len() <= 2, "{mode:?} seed {seed}: three players at battlefield {i}: {who:?}");
                        if who.len() == 2 {
                            assert!(g.foe(who[0], who[1]), "{mode:?} seed {seed}: teammates share battlefield {i}");
                        }
                    }
                    if mode == Mode::Duo {
                        assert_eq!(g.players[0].points, g.players[2].points);
                        assert_eq!(g.players[1].points, g.players[3].points);
                    }
                }
            }
            let w = g.winner.unwrap_or_else(|| {
                panic!(
                    "{mode:?} seed {seed}: no winner after {steps} steps, turn {}: {:?}",
                    g.turn_num,
                    g.log.iter().rev().take(8).map(|l| l.text.clone()).collect::<Vec<_>>()
                )
            });
            assert!(g.players[w].points >= g.victory() || g.live().iter().all(|&o| g.same_team(o, w)));
            done += 1;
        }
    }
    assert_eq!(done, 3 * seeds as usize);
}

/// The Hard AI (look-ahead) handles a table: a few turns of a 4-player game with Hard in every seat.
#[test]
fn hard_ai_at_a_table() {
    let mut g = game(Mode::Ffa4, 21, Some(0));
    let hard = ai::Policy::quick(ai::Level::Hard);
    let t = std::time::Instant::now();
    let mut steps = 0;
    while g.winner.is_none() && g.turn_num < 6 && steps < 3000 {
        if !ai::ai_step_with(&mut g, [&hard]) {
            break;
        }
        steps += 1;
    }
    assert!(g.turn_num >= 6 || g.winner.is_some(), "stuck at turn {} after {steps} steps", g.turn_num);
    eprintln!("Hard FFA4: {} steps, turn {}, {:.1}s", steps, g.turn_num, t.elapsed().as_secs_f32());
}
