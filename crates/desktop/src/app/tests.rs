//! The app driven through its own frames: whole games, every screen, random input.

const H: usize = 0;
const A: usize = 1;
use super::*;

/// The app's own turn loop (worker-thread AI, prompts, auto-pass) finishes whole games at every level.
#[test]
fn app_loop_finishes_games_at_every_level() {
    for (k, lv) in [ai::Level::Easy, ai::Level::Normal, ai::Level::Hard].into_iter().enumerate() {
        let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 11 + k as u64, None);
        let mut app = App::blank();
        app.level = lv;
        let me = ai::Policy::default();
        let mut now = 0.0;
        for _ in 0..200_000 {
            if g.winner.is_some() {
                break;
            }
            now += 1.0;
            // "you": answer prompts and act on your priority like a player would
            // a prompt decides whose move it is: one aimed at the other seat isn't ours to answer
            let mine = match g.pending_req() {
                Some(r) => r.player() == H,
                None => {
                    (g.phase == Phase::Mulligan && !g.mull[H])
                        || (g.priority == Some(H)
                            && ((g.chain.is_empty() && g.showdown.is_none()) || app.should_stop(&g)))
                }
            };
            if mine {
                ai::ai_step_with(&mut g, [&me, &me]);
                app.last_change = now;
                continue;
            }
            app.tick(&mut g, now);
            if app.thinking.is_some() {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            // a stuck state: nobody can act
            if g.winner.is_none() && g.pending_req().is_none() && g.priority.is_none() && g.phase != Phase::Mulligan {
                panic!(
                    "{lv:?}: no one has priority: phase {:?} step {:?} turn {} chain {} sd {:?} log {:?}",
                    g.phase,
                    g.step,
                    g.turn_num,
                    g.chain.len(),
                    g.showdown.is_some(),
                    g.log.iter().rev().take(4).map(|l| l.text.clone()).collect::<Vec<_>>()
                );
            }
        }
        assert!(g.winner.is_some(), "{lv:?}: game didn't finish (turn {})", g.turn_num);
    }
}

/// Drive the app's own game to the end: the AI plays your side, the app's AI the other.
const RUNES_EXPORT: &str = include_str!("../../../engine/tests/data/runes_export.txt");
fn play_in_app(app: &mut App, stop_at_turn: u32) {
    let me = ai::Policy::default();
    let mut now = 0.0;
    for _ in 0..200_000 {
        let mut g = app.g.take().unwrap();
        if g.winner.is_some() || g.turn_num >= stop_at_turn {
            app.g = Some(g);
            break;
        }
        now += 1.0;
        let mine = g.pending_req().is_some_and(|r| r.player() == H)
            || (g.phase == Phase::Mulligan && !g.mull[H])
            || (g.priority == Some(H) && ((g.chain.is_empty() && g.showdown.is_none()) || app.should_stop(&g)));
        if mine {
            ai::ai_step_with(&mut g, [&me, &me]);
            app.last_change = now;
        } else {
            app.tick(&mut g, now);
        }
        if app.thinking.is_some() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        app.g = Some(g);
        app.poll_live(now);
    }
}
/// A daily puzzle: solving it counts (first try), Restart puts the position back and counts a
/// try, giving up fails it, Show Solution plays the line to the win, Back returns to the page.
/// Endless scores solves and a shown solution ends the run. The puzzle's opponent never plays a
/// card in an Easy puzzle, and in a Medium one the app's best reply still loses to the line.
#[test]
fn puzzles_count_restart_fail_show_and_go_back() {
    use rb_engine::puzzle::{self as pz, Opp};
    use rb_engine::replay::Input;
    let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let file = std::env::temp_dir().join(format!("rb_puzzles_{}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    std::env::set_var("RB_PUZZLES_FILE", &file);
    let b = pz::bundle();
    assert!(!b.puzzles.is_empty(), "puzzles come with the app");
    let ctx = egui::Context::default();
    let size = vec2(1480.0, 920.0);
    let mut app = App::blank();
    let t = puzzle_ui::today();
    let p = b.puzzles.iter().find(|p| p.opp == Opp::Passive && p.turns == 1).expect("an Easy puzzle");
    app.start_puzzle(p, Some(t), None, 0.0);
    assert!(app.screen == Screen::Game && app.puzzle.is_some());
    ui_frame(&mut app, &ctx, size, 0.1, vec![]);
    assert_eq!(app.seat, p.me, "you sit where the winning side sat");
    assert!(app.g.as_ref().unwrap().players[1 - p.me].hand.is_empty(), "an Easy puzzle's opponent has no cards");
    // solve it
    {
        let g = app.g.as_mut().unwrap();
        for i in &p.solution {
            assert!(pz::apply(g, i), "{}: the solution applies", p.id);
        }
    }
    ui_frame(&mut app, &ctx, size, 1.0, vec![]);
    assert_eq!(app.puzzle.as_ref().unwrap().state, puzzle_ui::Run::Solved);
    assert_eq!(app.pz.log.days.get(&t), Some(&puzzle_ui::Day::Solved(1)));
    assert_eq!(app.pz.log.streak(t), 1);
    // again: Restart is the position, a second try
    app.on_btn_for_test(Btn::PzRestart, 2.0);
    {
        let r = app.puzzle.as_ref().unwrap();
        assert_eq!((r.state, r.tries), (puzzle_ui::Run::Playing, 2));
    }
    assert!(
        app.g.as_ref().unwrap().winner.is_none()
            && app.g.as_ref().unwrap().turn_num == app.puzzle.as_ref().unwrap().start.turn_num
    );
    // give up: ending the turn fails it, and the day stays solved
    {
        let g = app.g.as_mut().unwrap();
        g.dispatch(p.me, Action::EndTurn).unwrap();
    }
    ui_frame(&mut app, &ctx, size, 3.0, vec![]);
    assert_eq!(app.puzzle.as_ref().unwrap().state, puzzle_ui::Run::Failed);
    assert_eq!(app.pz.log.days.get(&t), Some(&puzzle_ui::Day::Solved(1)), "a later miss doesn't undo a solve");
    // Show Solution plays the line to the win
    app.on_btn_for_test(Btn::PzShow, 4.0);
    let mut tt = 5.0;
    for _ in 0..(p.solution.len() + 5) {
        ui_frame(&mut app, &ctx, size, tt, vec![]);
        tt += 1.0;
    }
    assert_eq!(app.puzzle.as_ref().unwrap().state, puzzle_ui::Run::Shown);
    assert_eq!(app.g.as_ref().unwrap().winner, Some(p.me));
    // back to the page: the puzzle and its game are gone
    app.on_btn_for_test(Btn::PzBack, tt);
    ui_frame(&mut app, &ctx, size, tt + 0.1, vec![]);
    assert!(app.screen == Screen::Puzzles && app.puzzle.is_none() && app.g.is_none());
    // a day you saw the solution of first doesn't count
    let q = b.puzzles.iter().find(|q| q.id != p.id && q.turns == 1).unwrap();
    app.start_puzzle(q, Some(t - 1), None, tt);
    app.on_btn_for_test(Btn::PzShow, tt + 1.0);
    assert_eq!(app.pz.log.days.get(&(t - 1)), Some(&puzzle_ui::Day::Revealed));
    assert_eq!(app.pz.log.streak(t), 1, "a shown day breaks the streak behind today");
    // Endless: a solve scores; showing a solution ends the run
    app.on_btn_for_test(Btn::PzBack, tt + 2.0);
    ui_frame(&mut app, &ctx, size, tt + 2.1, vec![]);
    app.on_puzzle_btn(Btn::PzLevel(0), tt + 3.0);
    app.on_puzzle_btn(Btn::PzEndless, tt + 3.0);
    let e = app.puzzle.as_ref().map(|r| r.p).expect("Endless started");
    assert!(e.level == pz::Level::Easy && app.puzzle.as_ref().unwrap().day.is_none());
    {
        let g = app.g.as_mut().unwrap();
        for i in &e.solution {
            pz::apply(g, i);
        }
    }
    ui_frame(&mut app, &ctx, size, tt + 4.0, vec![]);
    assert_eq!((app.pz.score, app.pz.log.best[0]), (1, 1));
    app.on_btn_for_test(Btn::PzNext, tt + 5.0);
    assert!(app
        .puzzle
        .as_ref()
        .is_some_and(|r| r.p.id != e.id || b.puzzles.iter().filter(|p| p.level == pz::Level::Easy).count() == 1));
    app.on_btn_for_test(Btn::PzShow, tt + 6.0);
    assert_eq!(app.pz.score, 0, "a shown solution ends the run");
    assert_eq!(app.pz.log.best[0], 1);
    // the log is saved
    let saved: String = std::fs::read_to_string(&file).unwrap();
    assert!(saved.contains("Solved") && saved.contains("Revealed"));
    // a Medium puzzle: you play the line, the app answers with its best reply; the line still wins
    if let Some(m) = b.puzzles.iter().find(|p| p.opp == Opp::Best) {
        app.start_puzzle(m, None, Some(m.level), 0.0);
        let me = m.me;
        let mut mine: Vec<Input> = m.solution.iter().filter(|i| i.player() == me).cloned().collect();
        mine.reverse();
        let mut now = 1.0;
        for _ in 0..4000 {
            if app.puzzle.as_ref().is_none_or(|r| r.state != puzzle_ui::Run::Playing) {
                break;
            }
            let g = app.g.as_mut().unwrap();
            if pz::actor(g) == Some(me) {
                let ok = mine.last().is_some_and(|i| {
                    let mut c = g.clone();
                    pz::apply(&mut c, i)
                });
                let i = if ok {
                    mine.pop().unwrap()
                } else {
                    // their reply took another road: find the win from here
                    match pz::forced_win(g, me, app.puzzle.as_ref().unwrap().deadline, Opp::Best, 200_000, 8) {
                        pz::Found::Win(l) => {
                            mine = l.into_iter().filter(|i| i.player() == me).collect();
                            mine.reverse();
                            mine.pop().unwrap()
                        }
                        f => panic!("{}: no win after the app's reply: {f:?}", m.id),
                    }
                };
                assert!(pz::apply(g, &i));
                app.last_change = now;
            }
            ui_frame(&mut app, &ctx, size, now, vec![]);
            now += 0.7;
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(
            app.puzzle.as_ref().unwrap().state,
            puzzle_ui::Run::Solved,
            "{}: solved against the best reply",
            m.id
        );
    }
    std::env::remove_var("RB_PUZZLES_FILE");
    let _ = std::fs::remove_file(&file);
}

#[test]
fn goldfish_plays_from_the_library_and_the_opponent_never_acts() {
    let ctx = egui::Context::default();
    let mut app = App::blank();
    app.on_menu_btn(Btn::Decks, &ctx, 0.0);
    app.deck_sel = 0;
    app.on_menu_btn(Btn::Goldfish(0), &ctx, 0.0);
    assert!(app.screen == Screen::Game && app.goldfish.is_some() && app.mtch.is_none());
    let seed = app.live.as_ref().unwrap().seed;
    assert!(app.live.as_ref().unwrap().label.starts_with("Goldfish · "));
    assert_eq!(app.g.as_ref().unwrap().first, 0);
    play_in_app(&mut app, 999);
    let g = app.g.as_ref().unwrap();
    assert_eq!(g.winner, Some(0), "{}", g.win_reason);
    assert!(
        g.players[1].base.is_empty() && g.players[1].gear.is_empty() && g.players[1].hand.len() >= 4,
        "the goldfish played something"
    );
    assert!(App::your_turn(g, 0) >= 3);
    // the replay is kept, but it isn't a result
    let r = saved(seed).expect("goldfish replay saved");
    assert!(crate::stats::Rec::of(&r).is_none());
    // again, going second: the next battlefield pairing
    let k = app.goldfish.as_ref().unwrap().k;
    app.on_btn_for_test(Btn::Goldfish(1), 1.0);
    assert_eq!(app.g.as_ref().unwrap().first, 1);
    assert_eq!(app.goldfish.as_ref().map(|x| (x.k, x.first)), Some((k + 1, false)));
    // back to the deck
    app.on_btn_for_test(Btn::GoldfishDone, 2.0);
    assert!(app.screen == Screen::Decks && app.goldfish.is_none() && app.deck_sel == 0);
    // a real game afterwards isn't a goldfish game
    app.start_match(3.0);
    app.quick_launch(3.0);
    assert!(app.screen == Screen::Game && app.goldfish.is_none());
}

#[test]
fn goldfish_with_every_library_deck_finishes_and_replays_the_same() {
    let ctx = egui::Context::default();
    let mut app = App::blank();
    app.on_menu_btn(Btn::Decks, &ctx, 0.0);
    let n = app.library.len();
    let mut played = 0;
    for i in 0..n {
        if app.library[i].playable.is_err() {
            continue;
        }
        for first in [true, false] {
            app.deck_sel = i;
            app.on_menu_btn(Btn::Goldfish(if first { 0 } else { 1 }), &ctx, i as f64);
            let seed = app.live.as_ref().unwrap().seed;
            play_in_app(&mut app, 999);
            let g = app.g.as_ref().unwrap();
            let name = &app.library[i].name;
            assert_eq!(g.winner, Some(0), "{name}: {}", g.win_reason);
            assert_eq!(g.first, if first { 0 } else { 1 });
            // the goldfish never plays a card by itself or takes an offer; a card of yours can still make
            // it play one (Promising Future plays a unit for each player, "ignoring its cost")
            // (a token your card hands every player, "Goldfish plays a Recruit token", is forced too)
            assert!(
                g.log
                    .iter()
                    .filter(|l| l.text.starts_with("Goldfish plays"))
                    .all(|l| l.text.contains("ignoring its cost")
                        || (l.text.starts_with("Goldfish plays a ") && l.text.ends_with(" token"))),
                "{name}: the goldfish played a card by itself: {:?}",
                g.log
                    .iter()
                    .filter(|l| l.text.starts_with("Goldfish plays"))
                    .map(|l| l.text.clone())
                    .collect::<Vec<_>>()
            );
            assert!(
                !g.log.iter().any(|l| l.text.starts_with("Goldfish") && l.text.contains("Gold token")),
                "{name}: the goldfish took a Gold token"
            );
            // the replay rebuilds to the same end
            let r = saved(seed).unwrap_or_else(|| panic!("{name}: no replay"));
            let (states, err) = r.states().unwrap();
            assert!(err.is_none(), "{name}: {err:?}");
            assert_eq!(states.last().unwrap().state_hash(), g.state_hash(), "{name}: replay ends elsewhere");
            assert!(crate::stats::Rec::of(&r).is_none());
            // tidy up, so 44 goldfish replays don't crowd out other tests' ones
            if let Some(s) = crate::replays::list().into_iter().find(|s| s.r.seed == seed) {
                let _ = std::fs::remove_file(&s.path);
            }
            played += 1;
            app.screen = Screen::Decks;
            app.goldfish = None;
        }
    }
    assert!(played >= 40, "{played}");
}

#[test]
fn a_pasted_collection_shows_what_decks_miss_and_feeds_theorycraft() {
    let _l = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let file = std::env::temp_dir().join(format!("rb-coll-app-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    std::env::set_var("RB_COLLECTION_FILE", &file);
    let ctx = egui::Context::default();
    let mut app = App::blank();
    assert!(app.coll.is_none() && app.short_of(0).is_none());
    // theorycraft can't go owned-only without a collection
    app.on_menu_btn(Btn::Theory, &ctx, 0.0);
    app.on_menu_btn(Btn::TOwned(1), &ctx, 0.0);
    assert!(!app.theory.as_ref().unwrap().owned_only);
    // paste: the Jinx starter, one Gust short (if it runs Gust), no runes
    app.screen = Screen::Decks;
    app.deck_sel = 0;
    let d = app.library[0].deck.clone();
    let mut text = String::from("All My Cards\n");
    let (c0, n0) = d.main[0];
    for (i, n) in rb_engine::collection::needs(&d, true) {
        let c = rb_engine::catalog::catalog().get(i);
        if c.is_rune() {
            continue;
        }
        let n = if i == c0 { n - 1 } else { n };
        if n > 0 {
            text += &format!("{n} {}\n", c.full);
        }
    }
    app.on_menu_btn(Btn::Coll, &ctx, 0.0);
    {
        let b = app.coll_box.as_mut().unwrap();
        b.text = text.clone();
        b.parsed_for = text.clone();
        b.result = Some(rb_engine::collection::parse(&text));
    }
    assert!(matches!(app.coll_box.as_ref().unwrap().result, Some(Ok(ref p)) if p.unknown_n == 0 && !p.has_runes()));
    app.on_menu_btn(Btn::CollSave, &ctx, 0.0);
    assert!(app.coll_box.is_none() && app.coll.is_some());
    let s = app.short_of(0).unwrap();
    assert_eq!(
        (s.all_n, s.all.len(), s.all[0].card, s.all[0].short()),
        (1, 1, c0, 1),
        "only the copy we left out; runes aren't charged"
    );
    assert_eq!(n0 - 1, app.coll.as_ref().unwrap().owned.get(&c0).copied().unwrap_or(0));
    // it's on disk for next time
    assert_eq!(App::blank().coll.map(|c| c.owned), app.coll.as_ref().map(|c| c.owned.clone()));
    // owned-only theorycraft is allowed now
    app.on_menu_btn(Btn::TOwned(1), &ctx, 0.0);
    assert!(app.theory.as_ref().unwrap().owned_only);
    // clearing takes two clicks
    app.on_menu_btn(Btn::Coll, &ctx, 0.0);
    app.on_menu_btn(Btn::CollClear, &ctx, 0.0);
    assert!(app.coll.is_some());
    app.on_menu_btn(Btn::CollClear, &ctx, 0.0);
    assert!(app.coll.is_none() && !file.exists());
    std::env::remove_var("RB_COLLECTION_FILE");
}

#[test]
fn top_decks_are_a_library_group_and_a_re_pull_is_approved_then_reverted() {
    let _l = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let file = std::env::temp_dir().join(format!("rb-top-upd-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    std::env::set_var("RB_TOP_UPDATE_FILE", &file);
    let ctx = egui::Context::default();
    let mut app = App::blank();
    assert!(app.top_updated.is_none() && !rb_engine::top::is_updated());
    // one built-in deck per legend, all legal and named apart
    let tops: Vec<usize> = (0..app.library.len()).filter(|&i| app.library[i].top.is_some()).collect();
    assert_eq!(tops.len(), rb_engine::top::all_legends().len());
    assert!(tops
        .iter()
        .all(|&i| app.library[i].builtin && app.library[i].meta.is_none() && app.library[i].errors() == 0));
    let mut names: Vec<&str> = tops.iter().map(|&i| app.library[i].name.as_str()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), tops.len());
    // the AI plays the top Azir list
    let azir = |app: &App| {
        app.library
            .iter()
            .position(|d| d.top.is_some_and(|k| rb_engine::top::entries()[k].legend.starts_with("Azir")))
            .unwrap()
    };
    let before = app.library[azir(&app)].deck.to_code().unwrap();
    app.slots[1] = azir(&app);
    app.screen = Screen::Decks;
    app.on_menu_btn(Btn::TopUpd, &ctx, 0.0);
    assert!(app.screen == Screen::TopUpdate && app.top_view.is_some());
    // the sites aren't reachable here: preview a made-up re-pull
    app.top_view = Some(top_ui::sample());
    let v = app.top_view.as_ref().unwrap();
    assert_eq!(v.picks.len(), tops.len());
    assert!(v.changed() >= 2, "Jinx gets a best-of, Azir a new list");
    assert!(!rb_engine::top::is_updated(), "nothing changes until approved");
    app.on_top_btn(Btn::TopApprove, 1.0);
    assert!(rb_engine::top::is_updated() && app.top_updated.is_some() && file.exists());
    assert_eq!(app.screen, Screen::Decks);
    assert_eq!(app.slots[1], azir(&app), "the AI keeps the Azir top deck");
    assert_ne!(app.library[app.slots[1]].deck.to_code().unwrap(), before, "with its new list");
    let jinx = rb_engine::top::entries().iter().find(|e| e.legend.starts_with("Jinx")).unwrap();
    assert!(jinx.best_of() && jinx.event == "RQ Demo City");
    // next start: loaded before the library
    rb_engine::top::uninstall();
    let again = App::blank();
    assert!(rb_engine::top::is_updated() && again.top_updated.is_some());
    // back to the bundled pull
    app.on_top_btn(Btn::TopRevert, 2.0);
    assert!(!rb_engine::top::is_updated() && !file.exists() && app.top_updated.is_none());
    assert_eq!(app.library[azir(&app)].deck.to_code().unwrap(), before);
    // a broken saved re-pull: the bundled decks, a warning, the file set aside
    std::fs::write(&file, "{ nope").unwrap();
    let bad = file.with_extension("bad.json");
    let _ = std::fs::remove_file(&bad);
    let c = App::blank();
    assert!(!rb_engine::top::is_updated() && c.top_updated.is_none() && !file.exists() && bad.exists());
    assert!(c.toasts.iter().any(|t| t.text.contains("top decks")));
    let _ = std::fs::remove_file(&bad);
    std::env::remove_var("RB_TOP_UPDATE_FILE");
}

#[test]
fn a_meta_update_is_previewed_then_approved_and_reverted() {
    let _l = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let file = std::env::temp_dir().join(format!("rb-meta-upd-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    std::env::set_var("RB_META_UPDATE_FILE", &file);
    let ctx = egui::Context::default();
    let mut app = App::blank();
    assert!(app.meta_updated.is_none() && !rb_engine::meta::is_updated());
    // you play Viktor, the AI the bundled #3
    let mine = app.library[1].name.clone();
    let theirs = app.library.iter().position(|d| d.meta == Some(2)).unwrap();
    app.slots = [1, theirs];
    app.on_menu_btn(Btn::MetaUpd, &ctx, 0.0);
    assert!(app.screen == Screen::MetaUpdate && app.meta_view.is_some());
    // riftdecks isn't reachable here: preview the made-up lists
    app.meta_view = Some(meta_ui::MetaView { pinned: true, ..meta_ui::MetaView::build(&meta_ui::sample_lists(), 1) });
    let picks: Vec<String> = app.meta_view.as_ref().unwrap().picks.iter().map(|p| p.entry.legend.clone()).collect();
    assert_eq!(picks.len(), 20);
    // nothing changes until approved
    assert!(!rb_engine::meta::is_updated());
    app.meta.cycle.round = 3;
    app.on_meta_btn(Btn::MetaApprove, 1.0);
    assert!(rb_engine::meta::is_updated() && app.meta_updated.is_some() && file.exists());
    assert_eq!(app.screen, Screen::Decks);
    let metas: Vec<String> = app
        .meta_decks()
        .iter()
        .map(|&i| rb_engine::meta::entries()[app.library[i].meta.unwrap()].legend.clone())
        .collect();
    assert_eq!(metas, picks, "the library's meta decks follow the update, in rank order");
    assert_eq!(app.library[app.slots[0]].name, mine);
    assert_eq!(
        rb_engine::meta::entries()[app.library[app.slots[1]].meta.unwrap()].legend,
        rb_engine::meta::bundled()[2].legend,
        "the AI keeps its legend at its new rank"
    );
    assert_eq!(app.meta.cycle.round, 0, "a new meta starts a new cycle");
    // next start: it's loaded before the library
    rb_engine::meta::uninstall();
    let again = App::blank();
    assert!(rb_engine::meta::is_updated() && again.meta_updated.is_some());
    // back to the bundled meta
    app.on_menu_btn(Btn::MetaUpd, &ctx, 2.0);
    app.on_meta_btn(Btn::MetaRevert, 2.0);
    assert!(!rb_engine::meta::is_updated() && !file.exists() && app.meta_updated.is_none());
    assert_eq!(rb_engine::meta::entries()[app.library[app.meta_decks()[0]].meta.unwrap()].rank, 1);
    // a saved update that's broken: the bundled meta, a warning, and the file set aside (once)
    std::fs::write(&file, "{ not json").unwrap();
    let bad = file.with_extension("bad.json");
    let _ = std::fs::remove_file(&bad);
    let c = App::blank();
    assert!(!rb_engine::meta::is_updated() && c.meta_updated.is_none());
    assert!(c.toasts.iter().any(|t| t.text.contains("bundled meta is in use")), "warned");
    assert!(!file.exists() && bad.exists());
    assert!(!App::blank().toasts.iter().any(|t| t.text.contains("meta update")), "not again next start");
    let _ = std::fs::remove_file(&bad);
    std::env::remove_var("RB_META_UPDATE_FILE");
}

#[test]
fn a_smaller_meta_keeps_your_decks_and_picks() {
    let _l = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let (df, mf) = (
        std::env::temp_dir().join(format!("rb-small-meta-decks-{}.json", std::process::id())),
        std::env::temp_dir().join(format!("rb-small-meta-{}.json", std::process::id())),
    );
    let _ = std::fs::remove_file(&df);
    let _ = std::fs::remove_file(&mf);
    std::env::set_var("RB_DECKS_FILE", &df);
    std::env::set_var("RB_META_UPDATE_FILE", &mf);
    let mut app = App::blank();
    app.library.push(LibDeck::new("Mine".into(), rb_engine::decks::Deck::from_list(&DeckId::Jinx.list()), false));
    library::save(&app.library).unwrap();
    let mut app = App::blank();
    let mine = app.library.iter().position(|d| d.name == "Mine").unwrap();
    let kaisa = app
        .library
        .iter()
        .position(|d| d.meta.is_some_and(|k| rb_engine::meta::entries()[k].legend == "Kai'Sa"))
        .unwrap();
    app.slots = [mine, kaisa];
    app.deck_sel = mine;
    // too few legends: refused
    let few: Vec<_> = meta_ui::sample_lists()
        .into_iter()
        .filter(|w| ["Azir", "Vex", "Kai'Sa"].iter().any(|l| w.title.starts_with(l)))
        .collect();
    app.screen = Screen::MetaUpdate;
    app.meta_view = Some(meta_ui::MetaView { pinned: true, ..meta_ui::MetaView::build(&few, 1) });
    app.on_meta_btn(Btn::MetaApprove, 0.0);
    assert!(!rb_engine::meta::is_updated() && !mf.exists(), "3 legends isn't a meta");
    // ten legends (ranks 1-10 of the bundled meta, Kai'Sa among them)
    let ten: Vec<String> = rb_engine::meta::bundled().iter().take(10).map(|e| e.legend.clone()).collect();
    let lists: Vec<_> = meta_ui::sample_lists()
        .into_iter()
        .filter(|w| ten.iter().any(|l| w.title.starts_with(&format!("{l} · "))))
        .collect();
    app.meta_view = Some(meta_ui::MetaView { pinned: true, ..meta_ui::MetaView::build(&lists, 1) });
    assert_eq!(app.meta_view.as_ref().unwrap().picks.len(), 10);
    app.on_meta_btn(Btn::MetaApprove, 1.0);
    assert!(rb_engine::meta::is_updated());
    assert_eq!(app.meta_decks().len(), 10);
    assert_eq!(app.library[app.slots[0]].name, "Mine");
    assert_eq!(app.library[app.deck_sel].name, "Mine");
    assert_eq!(rb_engine::meta::entries()[app.library[app.slots[1]].meta.unwrap()].legend, "Kai'Sa");
    ui_ok(&app).unwrap();
    // and back
    app.on_meta_btn(Btn::MetaUpd, 2.0);
    app.on_meta_btn(Btn::MetaRevert, 2.0);
    assert_eq!(app.meta_decks().len(), 20);
    assert_eq!(app.library[app.slots[0]].name, "Mine");
    assert_eq!(rb_engine::meta::entries()[app.library[app.slots[1]].meta.unwrap()].legend, "Kai'Sa");
    ui_ok(&app).unwrap();
    rb_engine::meta::uninstall();
    std::env::remove_var("RB_DECKS_FILE");
    std::env::remove_var("RB_META_UPDATE_FILE");
    let _ = std::fs::remove_file(&df);
    let _ = std::fs::remove_file(&mf);
}

#[test]
fn scrolling_past_the_end_doesnt_store_up_dead_scroll() {
    let ctx = egui::Context::default();
    let mut app = App::blank();
    let size = vec2(1120.0, 740.0);
    let wheel = |at: Pos2, dy: f32| {
        vec![
            egui::Event::PointerMoved(at),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, dy),
                modifiers: Default::default(),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
            },
        ]
    };
    // the deck library's list (22 decks don't fit at this size)
    app.screen = Screen::Decks;
    let mut t = 0.0;
    for _ in 0..3 {
        t += 0.1;
        ui_frame(&mut app, &ctx, size, t, vec![]);
    }
    let list = app.scroll_rects.unwrap().0.center();
    for _ in 0..40 {
        t += 0.1;
        ui_frame(&mut app, &ctx, size, t, wheel(list, -4000.0));
    }
    for _ in 0..10 {
        t += 0.1;
        ui_frame(&mut app, &ctx, size, t, vec![]);
    }
    let max = app.lib_scroll_max.0;
    assert!(max > 0.0 && max < 1e6, "{max}");
    assert!(app.lib_scroll <= max + 0.5, "{} past {}", app.lib_scroll, max);
    // one notch back up moves it off the end straight away
    for _ in 0..6 {
        t += 0.1;
        ui_frame(&mut app, &ctx, size, t, wheel(list, 120.0));
    }
    for _ in 0..10 {
        t += 0.1;
        ui_frame(&mut app, &ctx, size, t, vec![]);
    }
    assert!(app.lib_scroll < max - 1.0, "still stuck at the end: {} / {}", app.lib_scroll, max);
    // the meta update preview too
    app.screen = Screen::MetaUpdate;
    app.meta_view = Some(meta_ui::MetaView { pinned: true, ..meta_ui::MetaView::build(&meta_ui::sample_lists(), 1) });
    for _ in 0..3 {
        t += 0.1;
        ui_frame(&mut app, &ctx, size, t, vec![]);
    }
    let mid = pos2(300.0, 400.0);
    for _ in 0..40 {
        t += 0.1;
        ui_frame(&mut app, &ctx, size, t, wheel(mid, -4000.0));
    }
    for _ in 0..10 {
        t += 0.1;
        ui_frame(&mut app, &ctx, size, t, vec![]);
    }
    let s = app.meta_view.as_ref().unwrap().scroll;
    assert!(s > 0.0 && s < 2000.0, "meta preview scroll {s}");
}

/// `cargo test --release -p riftbound -- --ignored frame_time --nocapture`: ms per frame on busy screens.
#[test]
#[ignore]
fn frame_time() {
    let ctx = egui::Context::default();
    let mut app = App::blank();
    let time = |app: &mut App, what: &str| {
        for k in 0..5 {
            ui_frame(app, &ctx, vec2(1480.0, 920.0), k as f64, vec![]);
        }
        let t = std::time::Instant::now();
        for k in 0..60 {
            ui_frame(app, &ctx, vec2(1480.0, 920.0), 10.0 + k as f64 * 0.016, vec![]);
        }
        eprintln!("{what}: {:.2} ms a frame", t.elapsed().as_secs_f64() * 1000.0 / 60.0);
    };
    app.screen = Screen::Decks;
    app.deck_sel = 5;
    time(&mut app, "deck library");
    app.coll = Some(collection_ui::Coll {
        runes: false,
        owned: rb_engine::collection::parse(RUNES_EXPORT).unwrap().owned,
        when: 1,
    });
    time(&mut app, "deck library with a collection");
    app.open_collection();
    app.coll_box.as_mut().unwrap().text = RUNES_EXPORT.into();
    time(&mut app, "collection box with an export pasted");
    app.coll_box = None;
    app.open_stats();
    time(&mut app, "stats");
    app.screen = Screen::MetaUpdate;
    app.meta_view = Some(meta_ui::MetaView { pinned: true, ..meta_ui::MetaView::build(&meta_ui::sample_lists(), 1) });
    time(&mut app, "meta update");
    app.on_menu_btn(Btn::Theory, &ctx, 0.0);
    app.theory.as_mut().unwrap().owned_only = true;
    time(&mut app, "theorycraft, owned only");
    // the game board: quiet, with a spell's sequence playing, and with the particles at their cap
    app.theory = None;
    app.scene_board();
    time(&mut app, "game board, first frames");
    time(&mut app, "game board");
    for what in ["rocket", "champion"] {
        app.scene_board();
        app.scene_fx = Some(cine::SceneFx { what: what.into(), freeze: None, at: None, frames: 0 });
        time(&mut app, &format!("game board, {what} sequence"));
    }
    app.scene_board();
    app.scene_fx = None;
    let time_busy = |app: &mut App, what: &str| {
        for k in 0..5 {
            ui_frame(app, &ctx, vec2(1480.0, 920.0), 20.0 + k as f64 * 0.016, vec![]);
        }
        let t = std::time::Instant::now();
        for k in 0..60 {
            if k % 10 == 0 {
                for i in 0..8 {
                    let at = pos2(200.0 + i as f32 * 120.0, 400.0);
                    crate::vfx::burst_later(0.0, crate::vfx::Style::Blast, at, Color32::RED, Color32::GOLD, 3.0);
                }
            }
            ui_frame(app, &ctx, vec2(1480.0, 920.0), 20.1 + k as f64 * 0.016, vec![]);
        }
        let (n, ..) = crate::vfx::counts();
        eprintln!("{what}: {:.2} ms a frame ({n} particles at the end)", t.elapsed().as_secs_f64() * 1000.0 / 60.0);
    };
    time_busy(&mut app, "game board, particles at the cap");
    app.sound.settings.light_fx = true;
    time_busy(&mut app, "game board, particles at the cap, light effects");
    app.sound.settings.light_fx = false;
}

#[test]
fn a_speed_test_from_the_library_is_kept_by_deck() {
    let _l = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let file = std::env::temp_dir().join(format!("rb-speed-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    std::env::set_var("RB_SPEED_FILE", &file);
    let ctx = egui::Context::default();
    let mut app = App::blank();
    app.screen = Screen::Decks;
    app.deck_sel = 0;
    app.on_menu_btn(Btn::SpeedTest, &ctx, 0.0);
    assert!(app.speed_job.is_some());
    app.on_menu_btn(Btn::SpeedTest, &ctx, 0.0); // one at a time
    for _ in 0..3000 {
        if app.speed_job.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        app.poll_speed(&ctx, 1.0);
    }
    assert!(app.speed_job.is_none(), "the speed test finished");
    let s = app.speed_of(0).expect("a result for the deck").clone();
    assert_eq!(s.games as usize, goldfish_ui::SPEED_GAMES);
    assert!(s.avg.is_some_and(|a| (3.0..12.0).contains(&a)), "{:?}", s.avg);
    assert!(app.speed_of(1).is_none());
    // it's on disk for next time
    let again = App::blank();
    assert_eq!(again.speed_of(0), Some(&s));
    // stopping early: too few games to keep, and nothing changes
    app.speed.clear();
    app.on_menu_btn(Btn::SpeedTest, &ctx, 0.0);
    app.on_menu_btn(Btn::SpeedStop, &ctx, 0.0);
    for _ in 0..3000 {
        if app.speed_job.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        app.poll_speed(&ctx, 1.0);
    }
    assert!(app.speed_job.is_none() && app.speed_of(0).is_none());
    std::env::remove_var("RB_SPEED_FILE");
    let _ = std::fs::remove_file(&file);
}

fn saved(seed: u64) -> Option<rb_engine::replay::Replay> {
    crate::replays::list().into_iter().map(|s| s.r).find(|r| r.seed == seed)
}

/// iPhone: leaving the app mid-game saves the game so far, and the game still records to the end,
/// so its result reaches the replay and Stats (a save used to end the recording there).
#[test]
fn a_snapshot_when_the_app_leaves_keeps_the_game_recording() {
    let mut app = App::blank();
    app.meta.on = false;
    app.level = ai::Level::Easy;
    app.start(0.0);
    let seed = app.live.as_ref().unwrap().seed;
    play_in_app(&mut app, 5);
    app.snapshot_live(app.g.as_ref().unwrap());
    let mid = saved(seed).expect("the game so far is saved");
    assert!(mid.winner.is_none() && !mid.inputs.is_empty());
    assert!(crate::stats::Rec::of(&mid).is_none(), "an unfinished game isn't a result");
    assert!(app.live.is_some(), "still recording");
    play_in_app(&mut app, 999);
    let g = app.g.as_ref().unwrap();
    assert!(g.winner.is_some());
    let end = saved(seed).expect("the finished game replaces it");
    assert_eq!(end.winner, g.winner);
    assert!(end.inputs.len() > mid.inputs.len());
    assert!(crate::stats::load().iter().any(|r| r.seed == seed), "the result is in Stats");
}

#[test]
fn every_game_is_recorded_and_replays_the_same() {
    let mut app = App::blank();
    app.meta.on = false;
    app.level = ai::Level::Hard;
    app.start(0.0);
    let seed = app.live.as_ref().expect("recording").seed;
    assert!(app.g.as_ref().unwrap().rec.on());
    play_in_app(&mut app, 999);
    let g = app.g.as_ref().unwrap();
    assert!(g.winner.is_some());
    assert!(app.live.is_none(), "saved once the game ended");
    let r = saved(seed).expect("the replay is on disk");
    assert_eq!(r.winner, g.winner);
    assert!(r.label.starts_with("Hard · Single game"), "{}", r.label);
    let v = replay_ui::Viewer::open(r).unwrap();
    assert!(v.err.is_none());
    let end = v.states.last().unwrap();
    assert!(
        end.log.iter().map(|l| &l.text).eq(g.log.iter().map(|l| &l.text)),
        "the rebuilt game ends exactly like the real one"
    );
    assert_eq!(v.game().turn_num, 0, "opens at the start");
    // stops are in order, start at the start and end at the end
    assert!(
        v.stops.windows(2).all(|w| w[0] < w[1]) && v.stops[0] == 0 && *v.stops.last().unwrap() == v.states.len() - 1
    );
    // turns: each starts where the turn number changes; alternating players
    assert!(v.turns.len() >= 2 && v.turns.windows(2).all(|w| w[0].2 < w[1].2));
    for t in &v.turns {
        let s = &v.states[v.stops[t.2]];
        assert_eq!(s.active, t.1);
        assert_eq!(s.players[t.1].turns, t.0);
    }
}

#[test]
fn replay_navigation_and_list_actions() {
    let mut app = App::blank();
    app.meta.on = false;
    app.level = ai::Level::Easy;
    app.start(0.0);
    let seed = app.live.as_ref().unwrap().seed;
    // leave mid-game: still saved, unfinished
    play_in_app(&mut app, 6);
    assert!(app.g.as_ref().unwrap().winner.is_none());
    app.screen = Screen::Menu;
    app.poll_live(1.0);
    let r = saved(seed).expect("an abandoned game is saved too");
    assert_eq!(r.winner, None);
    let live_log: Vec<String> = app.g.as_ref().unwrap().log.iter().map(|l| l.text.clone()).collect();
    let mut v = replay_ui::Viewer::open(r).unwrap();
    assert!(v.states.last().unwrap().log.iter().map(|l| &l.text).eq(live_log.iter()));
    // stepping stays in bounds
    v.step(-5);
    assert_eq!(v.at, 0);
    v.step(10_000);
    assert_eq!(v.at, v.last());
    // back a turn from the middle of one lands on its start; again goes to the turn before
    let t = (1..v.turns.len() - 1)
        .rev()
        .find(|&t| v.turns[t].2 + 1 < v.turns[t + 1].2)
        .expect("a turn with more than one move");
    v.at = v.turns[t].2 + 1;
    v.turn(-1);
    assert_eq!(v.at, v.turns[t].2);
    v.turn(-1);
    assert_eq!(v.at, v.turns[t - 1].2);
    v.turn(1);
    assert_eq!(v.at, v.turns[t].2);
    v.at = 0;
    v.turn(1);
    assert_eq!(v.at, v.turns[0].2);
    // every move reads as a sentence
    for k in 1..=v.last() {
        v.at = k;
        let (_, d) = v.describe().unwrap();
        assert!(!d.is_empty() && !d.contains("?"), "move {k}: {d}");
    }
    // the list: star, then delete with two clicks
    let ctx = egui::Context::default();
    app.on_menu_btn(Btn::Replays, &ctx, 0.0);
    assert!(app.screen == Screen::Replays);
    let i = app.rlist.as_ref().unwrap().items.iter().position(|s| s.r.seed == seed).unwrap();
    app.on_replay_btn(Btn::RStar(i), 0.0);
    assert!(saved(seed).unwrap().starred && app.rlist.as_ref().unwrap().items[i].r.starred);
    app.on_replay_btn(Btn::RWatch(i), 0.0);
    assert!(app.screen == Screen::Replay && app.viewer.is_some());
    app.on_replay_btn(Btn::RStep(1), 0.0);
    app.on_replay_btn(Btn::RTurn(1), 0.0);
    app.on_replay_btn(Btn::RReveal, 0.0);
    assert!(app.viewer.as_ref().unwrap().reveal && app.viewer.as_ref().unwrap().at > 1);
    app.on_replay_btn(Btn::RBack, 0.0);
    assert!(app.screen == Screen::Replays && app.viewer.is_none());
    let i = app.rlist.as_ref().unwrap().items.iter().position(|s| s.r.seed == seed).unwrap();
    app.on_replay_btn(Btn::RDel(i), 0.0);
    assert!(saved(seed).is_some(), "the first click only asks");
    app.on_replay_btn(Btn::RDel(i), 0.0);
    assert!(saved(seed).is_none(), "the second deletes");
}

#[test]
fn log_lines_find_their_card() {
    let mut app = App::blank();
    let g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 3, None);
    app.set_names(&g);
    let name = |t: &str| app.card_in(t).map(|c| def(c).name);
    assert_eq!(name("Jinx, Loose Cannon dies"), Some("Jinx, Loose Cannon"));
    let bf = def(g.bfs[0].id).name;
    assert_eq!(name(&format!("Opponent conquers {bf}")), Some(bf));
    assert_eq!(name("— You: turn 3 —"), None);
    // whole names only, and the earliest one in the line
    assert_eq!(name("Goldenrod blooms"), None);
    assert_eq!(name("Opponent plays Gold → Jinx, Loose Cannon"), Some("Gold"));
}

/// Tests that point RB_DECKS_FILE somewhere take this, so they don't swap files under each other.
static DECKS_FILE: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn theorycraft_builds_tests_saves_and_plays() {
    let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let file = std::env::temp_dir().join(format!("rb_decks_theory_{}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    std::env::set_var("RB_DECKS_FILE", &file);
    let ctx = egui::Context::default();
    let mut app = App::blank();
    let n0 = app.library.len();
    app.on_menu_btn(Btn::Theory, &ctx, 0.0);
    assert!(app.screen == Screen::Theory);
    // the app always tests on Hard; this test plays Normal so it finishes in seconds
    assert_eq!(theory_ui::LEVEL, ai::Level::Hard);
    {
        let t = app.theory.as_mut().unwrap();
        assert_eq!(t.level, ai::Level::Normal);
        t.level = theory_ui::LEVEL;
        assert_eq!(t.settings().level, ai::Level::Hard);
        t.level = ai::Level::Normal;
    }
    assert_eq!(
        (theory_ui::short_time(42.0), theory_ui::short_time(300.0), theory_ui::short_time(3900.0)),
        ("42 s".to_string(), "5 min".to_string(), "1 h 5 min".to_string())
    );
    let cat = rb_engine::catalog::catalog();
    let jinx = cat.by_name("Jinx, Loose Cannon").unwrap();
    let star = cat.by_name("Falling Star").unwrap();
    let off = cat.by_name("Stalwart Poro").unwrap(); // Calm: outside Fury/Chaos
    app.on_menu_btn(Btn::TRun, &ctx, 0.0);
    assert!(!app.theory.as_ref().unwrap().running(), "no legend, no run");
    app.on_menu_btn(Btn::TLegend(jinx), &ctx, 0.0);
    for _ in 0..4 {
        app.on_menu_btn(Btn::TAdd(star), &ctx, 0.0);
    }
    app.on_menu_btn(Btn::TAdd(off), &ctx, 0.0);
    assert_eq!(app.theory.as_ref().unwrap().core, vec![(star, 3)], "capped at 3; off-domain refused");
    app.on_menu_btn(Btn::TTune(0), &ctx, 0.0); // no tuning: just build and test
    app.on_menu_btn(Btn::TFinal(0), &ctx, 0.0);
    app.on_menu_btn(Btn::TRun, &ctx, 0.0);
    assert!(app.theory.as_ref().unwrap().running());
    for _ in 0..1200 {
        if app.theory.as_mut().unwrap().poll().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let t = app.theory.as_ref().unwrap();
    assert!(t.error.is_none(), "{:?}", t.error);
    let r = t.report.as_ref().expect("a report");
    assert!(r.deck.is_legal() && r.matchups.iter().all(|m| m.games == 10));
    assert_eq!(r.level, ai::Level::Normal, "the report says which AI played");
    assert_eq!(r.deck.main_with_champion().iter().find(|x| x.0 == star).map(|x| x.1), Some(3), "core kept");
    app.on_menu_btn(Btn::TPlay(H as u8), &ctx, 0.0);
    assert_eq!(app.library.len(), n0 + 1, "saved once");
    assert_eq!(app.slots[H], n0, "and set as your deck");
    assert!(app.library[n0].playable.is_ok());
    app.on_menu_btn(Btn::TSave, &ctx, 0.0);
    assert_eq!(app.library.len(), n0 + 1, "saving again doesn't duplicate");
    // deleting that deck (or any before it) in the library doesn't leave Play/Edit pointing at the wrong place
    app.deck_sel = n0;
    app.on_menu_btn(Btn::Delete, &ctx, 0.0);
    assert_eq!(app.library.len(), n0);
    app.on_menu_btn(Btn::Theory, &ctx, 0.0);
    app.on_menu_btn(Btn::TPlay(H as u8), &ctx, 0.0);
    assert!(app.slots[H] < app.library.len(), "slot {} of {}", app.slots[H], app.library.len());
    assert!(
        deck_eq(&app.library[app.slots[H]].deck, &app.theory.as_ref().unwrap().report.as_ref().unwrap().deck),
        "saved again and picked"
    );
    // the results now describe an earlier setup once the core changes
    app.on_menu_btn(Btn::Theory, &ctx, 0.0);
    assert!(!app.theory.as_ref().unwrap().stale());
    app.on_menu_btn(Btn::TDec(star), &ctx, 0.0);
    assert!(app.theory.as_ref().unwrap().stale());
    app.on_menu_btn(Btn::TAdd(star), &ctx, 0.0);
    assert!(!app.theory.as_ref().unwrap().stale(), "back to the same setup");
    // a cancelled run keeps the last results and says so
    let before = app.theory.as_ref().unwrap().report.as_ref().unwrap().overall;
    app.on_menu_btn(Btn::TTune(3), &ctx, 0.0);
    app.on_menu_btn(Btn::TRun, &ctx, 0.0);
    app.on_menu_btn(Btn::TCancel, &ctx, 0.0);
    let mut msg = None;
    for _ in 0..600 {
        if let Some(m) = app.theory.as_mut().unwrap().poll() {
            msg = Some(m);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(msg.unwrap().0.contains("cancelled"));
    let t = app.theory.as_ref().unwrap();
    assert!(t.error.is_none() && t.report.as_ref().unwrap().overall == before);
    // switching legend drops core cards that don't fit it
    let viktor = cat.by_name("Viktor, Herald of the Arcane").unwrap();
    app.on_menu_btn(Btn::TLegend(viktor), &ctx, 0.0);
    assert!(app.theory.as_ref().unwrap().core.is_empty(), "Falling Star is Fury: not a Viktor card");
    let _ = std::fs::remove_file(&file);
}

/// Theorycraft from a library deck: picking one sets the legend and the starting list, the run
/// starts from exactly that list, the setup counts toward "these results are old", and the
/// longer tuning and games-per-swap choices reach the run's settings.
#[test]
fn theorycraft_starts_from_a_library_deck() {
    let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let file = std::env::temp_dir().join(format!("rb_decks_theory_from_{}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    std::env::set_var("RB_DECKS_FILE", &file);
    let ctx = egui::Context::default();
    let mut app = App::blank();
    app.on_menu_btn(Btn::Theory, &ctx, 0.0);
    // tuning up to overnight, games per swap
    assert_eq!(theory_ui::TUNE.iter().map(|x| x.0).collect::<Vec<_>>(), vec![0, 300, 900, 1800, 3600, 7200, 28800]);
    assert_eq!(theory_ui::PER_SWAP, [4, 8, 16]);
    assert_eq!(
        (theory_ui::short_time(3600.0), theory_ui::short_time(28800.0), theory_ui::short_time(7290.0)),
        ("1 h".to_string(), "8 h".to_string(), "2 h 2 min".to_string())
    );
    let st = |app: &App| app.theory.as_ref().unwrap().settings();
    assert_eq!((st(&app).tune_secs, st(&app).tune_games), (300, 4), "defaults: 5 min, 4 games per swap");
    app.on_menu_btn(Btn::TTune(6), &ctx, 0.0);
    app.on_menu_btn(Btn::TPer(2), &ctx, 0.0);
    assert_eq!((st(&app).tune_secs, st(&app).tune_games), (28800, 16));
    app.on_menu_btn(Btn::TTune(200), &ctx, 0.0);
    app.on_menu_btn(Btn::TPer(200), &ctx, 0.0);
    assert_eq!((st(&app).tune_secs, st(&app).tune_games), (28800, 16), "out-of-range picks stay in range");
    // a core card for Jinx, then start from another legend's top deck: the legend follows the deck
    let cat = rb_engine::catalog::catalog();
    let jinx = cat.by_name("Jinx, Loose Cannon").unwrap();
    let star = cat.by_name("Falling Star").unwrap();
    app.on_menu_btn(Btn::TLegend(jinx), &ctx, 0.0);
    app.on_menu_btn(Btn::TAdd(star), &ctx, 0.0);
    let i = app
        .library
        .iter()
        .position(|d| {
            d.top.is_some()
                && d.playable.is_ok()
                && d.deck.is_legal()
                && d.deck.legend != Some(jinx)
                && d.deck.legend.is_some_and(|l| rb_engine::theory::fits(l, star).is_err())
        })
        .expect("a top deck for another legend");
    let (name, deck) = (app.library[i].name.clone(), app.library[i].deck.clone());
    app.on_menu_btn(Btn::TFrom(i), &ctx, 0.0);
    {
        let t = app.theory.as_ref().unwrap();
        assert_eq!(t.legend, deck.legend);
        assert_eq!(t.start.as_ref().map(|s| (s.idx, s.name.clone())), Some((i, name.clone())));
        assert!(t.core.is_empty(), "Falling Star doesn't fit {name}");
    }
    assert!(app.toasts.last().unwrap().text.contains("removed"));
    // a deck with no legend, or one past the library, changes nothing
    let mut nol = deck.clone();
    nol.legend = None;
    app.library.push(LibDeck::new("No legend".into(), nol, false));
    app.on_menu_btn(Btn::TFrom(app.library.len() - 1), &ctx, 0.0);
    app.on_menu_btn(Btn::TFrom(app.library.len() + 5), &ctx, 0.0);
    assert_eq!(app.theory.as_ref().unwrap().start.as_ref().map(|s| s.idx), Some(i));
    app.library.pop();
    // run it: no tuning, the shortest final test
    app.on_menu_btn(Btn::TTune(0), &ctx, 0.0);
    app.on_menu_btn(Btn::TFinal(0), &ctx, 0.0);
    app.on_menu_btn(Btn::TRun, &ctx, 0.0);
    for _ in 0..1200 {
        if app.theory.as_mut().unwrap().poll().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let t = app.theory.as_ref().unwrap();
    assert!(t.error.is_none(), "{:?}", t.error);
    let r = t.report.as_ref().expect("a report");
    assert_eq!((r.template.as_str(), r.from.as_deref()), (name.as_str(), Some(name.as_str())));
    let srt = |d: &rb_engine::decks::Deck| {
        let mut v = d.main_with_champion();
        v.sort();
        v
    };
    assert_eq!(srt(&r.deck), srt(&deck), "started from exactly that list");
    assert_eq!((r.deck.champion, r.deck.bfs.clone()), (deck.champion, deck.bfs.clone()));
    assert!(!t.stale());
    // saved under the deck's name
    let n0 = app.library.len();
    app.on_menu_btn(Btn::TSave, &ctx, 0.0);
    assert!(app.library[n0].name.starts_with(&format!("{name} tested (")), "{}", app.library[n0].name);
    // going back to the automatic pick makes these results old; picking the deck again doesn't
    app.on_menu_btn(Btn::TFromAuto, &ctx, 0.0);
    assert!(app.theory.as_ref().unwrap().start.is_none() && app.theory.as_ref().unwrap().stale());
    app.on_menu_btn(Btn::TFrom(i), &ctx, 0.0);
    assert!(!app.theory.as_ref().unwrap().stale(), "back to the same setup");
    // choosing another legend lets the deck go
    app.on_menu_btn(Btn::TLegend(jinx), &ctx, 0.0);
    assert!(app.theory.as_ref().unwrap().start.is_none());
    assert!(app.toasts.last().unwrap().text.contains("another legend"));
    let _ = std::fs::remove_file(&file);
}

/// Drive a table game for a while: you (seat `you`) move like the AI would; the table's AI seats
/// move through `tick` as they would on screen. Returns when `done` or after `secs` of game time.
fn table_frames(app: &mut App, now: &mut f64, secs: f64, done: impl Fn(&App) -> bool) {
    let end = *now + secs;
    while *now < end && !done(app) {
        *now += 0.05;
        app.poll_mp(*now);
        app.poll_party(*now);
        if app.screen != Screen::Game {
            continue;
        }
        let Some(mut g) = app.g.take() else { continue };
        if g.winner.is_none() {
            let you = app.table_you();
            let busy = app.table.as_ref().and_then(|t| t.net.as_ref()).is_some_and(|n| n.awaiting);
            if !busy && !g.out[you] {
                if let Some(i) = mp_ui::auto_input(&g, you) {
                    let before = g.rec.inputs().len();
                    if app.submit(&mut g, i).is_ok() && g.rec.inputs().len() > before {
                        app.changed(&mut g, *now);
                    }
                }
            }
            app.tick(&mut g, *now);
        }
        app.g = Some(g);
        std::thread::sleep(std::time::Duration::from_micros(20));
    }
}

/// Free-for-all and 2v2 against the AI: the table screen, its rules, a whole game, conceding.
#[test]
fn tables_against_the_ai() {
    let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let ctx = egui::Context::default();
    let mut app = App::blank();
    let mut now = 0.0;
    // the menu's third format opens the table
    app.on_menu_btn(Btn::Format(2), &ctx, now);
    app.on_menu_btn(Btn::Start, &ctx, now);
    assert_eq!(app.screen, Screen::Table);
    assert_eq!(app.table.as_ref().unwrap().seats.len(), 4, "War by default");
    app.on_menu_btn(Btn::TblMode(0), &ctx, now);
    {
        let t = app.table.as_ref().unwrap();
        assert_eq!((t.mode, t.seats.len()), (rb_engine::game::Mode::Ffa3, 3));
        assert!(t.issues(&app.library).is_empty(), "{:?}", t.issues(&app.library));
    }
    for s in 1..3u8 {
        app.on_menu_btn(Btn::TblLevel(s, 0), &ctx, now);
    }
    assert!(app.table.as_ref().unwrap().seats[1..].iter().all(|s| s.level == ai::Level::Easy));
    // a seat's deck comes from the library
    app.on_menu_btn(Btn::TblDeck(2), &ctx, now);
    assert!(app.screen == Screen::Decks && app.deck_for == Some(12));
    let pick = app
        .library
        .iter()
        .position(|d| {
            d.meta.is_some()
                && d.playable.is_ok()
                && d.deck.legend != app.library[app.slots[0]].deck.legend
                && Some(d.deck.legend) != app.table.as_ref().unwrap().deck(1, &app.library).map(|x| x.legend)
        })
        .unwrap();
    app.on_menu_btn(Btn::Lib(pick), &ctx, now);
    app.on_menu_btn(Btn::Use(0), &ctx, now);
    assert_eq!(app.screen, Screen::Table);
    assert_eq!(app.table.as_ref().unwrap().seats[2].lib, pick);
    // start: a three-player game, everyone named, you at seat 0
    app.on_menu_btn(Btn::TblStart, &ctx, now);
    assert!(app.table_game() && app.screen == Screen::Game);
    {
        let g = app.g.as_ref().unwrap();
        assert_eq!(g.players.len(), 3);
        assert_eq!(g.players[0].name, "You");
        assert!(g.players[0].human && !g.players[1].human);
        assert_eq!(g.bfs.len(), 3);
    }
    table_frames(&mut app, &mut now, 4000.0, |a| a.g.as_ref().is_some_and(|g| g.winner.is_some()));
    let g = app.g.as_ref().unwrap();
    assert!(g.winner.is_some(), "the game ends: turn {} inputs {}", g.turn_num, g.rec.inputs().len());
    assert!(g.rec.inputs().len() > 100, "a real game: {} moves", g.rec.inputs().len());
    eprintln!(
        "table vs AI: {} moves, {} turns, winner {:?} ({})",
        g.rec.inputs().len(),
        g.turn_num,
        g.winner,
        g.win_reason
    );
    // it sounded like a game
    for s in [crate::sound::Sfx::PlayUnit, crate::sound::Sfx::YourTurn, crate::sound::Sfx::TheirTurn] {
        assert!(app.sound.played.contains(&s) || app.end_sounded, "{s:?}");
    }
    assert!(app.end_sounded);
    // back to the table, then 2v2: conceding loses for the team
    app.on_btn_for_test(Btn::TblAgain, now);
    assert_eq!(app.screen, Screen::Table);
    app.on_menu_btn(Btn::TblMode(2), &ctx, now);
    assert!(app.table.as_ref().unwrap().issues(&app.library).is_empty());
    app.on_menu_btn(Btn::TblStart, &ctx, now);
    table_frames(&mut app, &mut now, 3.0, |a| a.g.as_ref().is_some_and(|g| g.phase == Phase::Main));
    app.on_btn_for_test(Btn::Concede, now);
    assert!(app.g.as_ref().unwrap().winner.is_none(), "conceding asks twice");
    app.on_btn_for_test(Btn::Concede, now);
    let g = app.g.as_ref().unwrap();
    assert!(g.winner.is_some_and(|w| w % 2 == 1), "your team lost: {:?}", g.winner);
    // a free-for-all goes on without you
    app.on_btn_for_test(Btn::TblAgain, now);
    app.on_menu_btn(Btn::TblMode(1), &ctx, now);
    app.on_menu_btn(Btn::TblStart, &ctx, now);
    table_frames(&mut app, &mut now, 3.0, |a| a.g.as_ref().is_some_and(|g| g.phase == Phase::Main));
    app.on_btn_for_test(Btn::Concede, now);
    app.on_btn_for_test(Btn::Concede, now);
    {
        let g = app.g.as_ref().unwrap();
        assert!(g.out[0] && g.winner.is_none(), "you're out, the others play on");
    }
    table_frames(&mut app, &mut now, 4000.0, |a| a.g.as_ref().is_some_and(|g| g.winner.is_some()));
    assert!(app.g.as_ref().unwrap().winner.is_some_and(|w| w != 0));
    // 2v2 teammates can't share a legend: the table says so and won't start
    app.on_btn_for_test(Btn::TblAgain, now);
    app.on_menu_btn(Btn::TblMode(2), &ctx, now);
    let mine = app.table.as_ref().unwrap().seats[0].lib;
    app.table.as_mut().unwrap().seats[2].lib = mine;
    let iss = app.table.as_ref().unwrap().issues(&app.library);
    assert!(iss.iter().any(|(s, w)| *s == 2 && w.contains("Teammates")), "{iss:?}");
    app.on_menu_btn(Btn::TblStart, &ctx, now);
    assert_eq!(app.screen, Screen::Table, "doesn't start");
    app.on_menu_btn(Btn::TblReroll, &ctx, now);
    assert!(app.table.as_ref().unwrap().issues(&app.library).is_empty(), "random decks fix it");
}

/// An online table: the host and two friends (in memory), seats, decks, ready, a whole game
/// that stays the same on all three apps, and a friend whose copy goes wrong getting resynced.
#[test]
fn friends_at_an_online_table() {
    let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let ctx = egui::Context::default();
    let (pl, links) = crate::link::PartyLink::sim(&["Ann", "Bob"]);
    let mut host = App::blank();
    let mut now = 0.0;
    host.open_table(now);
    host.on_menu_btn(Btn::TblMode(1), &ctx, now);
    host.party_host_start(Some(pl));
    let mut guests: Vec<App> = links
        .into_iter()
        .map(|l| {
            let mut a = App::blank();
            a.mp_with(l, false);
            a
        })
        .collect();
    let step = |host: &mut App, guests: &mut Vec<App>, now: &mut f64| {
        *now += 0.05;
        host.poll_party(*now);
        for g in guests.iter_mut() {
            g.poll_mp(*now);
            g.poll_party(*now);
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    };
    for _ in 0..40 {
        step(&mut host, &mut guests, &mut now);
    }
    // both friends sit at the table (seats 2 and 3), the AI keeps seat 4
    for (k, g) in guests.iter().enumerate() {
        assert_eq!(
            g.screen,
            Screen::Table,
            "friend {k} is at the table: mp {} table {} note {:?} host seats {:?}",
            g.mp.is_some(),
            g.table.is_some(),
            g.mp_note,
            host.table.as_ref().unwrap().seats.iter().map(|s| format!("{:?}", s.who)).collect::<Vec<_>>()
        );
        assert_eq!(g.table_you(), k + 1);
        assert_eq!(g.table.as_ref().unwrap().seats.len(), 4);
    }
    assert!(matches!(&host.table.as_ref().unwrap().seats[1].who, table_ui::Who::Friend { name, .. } if name == "Ann"));
    assert_eq!(host.table.as_ref().unwrap().seats[3].who, table_ui::Who::Ai);
    // not ready yet: the host can't start
    assert!(!host.table.as_ref().unwrap().net.as_ref().unwrap().all_ready(host.table.as_ref().unwrap()));
    host.on_menu_btn(Btn::TblStart, &ctx, now);
    assert_eq!(host.screen, Screen::Table);
    // friends pick decks (different legends) and say they're ready
    let taken: Vec<Option<usize>> =
        (0..4).map(|i| host.table.as_ref().unwrap().deck(i, &host.library).and_then(|d| d.legend)).collect();
    let free: Vec<usize> = guests[0]
        .library
        .iter()
        .enumerate()
        .filter(|(_, d)| d.meta.is_some() && d.playable.is_ok() && !taken.contains(&d.deck.legend))
        .map(|(i, _)| i)
        .take(2)
        .collect();
    for (k, g) in guests.iter_mut().enumerate() {
        g.on_menu_btn(Btn::TblDeck(k as u8 + 1), &ctx, now);
        assert_eq!(g.screen, Screen::Decks);
        g.on_menu_btn(Btn::Lib(free[k]), &ctx, now);
        g.on_menu_btn(Btn::Use(0), &ctx, now);
        g.on_menu_btn(Btn::TblReady, &ctx, now);
    }
    for _ in 0..40 {
        step(&mut host, &mut guests, &mut now);
    }
    {
        let t = host.table.as_ref().unwrap();
        assert!(t.net.as_ref().unwrap().all_ready(t));
        assert!(t.issues(&host.library).is_empty(), "{:?}", t.issues(&host.library));
    }
    assert_eq!(
        host.table.as_ref().unwrap().deck(1, &host.library).unwrap().legend,
        guests[0].library[free[0]].deck.legend,
        "the host has Ann's deck"
    );
    host.on_menu_btn(Btn::TblStart, &ctx, now);
    for _ in 0..40 {
        step(&mut host, &mut guests, &mut now);
    }
    assert!(host.table_game() && guests.iter().all(|g| g.table_game() && g.screen == Screen::Game));
    let h0 = host.g.as_ref().unwrap().state_hash();
    assert!(guests.iter().all(|g| g.g.as_ref().unwrap().state_hash() == h0), "everyone starts from the same position");
    {
        let g = guests[1].g.as_ref().unwrap();
        assert!(g.players[0].human && g.players[1].human && g.players[2].human && !g.players[3].human);
    }
    // play: everyone moves for themselves; the host plays the AI seat
    let mut corrupted = false;
    let t0 = std::time::Instant::now();
    loop {
        now += 0.05;
        let mut apps: Vec<&mut App> = vec![&mut host];
        apps.extend(guests.iter_mut());
        for a in apps {
            a.poll_mp(now);
            a.poll_party(now);
            if a.screen != Screen::Game {
                continue;
            }
            let Some(mut g) = a.g.take() else { continue };
            if g.winner.is_none() {
                let you = a.table_you();
                let busy = a.table.as_ref().and_then(|t| t.net.as_ref()).is_some_and(|n| n.awaiting);
                if !busy && !g.out[you] {
                    if let Some(i) = mp_ui::auto_input(&g, you) {
                        if a.submit(&mut g, i).is_ok() {
                            a.changed(&mut g, now);
                        }
                    }
                }
                a.tick(&mut g, now);
            }
            a.g = Some(g);
        }
        // once, knock a friend's copy out of step: the next move's digest catches it. Not while a
        // prompt is open on that copy: answering re-runs the action from the snapshot taken before
        // it, which undoes the damage (state_hash doesn't cover the snapshot), and nothing is caught.
        if !corrupted
            && host.g.as_ref().map_or(0, |g| g.rec.inputs().len()) > 60
            && host.g.as_ref().is_some_and(|g| g.winner.is_none())
            && guests[0].g.as_ref().is_some_and(|g| g.pending.is_none())
        {
            if let Some(g) = guests[0].g.as_mut() {
                g.turn_num += 1;
                corrupted = true;
            }
        }
        let done = host.g.as_ref().is_some_and(|g| g.winner.is_some())
            && guests.iter().all(|x| {
                x.g.as_ref().is_some_and(|g| {
                    g.winner.is_some() && g.rec.inputs().len() == host.g.as_ref().unwrap().rec.inputs().len()
                })
            });
        if done {
            break;
        }
        assert!(
            t0.elapsed().as_secs() < 240,
            "the online game finishes: host inputs {}",
            host.g.as_ref().map_or(0, |g| g.rec.inputs().len())
        );
        std::thread::sleep(std::time::Duration::from_micros(20));
    }
    let hg = host.g.as_ref().unwrap();
    assert!(
        hg.rec.inputs().len() > 100 && hg.turn_num > 4,
        "a real game: {} moves, {} turns",
        hg.rec.inputs().len(),
        hg.turn_num
    );
    eprintln!(
        "online table: {} moves, {} turns, winner {:?} ({})",
        hg.rec.inputs().len(),
        hg.turn_num,
        hg.winner,
        hg.win_reason
    );
    for g in &guests {
        let gg = g.g.as_ref().unwrap();
        assert_eq!(gg.state_hash(), hg.state_hash(), "the same final position");
        assert_eq!(gg.winner, hg.winner);
    }
    assert!(
        corrupted && guests[0].table.as_ref().unwrap().net.as_ref().unwrap().resyncs >= 1,
        "the friend noticed and asked to resync"
    );
    // back to the table together
    host.on_btn_for_test(Btn::TblAgain, now);
    for _ in 0..20 {
        step(&mut host, &mut guests, &mut now);
    }
    assert!(guests.iter().all(|g| g.screen == Screen::Table && !g.table_game()));
}

#[test]
fn a_sealed_league_runs_through_the_app() {
    let ctx = egui::Context::default();
    let mut app = App::blank();
    app.lg.nosave = true;
    app.lg.run = None;
    app.on_menu_btn(Btn::League, &ctx, 0.0);
    assert!(app.screen == Screen::League && app.lg.view == league_ui::View::Hub);
    app.on_menu_btn(Btn::LgNew, &ctx, 0.0);
    assert_eq!(app.lg.run.as_ref().unwrap().packs(), 10);
    assert_eq!((app.lg.view, app.lg.show.len()), (league_ui::View::Packs, 10));
    app.on_menu_btn(Btn::LgNext, &ctx, 0.0);
    assert_eq!(app.lg.at, 1);
    app.on_menu_btn(Btn::LgAll, &ctx, 0.0);
    assert_eq!(app.lg.view, league_ui::View::Build);
    // can't play before there's a deck
    app.on_menu_btn(Btn::LgDone, &ctx, 0.0);
    app.on_menu_btn(Btn::LgPlay, &ctx, 0.0);
    assert!(app.screen == Screen::League && app.mtch.is_none());
    app.on_menu_btn(Btn::LgBuild, &ctx, 0.0);
    app.on_menu_btn(Btn::LgAuto, &ctx, 0.0);
    assert!(!app.lg.issues.iter().any(|x| x.error), "{:?}", app.lg.issues);
    // take a card out and put it back; a battlefield can't go in the deck
    let some = app.lg.deck.main[0].0;
    app.on_menu_btn(Btn::LgRem(some), &ctx, 0.0);
    assert!(app.lg.issues.iter().any(|x| x.error));
    app.on_menu_btn(Btn::LgAdd(some), &ctx, 0.0);
    assert!(!app.lg.issues.iter().any(|x| x.error));
    if let Some(&b) = app.lg.pool().battlefields().first() {
        assert!(app.lg.add(b).is_err());
    }
    // runes shift but stay 12
    let dm = app.lg.doms()[0];
    app.on_menu_btn(Btn::LgRune(Dom::ALL.iter().position(|x| *x == dm).unwrap() as u8, true), &ctx, 0.0);
    assert_eq!(app.lg.deck.rune_count(), 12);
    app.on_menu_btn(Btn::LgDone, &ctx, 0.0);
    assert!(app.lg.run.as_ref().unwrap().deck_ok());
    // match 1, game 1: the battlefield pick
    app.on_menu_btn(Btn::LgPlay, &ctx, 0.0);
    assert!(app.screen == Screen::Setup);
    let opts = app.mtch.as_ref().unwrap().options(H);
    assert_eq!(*opts.last().unwrap(), rb_engine::sealed::blank_bf(), "a blank is always there");
    app.on_menu_btn(Btn::BfPick(opts[0]), &ctx, 0.0);
    app.quick_launch(0.0);
    assert!(app.screen == Screen::Game && app.ai_level() == ai::Level::Normal);
    assert_eq!(app.g.as_ref().unwrap().bfs[H].id.idx(), opts[0]);
    assert!(app.live.as_ref().unwrap().label.starts_with("Sealed League"));
    // the AI wins game 1: next game straight away, and you choose who goes first
    app.g.as_mut().unwrap().winner = Some(A);
    app.poll_match();
    app.poll_match();
    assert_eq!(app.lg.run.as_ref().unwrap().current.as_ref().unwrap().games, vec![false], "counted once");
    app.on_btn_for_test(Btn::NextGame, 1.0);
    let m = app.mtch.as_ref().unwrap();
    assert!(app.screen == Screen::Setup && m.game_no == 2 && m.wins == [0, 1] && m.first.is_none());
    let copies = app.lg.pool().battlefields().iter().filter(|&&b| b == opts[0]).count();
    assert_eq!(m.options(H).contains(&opts[0]), copies > 1 || opts[0] == rb_engine::sealed::blank_bf());
    let pick = m.options(H)[0];
    app.on_menu_btn(Btn::BfPick(pick), &ctx, 1.0);
    app.on_menu_btn(Btn::GoFirst(0), &ctx, 1.0);
    app.quick_launch(1.0);
    app.g.as_mut().unwrap().winner = Some(H);
    app.poll_match();
    // leave to rebuild between games, then come back to game 3 (the AI lost: it goes first)
    app.on_btn_for_test(Btn::MatchQuit, 2.0);
    assert!(app.screen == Screen::League && app.mtch.is_none());
    app.on_menu_btn(Btn::LgPlay, &ctx, 2.0);
    let m = app.mtch.as_ref().unwrap();
    assert_eq!((m.game_no, m.wins, m.first), (3, [1, 1], Some(A)));
    let pick = m.options(H)[0];
    app.on_menu_btn(Btn::BfPick(pick), &ctx, 2.0);
    app.quick_launch(2.0);
    app.g.as_mut().unwrap().winner = Some(H);
    app.poll_match();
    app.on_btn_for_test(Btn::NextGame, 3.0);
    let l = app.lg.run.as_ref().unwrap();
    assert!(app.screen == Screen::League && l.current.is_none());
    assert_eq!((l.wins, l.losses, l.prizes), (1, 0, 2), "a pack for playing, one for winning");
    // prize packs before the next match
    app.on_menu_btn(Btn::LgPlay, &ctx, 3.0);
    assert!(app.mtch.is_none());
    app.on_menu_btn(Btn::LgPrizes, &ctx, 3.0);
    app.on_menu_btn(Btn::LgSet(0), &ctx, 3.0);
    assert_eq!((app.lg.view, app.lg.then), (league_ui::View::Packs, league_ui::View::Prize));
    app.on_menu_btn(Btn::LgNext, &ctx, 3.0);
    app.on_menu_btn(Btn::LgSet(4), &ctx, 3.0);
    app.on_menu_btn(Btn::LgNext, &ctx, 3.0);
    assert_eq!(app.lg.view, league_ui::View::Build, "rebuild after the last prize pack");
    let l = app.lg.run.as_ref().unwrap();
    assert_eq!((l.packs(), l.prizes, l.opened[10].set.as_str(), l.opened[11].set.as_str()), (12, 0, "OGN", "RAD"));
    app.on_menu_btn(Btn::LgDone, &ctx, 3.0);
    // concede match 2: it takes two clicks, and counts as a loss with one pack
    app.on_menu_btn(Btn::LgPlay, &ctx, 4.0);
    app.on_menu_btn(Btn::MatchQuit, &ctx, 4.0);
    app.on_menu_btn(Btn::LgConcede, &ctx, 4.0);
    assert_eq!(app.lg.run.as_ref().unwrap().losses, 0);
    app.on_menu_btn(Btn::LgConcede, &ctx, 4.0);
    let l = app.lg.run.as_ref().unwrap();
    assert_eq!((l.wins, l.losses, l.prizes, l.history.len()), (1, 1, 1, 2));
    // a real game against a sealed deck plays out in the app
    while app.lg.run.as_ref().unwrap().prizes > 0 {
        app.on_menu_btn(Btn::LgPrizes, &ctx, 5.0);
        app.on_menu_btn(Btn::LgSet(2), &ctx, 5.0);
        app.on_menu_btn(Btn::LgNext, &ctx, 5.0);
    }
    app.on_menu_btn(Btn::LgDone, &ctx, 5.0);
    app.on_menu_btn(Btn::LgPlay, &ctx, 5.0);
    app.quick_launch(5.0);
    play_in_app(&mut app, 60);
    let g = app.g.as_ref().unwrap();
    assert!(g.winner.is_some() || g.turn_num >= 60);
    for size in [vec2(1480.0, 920.0), vec2(1024.0, 640.0)] {
        ui_frame(&mut app, &ctx, size, 9.0, vec![]);
    }
    // the run saves and loads
    app.lg.nosave = false;
    app.lg_save_for_test();
    assert_eq!(league_ui::load().as_ref(), app.lg.run.as_ref());
}

/// The section bar: on every menu screen, never in a game; a click goes to its section and closes
/// the screen you leave the way its Back would; the bar's own clicks don't reach the page below.
#[test]
fn the_section_bar_goes_everywhere() {
    let ctx = egui::Context::default();
    let mut app = App::blank();
    app.lg.nosave = true;
    app.lg.run = None;
    let size = vec2(1280.0, 800.0);
    let mut t = 1.0;
    // click a tab by where it was drawn last frame
    let click_tab = |app: &mut App, k: u8, t: &mut f64| {
        ui_frame(app, &ctx, size, *t, vec![]);
        let r = app
            .last_hits
            .iter()
            .find(|h| h.1 == Hit::Btn(Btn::Nav(k)))
            .map(|h| h.0)
            .unwrap_or_else(|| panic!("no tab {k} on {:?}", app.screen));
        assert!(r.max.y <= NAV_H + 0.5, "tab {k} sits in the bar");
        ui_frame(app, &ctx, size, *t + 0.01, click_events(r.center(), egui::PointerButton::Primary, true));
        ui_frame(app, &ctx, size, *t + 0.05, click_events(r.center(), egui::PointerButton::Primary, false));
        *t += 1.0;
    };
    let want = [
        Screen::Menu,
        Screen::Puzzles,
        Screen::Decks,
        Screen::League,
        Screen::Theory,
        Screen::Replays,
        Screen::Stats,
        Screen::Mp,
    ];
    for (k, s) in want.iter().enumerate() {
        click_tab(&mut app, k as u8, &mut t);
        assert_eq!(app.screen, *s, "tab {k}");
        assert_eq!(app.tab(), Some(Tab::ALL[k]));
    }
    // a sub-page: the builder is under Decks, and leaving it from the bar closes it
    app.on_menu_btn(Btn::Decks, &ctx, t);
    app.on_menu_btn(Btn::NewDeck, &ctx, t);
    assert_eq!(app.screen, Screen::Builder);
    assert_eq!(app.tab(), Some(Tab::Decks));
    click_tab(&mut app, 6, &mut t);
    assert!(app.builder.is_none() && app.screen == Screen::Stats);
    // choosing a deck for a side belongs to Play; the import box is closed on the way out
    app.on_menu_btn(Btn::Slot(0), &ctx, t);
    assert_eq!(app.tab(), Some(Tab::Play));
    app.on_menu_btn(Btn::Import, &ctx, t);
    ui_frame(&mut app, &ctx, size, t, vec![]);
    // (under the dialog the bar can't be clicked)
    let r = app.last_hits.iter().find(|h| h.1 == Hit::Btn(Btn::Nav(4))).map(|h| h.0).unwrap();
    ui_frame(&mut app, &ctx, size, t + 0.01, click_events(r.center(), egui::PointerButton::Primary, true));
    ui_frame(&mut app, &ctx, size, t + 0.05, click_events(r.center(), egui::PointerButton::Primary, false));
    assert_eq!(app.screen, Screen::Decks, "the dialog holds the bar back");
    app.nav_to(Tab::Replays, &ctx, t);
    assert!(app.import.is_none() && app.deck_for.is_none() && app.screen == Screen::Replays);
    // the league's builder keeps its deck when you leave from the bar
    app.on_menu_btn(Btn::League, &ctx, t);
    app.on_menu_btn(Btn::LgNew, &ctx, t);
    app.on_menu_btn(Btn::LgAll, &ctx, t);
    assert_eq!(app.lg.view, league_ui::View::Build);
    let unit =
        app.lg.pool().cards.iter().map(|c| c.0).find(|&i| rb_engine::catalog::catalog().get(i).is_unit()).unwrap();
    app.on_menu_btn(Btn::LgClear, &ctx, t);
    app.on_menu_btn(Btn::LgAdd(unit), &ctx, t);
    assert_eq!(app.lg.deck.main_count(), 1);
    app.nav_to(Tab::Stats, &ctx, t);
    app.nav_to(Tab::League, &ctx, t);
    assert_eq!(app.lg.view, league_ui::View::Hub);
    assert_eq!(app.lg.run.as_ref().unwrap().deck().0.main_count(), 1, "kept");
    // the sound buttons in the bar work on any page, once
    let muted = app.sound.settings.muted;
    click_tab_sound(&mut app, &ctx, size, &mut t);
    assert_ne!(app.sound.settings.muted, muted);
    // a game takes the whole window: no bar
    app.screen = Screen::Menu;
    app.start(t);
    ui_frame(&mut app, &ctx, size, t + 0.1, vec![]);
    assert_eq!(app.tab(), None);
    assert!(!app.last_hits.iter().any(|h| matches!(h.1, Hit::Btn(Btn::Nav(_)))));
    fn click_tab_sound(app: &mut App, ctx: &egui::Context, size: egui::Vec2, t: &mut f64) {
        ui_frame(app, ctx, size, *t, vec![]);
        let r = app.last_hits.iter().find(|h| h.1 == Hit::Btn(Btn::SoundMute)).map(|h| h.0).unwrap();
        ui_frame(app, ctx, size, *t + 0.01, click_events(r.center(), egui::PointerButton::Primary, true));
        ui_frame(app, ctx, size, *t + 0.05, click_events(r.center(), egui::PointerButton::Primary, false));
        *t += 1.0;
    }
}

#[test]
fn button_labels_read_in_title_case() {
    for (a, b) in [
        ("PLAY VS AI", "Play vs AI"),
        ("USE FOR AI", "Use for AI"),
        ("START BEST OF 3", "Start Best of 3"),
        ("FFA · 2V2", "FFA · 2v2"),
        ("COPY TTS", "Copy TTS"),
        ("ART: ON", "Art: On"),
        ("CAN'T", "Can't"),
        ("LEAVE?", "Leave?"),
        ("BO3", "Bo3"),
        ("5M", "5m"),
        ("Kai'Sa", "Kai'Sa"),
        ("vs AI", "vs AI"),
        ("AUTO-BUILD", "Auto-build"),
        ("SET UP THE TABLE", "Set Up the Table"),
    ] {
        assert_eq!(btn_case(a), b);
    }
}

#[test]
fn a_pack_tears_open_and_thumbs_through() {
    use crate::sound::Sfx;
    use pack_ui::{Rip, FLIP_SECS, TEAR_SECS};
    let ctx = egui::Context::default();
    let mut app = App::blank();
    app.sound.settings = crate::sound::Settings { volume: 1.0, muted: false, light_fx: false };
    app.lg.nosave = true;
    app.lg.run = None;
    app.on_menu_btn(Btn::League, &ctx, 0.0);
    app.on_menu_btn(Btn::LgNew, &ctx, 0.0);
    assert_eq!(app.lg.pk.rip, Rip::Sealed);
    let n = app.pack_cards().len();
    assert_eq!(n, 13);
    // drawn at both sizes in every state without trouble
    let sizes = [vec2(1480.0, 920.0), vec2(1024.0, 640.0)];
    for s in sizes {
        ui_frame(&mut app, &ctx, s, 0.1, vec![]);
    }
    // the rip, then the stack is up after the opening
    app.on_menu_btn(Btn::LgTear, &ctx, 1.0);
    assert_eq!(app.lg.pk.rip, Rip::Tearing);
    assert!(app.sound.played.contains(&Sfx::PackTear));
    for s in sizes {
        ui_frame(&mut app, &ctx, s, 1.5, vec![]);
    }
    app.pack_tick(1.0 + TEAR_SECS * 0.5);
    assert_eq!(app.lg.pk.rip, Rip::Tearing, "still opening");
    app.pack_tick(1.0 + TEAR_SECS + 0.01);
    assert_eq!(app.lg.pk.rip, Rip::Open);
    // thumb through by hand: one card a click, nothing past the end
    let mut t = 3.0;
    for k in 0..n {
        app.on_menu_btn(Btn::LgFlip, &ctx, t);
        assert_eq!(app.lg.pk.shown, k + 1);
        for s in sizes {
            ui_frame(&mut app, &ctx, s, t + FLIP_SECS * 0.3, vec![]);
        }
        t += 1.0;
        app.pack_tick(t);
    }
    app.on_menu_btn(Btn::LgFlip, &ctx, t);
    assert_eq!(app.lg.pk.shown, n);
    assert!(app.sound.played.contains(&Sfx::CardFlip));
    assert!(app.lg.pk.sounds.is_empty(), "every chime went off");
    let cards = app.pack_cards();
    let rarest = |r: &str| cards.iter().any(|&i| rb_engine::catalog::catalog().get(i).rarity == r);
    if rarest("Rare") {
        assert!(app.sound.played.contains(&Sfx::RevealRare));
    }
    if rarest("Epic") {
        assert!(app.sound.played.contains(&Sfx::RevealEpic));
    }
    for s in sizes {
        ui_frame(&mut app, &ctx, s, t + 1.0, vec![]);
    }
    // Space goes on to the next pack, which starts sealed
    app.pack_key(t + 1.0);
    assert_eq!((app.lg.at, app.lg.pk.rip, app.lg.pk.shown), (1, Rip::Sealed, 0));
    // Reveal all tears it and flips the lot by itself
    app.on_menu_btn(Btn::LgRevealAll, &ctx, 20.0);
    assert!(app.lg.pk.auto && app.lg.pk.rip == Rip::Tearing);
    let mut t = 20.0;
    while app.lg.pk.shown < n && t < 60.0 {
        t += 0.1;
        app.pack_tick(t);
    }
    assert_eq!(app.lg.pk.shown, n);
    app.pack_tick(t + 0.1);
    assert!(!app.lg.pk.auto);
    // a click mid-opening skips the animation
    app.on_menu_btn(Btn::LgNext, &ctx, 70.0);
    app.on_menu_btn(Btn::LgFlip, &ctx, 70.0);
    assert_eq!(app.lg.pk.rip, Rip::Tearing);
    app.on_menu_btn(Btn::LgFlip, &ctx, 70.1);
    assert_eq!((app.lg.pk.rip, app.lg.pk.shown), (Rip::Open, 0));
    // Open all packs goes to the pool with everything opened
    app.on_menu_btn(Btn::LgAll, &ctx, 71.0);
    assert_eq!(app.lg.view, league_ui::View::Build);
    let all: usize = app.lg.run.as_ref().unwrap().opened.iter().map(|p| p.cards().len()).sum();
    assert_eq!(app.lg.pool().size() as usize, all);
    assert!(all >= 10 * 12);
}

#[test]
fn best_of_three_follows_the_match_rules() {
    let ctx = egui::Context::default();
    let mut app = App::blank();
    app.meta.on = false;
    app.on_menu_btn(Btn::Format(1), &ctx, 0.0);
    app.on_menu_btn(Btn::First(1), &ctx, 0.0);
    app.on_menu_btn(Btn::Start, &ctx, 0.0);
    assert!(app.screen == Screen::Setup && app.g.is_none(), "battlefield pick comes first");
    let my_bfs = app.mtch.as_ref().unwrap().decks[H].bfs.clone();
    assert!(app.mtch.as_ref().unwrap().first == Some(H), "game 1: the menu's choice");
    app.on_menu_btn(Btn::SetupStart, &ctx, 0.0);
    assert!(app.g.is_none(), "can't start without a battlefield");
    app.on_menu_btn(Btn::BfPick(my_bfs[1]), &ctx, 0.0);
    app.quick_launch(0.0); // waits for the AI's pick
    let ids = |app: &App| app.g.as_ref().unwrap().bfs.iter().map(|b| b.id.idx()).collect::<Vec<_>>();
    let g1 = ids(&app);
    assert_eq!(g1[H], my_bfs[1], "your pick is in play");
    // the AI wins game 1
    app.g.as_mut().unwrap().winner = Some(A);
    app.poll_match();
    app.poll_match();
    assert_eq!(app.mtch.as_ref().unwrap().wins, [0, 1], "counted once");
    app.on_btn_for_test(Btn::NextGame, 1.0);
    let m = app.mtch.as_ref().unwrap();
    assert_eq!(m.game_no, 2);
    assert!(m.first.is_none(), "you lost, so you choose who goes first (TR 407.4)");
    assert!(!m.options(H).contains(&g1[H]), "no battlefield twice in a match");
    app.on_menu_btn(Btn::BfPick(g1[H]), &ctx, 1.0);
    assert!(app.mtch.as_ref().unwrap().my_pick.is_none(), "a played battlefield can't be picked");
    app.on_menu_btn(Btn::GoFirst(1), &ctx, 1.0);
    assert_eq!(app.mtch.as_ref().unwrap().first, Some(A));
    app.quick_launch(1.0);
    let g2 = ids(&app);
    assert!(g2[H] != g1[H] && g2[A] != g1[A], "both sides play new battlefields");
    assert_eq!(app.g.as_ref().unwrap().first, A);
    // you win game 2: the AI lost, so it chooses (and goes first); game 3 uses the last battlefield
    app.g.as_mut().unwrap().winner = Some(H);
    app.poll_match();
    app.on_btn_for_test(Btn::NextGame, 2.0);
    let m = app.mtch.as_ref().unwrap();
    assert_eq!((m.wins, m.first), ([1, 1], Some(A)));
    let left = m.options(H);
    assert_eq!(left.len(), 1);
    assert_eq!(m.my_pick, Some(left[0]), "the only one left is picked for you");
    app.quick_launch(2.0);
    let g3 = ids(&app);
    let mut all = vec![g1[H], g2[H], g3[H]];
    all.sort();
    all.dedup();
    assert_eq!(all.len(), 3, "three games, three different battlefields");
    app.g.as_mut().unwrap().winner = Some(H);
    app.poll_match();
    assert!(app.mtch.as_ref().unwrap().decided());
    app.on_btn_for_test(Btn::NextGame, 3.0);
    assert_eq!(app.mtch.as_ref().unwrap().game_no, 1, "a decided match starts a new one");
}

#[test]
fn sideboarding_is_one_for_one_and_legal() {
    let ctx = egui::Context::default();
    let mut app = App::blank();
    app.meta.on = false;
    app.format = 1;
    let i = app.library.iter().position(|d| d.meta.is_some() && !d.deck.side.is_empty()).unwrap();
    app.slots[H] = i;
    app.start(0.0);
    app.g.as_mut().unwrap().winner = Some(A);
    app.poll_match();
    app.on_btn_for_test(Btn::NextGame, 1.0);
    assert!(app.screen == Screen::Sideboard);
    let d0 = app.mtch.as_ref().unwrap().decks[H].clone();
    let (out, inn) = (d0.main[0].0, d0.side.iter().find(|x| x.0 != d0.main[0].0).unwrap().0);
    app.on_menu_btn(Btn::SideCard(0, out), &ctx, 1.0);
    app.on_menu_btn(Btn::SideCard(1, inn), &ctx, 1.0);
    let d1 = app.mtch.as_ref().unwrap().decks[H].clone();
    assert_eq!(d1.main_count(), 40);
    assert!(d1.is_legal());
    assert_eq!(app.mtch.as_ref().unwrap().swaps(H).len(), 2, "one card in, one out");
    assert_eq!(app.library[i].deck, d0, "the library deck stays as registered");
    app.on_menu_btn(Btn::SideReset, &ctx, 1.0);
    assert_eq!(app.mtch.as_ref().unwrap().decks[H], d0);
    app.on_menu_btn(Btn::SideDone, &ctx, 1.0);
    assert!(app.screen == Screen::Setup);
}

#[test]
fn import_save_assign_and_play_an_imported_deck() {
    let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let file = std::env::temp_dir().join(format!("rb_decks_test_{}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    std::env::set_var("RB_DECKS_FILE", &file);
    let ctx = egui::Context::default();
    let mut app = App::blank();
    app.meta.on = false;
    let m = rb_engine::meta::entries().len() + rb_engine::top::entries().len();
    assert_eq!(app.library.len(), 2 + m);
    // a Viktor list exported as a deck code, imported as the AI's deck
    let code = rb_engine::decks::Deck::from_list(&DeckId::Viktor.list()).to_code().unwrap();
    app.on_menu_btn(Btn::Decks, &ctx, 0.0);
    app.on_menu_btn(Btn::Import, &ctx, 0.0);
    let ib = app.import.as_mut().unwrap();
    ib.text = code.clone();
    ib.result = Some(rb_engine::decks::import(&ib.text));
    ib.name = "My Viktor".into();
    app.on_menu_btn(Btn::ImportSave, &ctx, 0.0);
    assert!(app.import.is_none());
    assert_eq!(app.library.len(), 3 + m);
    assert_eq!(app.deck_sel, 2 + m);
    assert!(app.library[2 + m].playable.is_ok(), "{:?}", app.library[2 + m].playable);
    app.on_menu_btn(Btn::Use(1), &ctx, 0.0);
    assert_eq!(app.slots, [0, 2 + m]);
    // persisted and reloaded
    let (lib, warn) = library::load();
    assert!(warn.is_none());
    assert_eq!(lib.len(), 3 + m);
    assert_eq!(lib[2 + m].name, "My Viktor");
    app.start(0.0);
    let g = app.g.as_ref().unwrap();
    assert_eq!(g.players[A].deck_name, "My Viktor");
    assert_eq!(g.players[A].legend.id, Cid::named("Viktor, Herald of the Arcane"));
    // deleting moves the AI back to its starter
    app.screen = Screen::Decks;
    app.deck_sel = 2 + m;
    app.on_menu_btn(Btn::Delete, &ctx, 0.0);
    assert_eq!(app.library.len(), 2 + m);
    assert_eq!(app.slots, [0, 1]);
    let _ = std::fs::remove_file(&file);
}

#[test]
fn meta_cycle_stays_locked_until_every_deck_plays() {
    let file = std::env::temp_dir().join(format!("rb_meta_{}.json", std::process::id()));
    std::env::set_var("RB_META_FILE", &file);
    let ctx = egui::Context::default();
    let mut app = App::blank();
    let (ready, n, left) = app.meta_progress();
    assert_eq!(n, rb_engine::meta::entries().len());
    if ready < n {
        assert!(left > 0);
        app.on_menu_btn(Btn::Meta(1), &ctx, 0.0);
        assert!(!app.meta.on, "locked cycle must not turn on");
        app.meta.on = true; // e.g. a stale prefs file
        app.start(0.0);
        assert!(app.g.is_none(), "no game while the cycle is locked");
        assert!(app.meta_next(1).is_none());
    } else {
        app.on_menu_btn(Btn::Meta(1), &ctx, 0.0);
        assert!(app.meta.on);
        let mut last = None;
        for s in 0..(2 * n as u64) {
            let i = app.meta_next(s).unwrap();
            assert_ne!(Some(i), last);
            last = Some(i);
        }
        assert_eq!(library::load_meta().cycle, app.meta.cycle, "bag persisted");
    }
    let _ = std::fs::remove_file(&file);
}

fn setup(decks: [DeckId; 2]) -> (App, Game) {
    let mut g = Game::new(decks, ["You", "Opponent"], 11, Some(H));
    g.dispatch(H, Action::Mulligan(vec![])).unwrap();
    g.dispatch(A, Action::Mulligan(vec![])).unwrap();
    (App::blank(), g)
}
fn give(g: &mut Game, id: Cid) -> u32 {
    let uid = g.uid();
    g.players[H].hand.push(Card { uid, id });
    uid
}
fn runes(g: &mut Game, d: Dom, n: usize) {
    for _ in 0..n {
        let uid = g.uid();
        g.players[H].runes.push(Rune { uid, dom: d, exhausted: false });
    }
}
fn unit(g: &mut Game, pi: usize, id: Cid, dest: Dest) -> u32 {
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
fn click_unit_card_then_base_plays_it() {
    let (mut app, mut g) = setup([DeckId::Jinx, DeckId::Viktor]);
    runes(&mut g, Dom::Fury, 6);
    g.bfs[0].ctrl = Some(H);
    let c = give(&mut g, Cid::named("Blazing Scorcher"));
    app.on_hit(&mut g, Hit::Hand(c), 0.0, false);
    assert!(matches!(app.sel, Sel::Card { mode: Mode::Loc, .. }), "two locations → choose");
    app.on_hit(&mut g, Hit::Base, 0.0, false);
    assert!(g.players[H].base.iter().any(|u| u.id == Cid::named("Blazing Scorcher")));
}
#[test]
fn drag_card_onto_battlefield_plays_it_there() {
    let (mut app, mut g) = setup([DeckId::Jinx, DeckId::Viktor]);
    runes(&mut g, Dom::Fury, 6);
    g.bfs[1].ctrl = Some(H);
    let c = give(&mut g, Cid::named("Blazing Scorcher"));
    app.on_hit(&mut g, Hit::Hand(c), 0.0, false);
    app.on_hit(&mut g, Hit::Bf(1), 0.0, true);
    assert!(g.bfs[1].units.iter().any(|u| u.id == Cid::named("Blazing Scorcher")));
}
#[test]
fn spell_target_click_puts_it_on_the_chain() {
    let (mut app, mut g) = setup([DeckId::Jinx, DeckId::Viktor]);
    runes(&mut g, Dom::Fury, 4);
    g.bfs[0].ctrl = Some(A);
    let e = unit(&mut g, A, Cid::named("Eager Apprentice"), Dest::Bf(0));
    let c = give(&mut g, Cid::named("Void Seeker"));
    app.on_hit(&mut g, Hit::Hand(c), 0.0, false);
    assert!(matches!(app.sel, Sel::Card { mode: Mode::Tg, .. }));
    app.on_hit(&mut g, Hit::Unit(e), 0.0, false);
    assert_eq!(g.chain.len(), 1);
}
#[test]
fn select_unit_then_battlefield_moves_and_drag_works() {
    let (mut app, mut g) = setup([DeckId::Jinx, DeckId::Viktor]);
    let u = unit(&mut g, H, Cid::named("Blazing Scorcher"), Dest::Base);
    app.on_hit(&mut g, Hit::Unit(u), 0.0, false);
    assert!(matches!(&app.sel, Sel::Units(v) if v == &vec![u]));
    app.on_hit(&mut g, Hit::Bf(0), 0.0, false);
    assert!(g.showdown.is_some() && g.loc_of(u) == Some(Loc::Bf(0)));
}
#[test]
fn damage_assignment_modal_flow() {
    let (mut app, mut g) = setup([DeckId::Jinx, DeckId::Viktor]);
    g.bfs[0].ctrl = Some(A);
    let big = unit(&mut g, A, Cid::named("Blazing Scorcher"), Dest::Bf(0));
    let small = unit(&mut g, A, Cid::named("Soaring Scout"), Dest::Bf(0));
    let a = unit(&mut g, H, Cid::named("Blazing Scorcher"), Dest::Base);
    g.dispatch(H, Action::Move { uids: vec![a], dest: Dest::Bf(0) }).unwrap();
    for _ in 0..10 {
        if g.pending.is_some() {
            break;
        }
        let p = g.priority.unwrap();
        g.dispatch(p, Action::Pass).unwrap();
    }
    assert!(matches!(g.pending_req(), Some(Req::Assign { p: H, .. })));
    app.on_hit(&mut g, Hit::Pick(big), 0.0, false); // lethal 5 on the big one uses everything
    app.on_hit(&mut g, Hit::Btn(Btn::ADone), 0.0, false);
    assert!(matches!(g.pending_req(), Some(Req::Assign { p: A, .. })), "now the defender assigns");
    let r = g.pending_req().cloned().unwrap();
    let ans = ai::ai_choose(&g, &r);
    g.answer(A, ans).unwrap();
    assert!(g.unit(big).is_none() && g.unit(small).is_some());
    let n = g.log.iter().filter(|l| l.text.starts_with("Combat at")).count();
    assert_eq!(
        n,
        1,
        "combat summary logged once: {:?}",
        g.log.iter().rev().take(8).map(|l| l.text.clone()).collect::<Vec<_>>()
    );
}
#[test]
fn discard_prompt_and_mulligan() {
    let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 3, Some(H));
    let mut app = App::blank();
    let first = g.players[H].hand[0].uid;
    app.on_hit(&mut g, Hit::Pick(first), 0.0, false);
    app.on_hit(&mut g, Hit::Btn(Btn::MullConfirm), 0.0, false);
    assert!(g.mull[H] && !g.players[H].hand.iter().any(|c| c.uid == first));
    g.dispatch(A, Action::Mulligan(vec![])).unwrap();
    runes(&mut g, Dom::Fury, 4);
    let c = give(&mut g, Cid::named("Chemtech Enforcer"));
    app.on_hit(&mut g, Hit::Hand(c), 0.0, false);
    app.on_hit(&mut g, Hit::Btn(Btn::Play), 0.0, false);
    // Chemtech's "discard 1" trigger: pass priority until the prompt shows
    for _ in 0..6 {
        if g.pending.is_some() {
            break;
        }
        let p = g.priority.unwrap();
        g.dispatch(p, Action::Pass).unwrap();
    }
    assert!(matches!(g.pending_req(), Some(Req::Discard { .. })));
    let pick = g.players[H].hand[0].uid;
    app.on_hit(&mut g, Hit::Pick(pick), 0.0, false);
    app.on_hit(&mut g, Hit::Btn(Btn::PDone), 0.0, false);
    assert!(g.players[H].trash.iter().any(|x| x.uid == pick));
}

// ------------------------------------------------------------------ the board's sequences (cine.rs)
/// The app as if it were drawing the board (the sequences need to know where it is).
fn on_board(app: &mut App, g: &Game) {
    app.screen = Screen::Game;
    app.cine.patient = true;
    app.cine.board = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 640.0));
    app.last_fx = g.fx_n;
    app.last_log_n = g.log_n;
    crate::vfx::set_quality(crate::vfx::Quality::Full);
}
fn play_to_base(app: &mut App, g: &mut Game, c: u32, now: f64) {
    app.on_hit(g, Hit::Hand(c), now, false);
    if matches!(app.sel, Sel::Card { mode: Mode::Loc, .. }) {
        app.on_hit(g, Hit::Base, now, false);
    } else if matches!(app.sel, Sel::Card { .. }) {
        app.on_hit(g, Hit::Btn(Btn::Play), now, false);
    }
}
#[test]
fn a_champion_makes_an_entrance_and_the_game_waits_for_it() {
    let (mut app, mut g) = setup([DeckId::Jinx, DeckId::Viktor]);
    on_board(&mut app, &g);
    runes(&mut g, Dom::Fury, 8);
    let c = give(&mut g, Cid::named("Jinx, Demolitionist"));
    play_to_base(&mut app, &mut g, c, 10.0);
    let jinx = g.players[H].base.iter().find(|u| u.id == Cid::named("Jinx, Demolitionist")).map(|u| u.uid);
    let jinx = jinx.expect("Jinx is played");
    let s = app.cine.splash.expect("a champion gets its entrance");
    assert_eq!(s.uid, jinx);
    assert!(app.cine.hides(jinx, 10.5), "the unit waits off the board while its card is shown");
    assert!(!app.cine.hides(jinx, s.end + 0.2), "and is drawn once it has flown to its place");
    assert!(app.cine.busy_until > s.end && app.cine.busy_until <= 10.0 + 3.2, "the AI waits, but never long");
    assert!(app.cine.holds_prompt(10.5), "its 'discard 2' waits for the entrance to finish");
    assert!(!app.cine.holds_prompt(s.end + 0.5));
    assert!(crate::vfx::busy());
    // the tick flies the card down, then lets it go
    app.cine_tick(s.end + 0.01);
    assert!(app.cine.splash.as_ref().is_some_and(|s| s.launched));
    app.cine_tick(s.end + 1.0);
    assert!(app.cine.splash.is_none() && app.cine.hidden.is_empty());
    // the AI doesn't move while the board is busy (nothing in the game changes)
    let (log_n, fx_n) = (g.log_n, g.fx_n);
    app.tick(&mut g, 10.4);
    assert_eq!((g.log_n, g.fx_n), (log_n, fx_n));
}
#[test]
fn a_spells_damage_shows_when_it_lands() {
    let (mut app, mut g) = setup([DeckId::Jinx, DeckId::Viktor]);
    on_board(&mut app, &g);
    runes(&mut g, Dom::Fury, 4);
    g.bfs[0].ctrl = Some(A);
    let e = unit(&mut g, A, Cid::named("Eager Apprentice"), Dest::Bf(0));
    let c = give(&mut g, Cid::named("Void Seeker"));
    app.on_hit(&mut g, Hit::Hand(c), 20.0, false);
    app.on_hit(&mut g, Hit::Unit(e), 20.0, false);
    assert_eq!(g.chain.len(), 1);
    for _ in 0..4 {
        if g.chain.is_empty() {
            break;
        }
        let p = g.priority.unwrap();
        g.dispatch(p, Action::Pass).unwrap();
    }
    assert!(g.chain.is_empty() && g.unit(e).is_none(), "Void Seeker resolved and killed it");
    app.rects.insert(e, Rect::from_min_size(egui::pos2(700.0, 200.0), egui::vec2(80.0, 110.0)));
    app.changed(&mut g, 21.0);
    let f = app.floats.iter().find(|f| f.uid == e).expect("a damage number for the unit");
    assert!(f.t0 > 21.2, "the number waits for the missile: {}", f.t0);
    assert!(app.ghosts.iter().any(|gh| gh.t0 >= f.t0), "and it dies when hit, not before");
    assert!(app.cine.busy_until > f.t0, "the AI waits until it has landed");
    assert!(app.cine.cast.iter().any(|c| c.id == Cid::named("Void Seeker")), "the card is shown being cast");
}
#[test]
fn light_effects_skip_the_entrances() {
    let (mut app, mut g) = setup([DeckId::Jinx, DeckId::Viktor]);
    on_board(&mut app, &g);
    crate::vfx::set_quality(crate::vfx::Quality::Light);
    runes(&mut g, Dom::Fury, 8);
    let c = give(&mut g, Cid::named("Jinx, Demolitionist"));
    play_to_base(&mut app, &mut g, c, 30.0);
    assert!(g.players[H].base.iter().any(|u| u.id == Cid::named("Jinx, Demolitionist")));
    assert!(app.cine.splash.is_none() && app.cine.hidden.is_empty());
    assert!(crate::vfx::shake_offset() == egui::Vec2::ZERO);
    crate::vfx::set_quality(crate::vfx::Quality::Full);
}

// ------------------------------------------------------------------ momentum, the recap, the upgrade advisor
fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let t = std::time::Instant::now();
    while !done() {
        assert!(t.elapsed().as_secs() < 120, "{what} never finished");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}
#[test]
fn a_finished_game_has_a_recap_that_opens_its_replay() {
    let mut app = App::blank();
    app.meta.on = false;
    app.start(0.0);
    let mut g = app.g.take().unwrap();
    let pol = ai::Policy::new(ai::Level::Normal);
    while g.winner.is_none() && ai::ai_step_with(&mut g, [&pol, &pol]) {}
    assert!(!app.can_recap(&g), "not before it's saved");
    app.g = Some(g);
    app.poll_live(1.0);
    let ctx = egui::Context::default();
    let size = vec2(1480.0, 920.0);
    for k in 0..3 {
        ui_frame(&mut app, &ctx, size, 1.0 + k as f64 * 0.1, vec![]);
    }
    assert!(app.last_hits.iter().any(|h| h.1 == Hit::Btn(Btn::Recap)), "the end screen offers it");
    app.open_recap();
    assert_eq!(app.overlay, Some(Btn::Recap));
    let r = app.last_rep.clone().unwrap();
    wait_for("the graph", || app.recap_ready(&r));
    ui_frame(&mut app, &ctx, size, 2.0, vec![]);
    // watch the replay: every way out leads back to the end screen, with the match still there
    app.go_to_moment(None, 3.0);
    assert!(app.screen == Screen::Replay && app.replay_from_game && app.overlay.is_none());
    ui_frame(&mut app, &ctx, size, 3.0, vec![]);
    app.on_replay_btn(Btn::RBack, 4.0);
    assert!(app.screen == Screen::Game && app.overlay == Some(Btn::Recap) && app.g.is_some());
    ui_frame(&mut app, &ctx, size, 4.0, vec![]);
    // opened from the list instead, Back goes to the list
    app.view_replay(r, 5.0);
    assert!(app.screen == Screen::Replay && !app.replay_from_game);
    app.on_replay_btn(Btn::RBack, 6.0);
    assert!(app.screen == Screen::Replays);
}
#[test]
fn a_replay_grades_its_moves_and_leads_to_the_key_ones() {
    use rb_engine::grade::Grade;
    let mut app = App::blank();
    app.meta.on = false;
    app.start(0.0);
    let mut g = app.g.take().unwrap();
    let pol = ai::Policy::new(ai::Level::Easy);
    while g.winner.is_none() && ai::ai_step_with(&mut g, [&pol, &pol]) {}
    app.g = Some(g);
    app.poll_live(1.0);
    app.open_recap();
    let r = app.last_rep.clone().unwrap();
    wait_for("the review", || app.review_ready(&r));
    // every screen and tab draws, on desktop and phone, and its buttons can be pressed over the recap
    let ctx = egui::Context::default();
    for size in [vec2(1480.0, 920.0), vec2(1120.0, 740.0), vec2(393.0, 852.0), vec2(852.0, 393.0)] {
        for tab in [1, 0] {
            app.on_btn_for_test(Btn::RecapTab(tab), 2.0);
            assert_eq!(app.recap_tab, tab);
            ui_frame(&mut app, &ctx, size, 2.0, vec![]);
            ui_frame(&mut app, &ctx, size, 2.1, vec![]);
            assert!(app.last_hits.iter().any(|h| h.1 == Hit::Btn(Btn::RecapTab(1 - tab)) && h.2), "{size:?}");
        }
    }
    // a verdict put in by hand: the replay shows it on its step, and M leads there
    app.go_to_moment(None, 3.0);
    let at =
        r.inputs.iter().position(|i| matches!(i, rb_engine::replay::Input::Act { p: 0, a: Action::EndTurn })).unwrap();
    app.set_verdict(&r, at, Grade::Blunder, 0.3);
    app.go_to_next_key();
    let v = app.viewer.as_ref().unwrap();
    assert_eq!(v.stops[v.at], at + 1);
    let j = app.step_verdict().unwrap();
    assert!(j.at == at && j.grade == Grade::Blunder);
    assert!(app.step_better(&j).unwrap().starts_with("Better: "));
    for size in [vec2(1480.0, 920.0), vec2(1120.0, 740.0), vec2(393.0, 852.0), vec2(852.0, 393.0)] {
        ui_frame(&mut app, &ctx, size, 4.0, vec![]);
    }
}
#[test]
fn training_runs_stops_and_starts_over() {
    let mut app = App::blank();
    let ctx = egui::Context::default();
    app.on_train_btn(Btn::Tr(0), &ctx, 0.0);
    assert!(app.screen == Screen::Train);
    for size in [vec2(1480.0, 920.0), vec2(1120.0, 740.0)] {
        ui_frame(&mut app, &ctx, size, 0.1, vec![]);
        ui_frame(&mut app, &ctx, size, 0.2, vec![]);
        assert!(app.last_hits.iter().any(|h| h.1 == Hit::Btn(Btn::Tr(2))), "{size:?}");
    }
    app.on_train_btn(Btn::Tr(13), &ctx, 0.3);
    app.on_train_btn(Btn::Tr(2), &ctx, 0.3);
    assert!(app.train.running());
    // it goes on while you look elsewhere, and says so
    app.on_train_btn(Btn::Tr(1), &ctx, 0.4);
    assert!(app.train.home_label().starts_with("Training"));
    wait_for("an exam", || {
        app.poll_train(&ctx, 1.0);
        app.train.exams() > 0
    });
    app.on_train_btn(Btn::Tr(3), &ctx, 2.0);
    wait_for("the end", || {
        app.poll_train(&ctx, 2.0);
        !app.train.running()
    });
    // starting over asks first
    app.on_train_btn(Btn::Tr(5), &ctx, 3.0);
    assert!(app.train.exams() > 0);
    app.on_train_btn(Btn::Tr(4), &ctx, 3.0);
    app.on_train_btn(Btn::Tr(5), &ctx, 3.0);
    assert_eq!(app.train.exams(), 0);
}
#[test]
fn the_advisor_needs_a_collection_then_finds_and_saves() {
    let _l = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let file = std::env::temp_dir().join(format!("rb-up-{}.json", std::process::id()));
    std::env::set_var("RB_DECKS_FILE", &file);
    let ctx = egui::Context::default();
    let mut app = App::blank();
    app.coll = None;
    app.open_upgrade(0, 0.0);
    assert!(app.screen != Screen::Upgrade && app.coll_box.is_some(), "asks for the collection first");
    app.coll_box = None;
    app.scene_upgrade("upgrade");
    assert!(app.screen == Screen::Upgrade);
    for b in [Btn::UpLimit(2), Btn::UpTime(0), Btn::UpMode(1), Btn::UpRun] {
        app.on_upgrade_btn(b, &ctx, 1.0);
    }
    assert!(app.upgrade.as_ref().unwrap().running());
    // settings hold still while it runs; leaving the page doesn't stop it
    app.on_upgrade_btn(Btn::UpRun, &ctx, 1.0);
    app.on_upgrade_btn(Btn::UpBack, &ctx, 1.0);
    assert!(app.screen == Screen::Decks);
    wait_for("the search", || {
        app.poll_upgrade(2.0);
        !app.upgrade.as_ref().unwrap().running()
    });
    // a deck's report saves once
    app.scene_upgrade("upgrade_done");
    let n = app.library.len();
    app.on_upgrade_btn(Btn::UpSave, &ctx, 3.0);
    app.on_upgrade_btn(Btn::UpSave, &ctx, 3.0);
    assert_eq!(app.library.len(), n + 1);
    assert!(app.library[n].name.ends_with("upgraded"));
    std::env::remove_var("RB_DECKS_FILE");
    let _ = std::fs::remove_file(&file);
}

// ------------------------------------------------------------------ random-input crash hunt
/// One real frame of the app (its own `ui()`), headless, with these input events.
fn ui_frame(app: &mut App, ctx: &egui::Context, size: egui::Vec2, t: f64, events: Vec<egui::Event>) {
    let mut frame = eframe::Frame::_new_kittest();
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        time: Some(t),
        events,
        ..Default::default()
    };
    let _ = ctx.run_ui(input, |ui| eframe::App::ui(app, ui, &mut frame));
}
/// A random point to aim at: usually inside something clickable from the last frame.
fn aim(app: &App, size: egui::Vec2, r: &mut QRng) -> Pos2 {
    let hits: Vec<&(Rect, Hit, bool)> = {
        let modal = app.last_hits.iter().any(|h| h.2);
        app.last_hits.iter().filter(|h| (!modal || h.2) && h.0.is_positive() && h.0.width().is_finite()).collect()
    };
    if !hits.is_empty() && r.f() < 0.85 {
        let h = hits[r.below(hits.len())].0;
        return pos2(h.left() + h.width() * r.f() as f32, h.top() + h.height() * r.f() as f32);
    }
    pos2(size.x * r.f() as f32, size.y * r.f() as f32)
}
fn click_events(p: Pos2, button: egui::PointerButton, pressed: bool) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(p),
        egui::Event::PointerButton { pos: p, button, pressed, modifiers: Default::default() },
    ]
}
fn key(k: Key) -> Vec<egui::Event> {
    vec![
        egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() },
        egui::Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() },
    ]
}
/// Screen-level invariants that would show as a blank or broken screen.
fn ui_ok(app: &App) -> Result<(), String> {
    if app.screen == Screen::Game && app.g.is_none() {
        return Err("game screen without a game".into());
    }
    if app.puzzle.is_some() && app.screen != Screen::Game {
        return Err("a puzzle off the game screen".into());
    }
    if app.screen == Screen::Replay && app.viewer.is_none() {
        return Err("replay screen without a replay".into());
    }
    if app.screen == Screen::MetaUpdate && app.meta_view.is_none() {
        return Err("meta update screen without a proposal".into());
    }
    if app.library.iter().any(|d| d.meta.is_some_and(|k| k >= rb_engine::meta::entries().len())) {
        return Err("a meta deck past the meta".into());
    }
    if app.screen == Screen::TopUpdate && app.top_view.is_none() {
        return Err("top decks screen without a proposal".into());
    }
    if app.library.iter().any(|d| d.top.is_some_and(|k| k >= rb_engine::top::entries().len())) {
        return Err("a top deck past the top decks".into());
    }
    if matches!(app.screen, Screen::Setup | Screen::Sideboard) && app.mtch.is_none() {
        return Err("match screen without a match".into());
    }
    if app.screen == Screen::League && app.lg.view != league_ui::View::Hub && app.lg.run.is_none() {
        return Err("a league screen without a run".into());
    }
    if app.mtch.as_ref().is_some_and(|m| m.league.is_some())
        && app.lg.run.as_ref().is_none_or(|l| l.current.is_none())
        && matches!(app.screen, Screen::Setup)
    {
        return Err("a league match with no match in the run".into());
    }
    if app.overlay == Some(Btn::Chat) && app.mp.is_none() {
        return Err("chat open without a friend".into());
    }
    if app.slots.iter().any(|&s| s >= app.library.len()) || app.deck_sel >= app.library.len() {
        return Err(format!(
            "deck slot past the library: slots {:?} sel {} of {}",
            app.slots,
            app.deck_sel,
            app.library.len()
        ));
    }
    if let Some(m) = &app.mp {
        if m.my_deck >= app.library.len() {
            return Err("friend lobby deck past the library".into());
        }
    }
    if app.goldfish.is_some() && (app.mtch.is_some() || app.mp.is_some()) {
        return Err("a goldfish game inside a match".into());
    }
    if let (Some(_), Some(g), Screen::Game) = (&app.goldfish, &app.g, &app.screen) {
        if g.players[1].name != "Goldfish" {
            return Err("goldfish flag on a real game".into());
        }
    }
    if app.mp.is_some() && !matches!(app.screen, Screen::Mp | Screen::Setup | Screen::Sideboard | Screen::Game) {
        return Err(format!("with a friend on {:?}", app.screen));
    }
    // (an online table, hosted or joined, names every seat after its player)
    let online_table = app.table.as_ref().is_some_and(|t| t.net.is_some());
    if let (Some(g), Screen::Game) = (&app.g, &app.screen) {
        if app.mp.is_none() && !online_table && g.players[app.seat].name != "You" {
            return Err("your seat isn't you".into());
        }
    }
    Ok(())
}
/// Random play through the whole app: clicks (mostly on things that are clickable), drags,
/// right clicks, scrolling, keys, typing and pasting junk, at three window sizes, while the AI
/// plays its turns. Any panic, or a screen with nothing behind it, fails. QA_UI_STEPS widens it.
#[test]
fn random_input_never_breaks_the_app() {
    let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let file = std::env::temp_dir().join(format!("rb_decks_fuzz_{}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    std::env::set_var("RB_DECKS_FILE", &file);
    let steps: usize = std::env::var("QA_UI_STEPS").ok().and_then(|v| v.parse().ok()).unwrap_or(2500);
    let seeds: u64 = std::env::var("QA_UI_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(2);
    let start: u64 = std::env::var("QA_UI_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let junk = [
        "",
        " ",
        "RB1-",
        "RB1-!!!!",
        "3 Gust\n2 Jinx, Loose Cannon",
        "\u{0}\u{7}\u{1b}[31m",
        "ﾟ･✿ヾ╲(｡◕‿◕｡)╱✿･ﾟ",
        "Jinx",
        "x".repeat(5000).leak(),
        "OGN-001\nOGN-002",
        "{\"a\":1}",
    ];
    for seed in start..start + seeds {
        let mut r = QRng(seed * 31337 + 5);
        let ctx = egui::Context::default();
        let mut app = App::blank();
        // odd seeds: a full collection (a real Runes export) and a speed result for every deck
        if seed % 2 == 1 {
            let p = rb_engine::collection::parse(RUNES_EXPORT).unwrap();
            app.coll = Some(collection_ui::Coll { runes: false, owned: p.owned, when: 1 });
            let sp = goldfish_ui::Speed::of(&rb_engine::goldfish::speed_test(
                &DeckId::Jinx.list(),
                6,
                seed,
                ai::Level::Easy,
                1,
                &std::sync::atomic::AtomicBool::new(false),
                &std::sync::atomic::AtomicU32::new(0),
            ));
            for d in &app.library {
                if let Ok(l) = &d.playable {
                    app.speed.insert(goldfish_ui::key(l), sp.clone());
                }
            }
        }
        let sizes = [vec2(1480.0, 920.0), vec2(1280.0, 720.0), vec2(1024.0, 640.0)];
        let mut size = sizes[0];
        let mut t = 0.0;
        let mut log: Vec<String> = vec![];
        let mut seen: std::collections::BTreeMap<String, u32> = Default::default();
        for step in 0..steps {
            t += 0.25 + r.f() * 0.5;
            if r.f() < 0.01 {
                size = sizes[r.below(3)];
            }
            // every so often, jump somewhere random clicking rarely reaches
            if step % 300 == 150 {
                if let Some(g) = app.g.take() {
                    app.save_live(&g, t);
                }
                // (a jump skips the screens' own ways out: a friend session left hosting would follow it)
                if app.mp.is_some() {
                    app.mp_leave();
                }
                app.screen = Screen::Menu;
                ui_frame(&mut app, &ctx, size, t, vec![]);
                let which = r.below(20);
                log.push(format!("{step} jump to scene {which}"));
                let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match which {
                    0 => {
                        app.meta.on = false;
                        app.format = 0;
                        app.start(t)
                    }
                    1 => {
                        app.meta.on = false;
                        app.format = 1;
                        app.start(t)
                    }
                    2 => app.scene_assign(),
                    3 => app.scene_baron(true),
                    4 => app.scene_neeko(),
                    5 => {
                        app.meta.on = false;
                        app.scene_match("sideboard")
                    }
                    6 => {
                        app.meta.on = false;
                        app.scene_match("setup_bo3")
                    }
                    7 => {
                        let i = r.below(app.library.len());
                        app.start_goldfish(i, r.f() < 0.5, t)
                    }
                    9 => {
                        app.screen = Screen::Decks;
                        app.open_collection();
                        if let Some(b) = app.coll_box.as_mut() {
                            b.text = RUNES_EXPORT.to_string();
                        }
                    }
                    8 => {
                        app.screen = Screen::MetaUpdate;
                        app.meta_view = Some(meta_ui::MetaView {
                            pinned: true,
                            ..meta_ui::MetaView::build(&meta_ui::sample_lists(), 1)
                        });
                    }
                    10 => {
                        app.screen = Screen::TopUpdate;
                        app.top_view = Some(top_ui::sample());
                    }
                    12 => {
                        app.open_table(t);
                        if let Some(tb) = app.table.as_mut() {
                            let m = rb_engine::game::Mode::MULTI[r.below(3)];
                            let y = tb.seats[0].lib;
                            tb.set_mode(m, &app.library, y, r.below(1000) as u64);
                        }
                    }
                    13 => app.scene_table("table_ffa3"),
                    14 => app.scene_table("table_2v2"),
                    15 => app.scene_league(
                        ["league_new", "league_packs", "league_build", "league_hub", "league_prize", "league_over"]
                            [r.below(6)],
                    ),
                    16 => app.scene_league("league_setup"),
                    17 => app.open_puzzles(),
                    18 => {
                        let d = puzzle_ui::today() - r.below(6) as i64;
                        if let Some(p) = rb_engine::puzzle::daily(d) {
                            app.start_puzzle(p, Some(d), None, t)
                        }
                    }
                    19 => {
                        app.on_puzzle_btn(Btn::PzLevel(r.below(3) as u8), t);
                        app.on_puzzle_btn(Btn::PzEndless, t)
                    }
                    _ => app.scene_theory("theory_results"),
                }));
                if let Err(e) = res {
                    let msg = e
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_default();
                    panic!("seed {seed} step {step}: scene {which} panicked: {msg}");
                }
                app.last_change = 0.0;
            }
            let roll = r.f();
            let p = aim(&app, size, &mut r);
            let what = if roll < 0.62 {
                "click"
            } else if roll < 0.70 {
                "drag"
            } else if roll < 0.74 {
                "right"
            } else if roll < 0.80 {
                "scroll"
            } else if roll < 0.88 {
                "key"
            } else if roll < 0.93 {
                "type"
            } else if roll < 0.96 {
                "paste"
            } else {
                "wait"
            };
            log.push(format!("{step} {:?} {what} at {:.0},{:.0} hover {:?}", app.screen, p.x, p.y, app.cur_hover));
            if log.len() > 25 {
                log.remove(0);
            }
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match what {
                "click" => {
                    ui_frame(&mut app, &ctx, size, t, click_events(p, egui::PointerButton::Primary, true));
                    ui_frame(&mut app, &ctx, size, t + 0.05, click_events(p, egui::PointerButton::Primary, false));
                }
                "drag" => {
                    let q = aim(&app, size, &mut r);
                    ui_frame(&mut app, &ctx, size, t, click_events(p, egui::PointerButton::Primary, true));
                    ui_frame(
                        &mut app,
                        &ctx,
                        size,
                        t + 0.1,
                        vec![egui::Event::PointerMoved(pos2((p.x + q.x) / 2.0, (p.y + q.y) / 2.0))],
                    );
                    ui_frame(&mut app, &ctx, size, t + 0.2, vec![egui::Event::PointerMoved(q)]);
                    ui_frame(&mut app, &ctx, size, t + 0.3, click_events(q, egui::PointerButton::Primary, false));
                }
                "right" => {
                    ui_frame(&mut app, &ctx, size, t, click_events(p, egui::PointerButton::Secondary, true));
                    ui_frame(&mut app, &ctx, size, t + 0.05, click_events(p, egui::PointerButton::Secondary, false));
                }
                "scroll" => ui_frame(
                    &mut app,
                    &ctx,
                    size,
                    t,
                    vec![
                        egui::Event::PointerMoved(p),
                        egui::Event::MouseWheel {
                            unit: egui::MouseWheelUnit::Point,
                            delta: vec2(0.0, (r.f() as f32 - 0.5) * 2000.0),
                            modifiers: Default::default(),
                            phase: egui::TouchPhase::Move,
                            source: egui::MouseWheelSource::Wheel,
                        },
                    ],
                ),
                "key" => {
                    let k = [
                        Key::Escape,
                        Key::Space,
                        Key::Enter,
                        Key::ArrowLeft,
                        Key::ArrowRight,
                        Key::ArrowUp,
                        Key::ArrowDown,
                        Key::Home,
                        Key::End,
                        Key::PageUp,
                        Key::PageDown,
                        Key::Backspace,
                        Key::Tab,
                    ][r.below(13)];
                    ui_frame(&mut app, &ctx, size, t, key(k));
                }
                "type" => ui_frame(
                    &mut app,
                    &ctx,
                    size,
                    t,
                    vec![egui::Event::Text(junk[r.below(junk.len())].chars().take(300).collect())],
                ),
                "paste" => {
                    ui_frame(&mut app, &ctx, size, t, vec![egui::Event::Paste(junk[r.below(junk.len())].to_string())])
                }
                _ => {
                    for k in 0..4 {
                        ui_frame(&mut app, &ctx, size, t + k as f64 * 0.3, vec![]);
                    }
                    t += 1.2;
                }
            }));
            if let Err(e) = res {
                let msg = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                panic!("seed {seed} step {step}: panic: {msg}\nlast actions:\n{}", log.join("\n"));
            }
            if let Err(e) = ui_ok(&app) {
                panic!(
                    "seed {seed} step {step}: {e} (mtch {} mp {} screen {:?})\nlast actions:\n{}",
                    app.mtch.is_some(),
                    app.mp.is_some(),
                    app.screen,
                    log.join("\n")
                );
            }
            let k = format!(
                "{:?}{}{}{}",
                app.screen,
                match (app.overlay, app.import.is_some()) {
                    (Some(o), _) => format!("+{o:?}"),
                    (_, true) => "+import".into(),
                    _ => String::new(),
                },
                if app.coll_box.is_some() { "+collection" } else { "" },
                if app.goldfish.is_some() && app.screen == Screen::Game {
                    "(goldfish)"
                } else if app.speed_job.is_some() {
                    "(speed test)"
                } else {
                    ""
                }
            );
            *seen.entry(k).or_insert(0) += 1;
            // keep it moving: a stuck background job or a finished game shouldn't park the run
            if app.thinking.is_some() {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }
        if let Some(sh) = app.theory.as_ref().and_then(|t| t.job.as_ref()) {
            sh.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if let Some(j) = &app.speed_job {
            j.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        // an approved meta update is global: put the bundled one back for the other tests
        rb_engine::meta::uninstall();
        let _ = std::fs::remove_file(meta_ui::path());
        rb_engine::top::uninstall();
        let _ = std::fs::remove_file(top_ui::path());
        eprintln!("seed {seed}: {steps} steps, ended on {:?}; visited {:?}", app.screen, seen);
    }
}

/// Every screen at every size, checked for tap targets that overlap, are too small for a finger,
/// or sit outside the screen. `cargo test --release -p riftbound --lib -- --ignored layout_audit --nocapture`
/// prints what it finds (AUDIT_ALL=1 lists every screen, not just the ones with findings).
#[test]
#[ignore]
fn layout_audit() {
    let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let file = std::env::temp_dir().join(format!("rb_decks_audit_{}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    std::env::set_var("RB_DECKS_FILE", &file);
    // (name, size, insets l r t b, phone)
    let sizes: [(&str, egui::Vec2, [f32; 4], bool); 10] = [
        ("1480x920", vec2(1480.0, 920.0), [0.0; 4], false),
        ("1280x720", vec2(1280.0, 720.0), [0.0; 4], false),
        ("1120x740", vec2(1120.0, 740.0), [0.0; 4], false),
        ("1024x640", vec2(1024.0, 640.0), [0.0; 4], false),
        ("393x852", vec2(393.0, 852.0), [0.0, 0.0, 59.0, 34.0], true),
        ("852x393", vec2(852.0, 393.0), [59.0, 59.0, 0.0, 21.0], true),
        ("375x667", vec2(375.0, 667.0), [0.0, 0.0, 20.0, 0.0], true),
        ("667x375", vec2(667.0, 375.0), [0.0; 4], true),
        ("440x956", vec2(440.0, 956.0), [0.0, 0.0, 62.0, 34.0], true),
        ("956x440", vec2(956.0, 440.0), [62.0, 62.0, 0.0, 21.0], true),
    ];
    type Scene = fn(&mut App);
    let scenes: Vec<(&str, Scene)> = vec![
        ("menu", |a| {
            a.screen = Screen::Menu;
        }),
        ("puzzles", |a| a.open_puzzles()),
        ("puzzle", |a| {
            let t = puzzle_ui::today();
            if let Some(p) = rb_engine::puzzle::daily(t) {
                a.start_puzzle(p, Some(t), None, 0.0);
            }
        }),
        ("puzzle_solved", |a| {
            let t = puzzle_ui::today();
            if let Some(p) = rb_engine::puzzle::daily(t) {
                a.start_puzzle(p, Some(t), None, 0.0);
                let sol = p.solution.clone();
                if let Some(g) = a.g.as_mut() {
                    for i in &sol {
                        let _ = rb_engine::puzzle::apply(g, i);
                    }
                }
            }
        }),
        ("decks", |a| {
            a.screen = Screen::Decks;
        }),
        ("deck_open", |a| {
            a.screen = Screen::Decks;
            a.ph.deck_open = true;
        }),
        ("import", |a| {
            a.screen = Screen::Decks;
            a.import = Some(ImportBox {
                text: "3 Gust\n2 Jinx, Loose Cannon".into(),
                name: String::new(),
                parsed_for: String::new(),
                result: None,
            });
        }),
        ("collection", |a| {
            a.screen = Screen::Decks;
            a.open_collection();
            if let Some(b) = a.coll_box.as_mut() {
                b.text = RUNES_EXPORT.to_string();
            }
        }),
        ("builder", |a| {
            let i = a.library.iter().position(|d| d.meta.is_some()).unwrap_or(0);
            a.open_builder(Some(i));
        }),
        ("builder_tab1", |a| {
            let i = a.library.iter().position(|d| d.meta.is_some()).unwrap_or(0);
            a.open_builder(Some(i));
            a.ph.sub = 1;
        }),
        ("builder_tab2", |a| {
            let i = a.library.iter().position(|d| d.meta.is_some()).unwrap_or(0);
            a.open_builder(Some(i));
            a.ph.sub = 2;
        }),
        ("league_new", |a| a.scene_league("league_new")),
        ("league_hub", |a| a.scene_league("league_hub")),
        ("league_build", |a| a.scene_league("league_build")),
        ("league_prize", |a| a.scene_league("league_prize")),
        ("league_over", |a| a.scene_league("league_over")),
        ("league_pack", |a| a.scene_league("league_pack")),
        ("league_pack_done", |a| a.scene_league("league_pack_done")),
        ("league_setup", |a| a.scene_league("league_setup")),
        ("theory_legends", |a| a.scene_theory("theory_legends")),
        ("theory_cards", |a| a.scene_theory("theory_cards")),
        ("theory_start", |a| a.scene_theory("theory_start")),
        ("replays", |a| a.open_replays()),
        ("stats", |a| a.open_stats()),
        ("upgrade", |a| a.scene_upgrade("upgrade")),
        ("train_run", |a| a.scene_train("train_run")),
        ("upgrade_done", |a| a.scene_upgrade("upgrade_done")),
        ("friend", |a| a.open_mp()),
        ("table", |a| a.scene_table("table")),
        ("table_duo", |a| a.scene_table("table_duo")),
        ("table_ffa3", |a| a.scene_table("table_ffa3")),
        ("table_2v2", |a| a.scene_table("table_2v2")),
        ("setup", |a| {
            a.meta.on = false;
            a.scene_match("setup");
        }),
        ("setup_bo3", |a| {
            a.meta.on = false;
            a.scene_match("setup_bo3");
        }),
        ("sideboard", |a| {
            a.meta.on = false;
            a.scene_match("sideboard");
        }),
        ("meta_update", |a| {
            a.screen = Screen::MetaUpdate;
            a.meta_view =
                Some(meta_ui::MetaView { pinned: true, ..meta_ui::MetaView::build(&meta_ui::sample_lists(), 1) });
        }),
        ("top_update", |a| {
            a.screen = Screen::TopUpdate;
            a.top_view = Some(top_ui::sample());
        }),
        ("game", |a| {
            a.meta.on = false;
            a.format = 0;
            a.start(0.0);
        }),
        ("assign", |a| a.scene_assign()),
        ("baron", |a| a.scene_baron(false)),
        ("pick", |a| a.scene_baron(true)),
        ("neeko", |a| a.scene_neeko()),
        ("prompt_board", |a| a.scene_prompt("prompt_board")),
        ("prompt_mulligan", |a| a.scene_prompt("prompt_mulligan")),
        ("prompt_unit", |a| a.scene_prompt("prompt_unit")),
        ("log", |a| {
            a.scene_assign();
            if let Some(g) = a.g.as_mut() {
                g.pending = None;
            }
            a.overlay = Some(Btn::Log);
        }),
        ("rules", |a| {
            a.scene_assign();
            if let Some(g) = a.g.as_mut() {
                g.pending = None;
            }
            a.overlay = Some(Btn::Help);
        }),
        ("over", |a| {
            a.scene_assign();
            if let Some(g) = a.g.as_mut() {
                g.pending = None;
                g.winner = Some(0);
                g.win_reason = "Reached 8 points".into();
            }
        }),
        ("drawer", |a| {
            a.scene_assign();
            if let Some(g) = a.g.as_mut() {
                g.pending = None;
            }
            a.ph.drawer = true;
        }),
        ("goldfish", |a| a.start_goldfish(0, true, 0.0)),
        ("more_sheet", |a| {
            a.screen = Screen::Menu;
            a.ph.more = true;
        }),
        ("home_sheet", |a| {
            a.screen = Screen::Menu;
            a.ph.sheet = 4;
        }),
        ("board", |a| a.scene_board()),
    ];
    let all = std::env::var("AUDIT_ALL").is_ok();
    let only = std::env::var("AUDIT_ONLY").ok();
    let mut found = 0;
    for (sname, scene) in &scenes {
        if only.as_deref().is_some_and(|o| !sname.contains(o)) {
            continue;
        }
        for (zname, size, m, phone_size) in &sizes {
            let ctx = egui::Context::default();
            let mut app = App::blank();
            phone::set_touch(*phone_size);
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| scene(&mut app)));
            if res.is_err() {
                println!("{sname} @ {zname}: the scene panicked");
                found += 1;
                continue;
            }
            let frame = |app: &mut App, t: f64| {
                let mut f = eframe::Frame::_new_kittest();
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, *size)),
                    time: Some(t),
                    safe_area_insets: Some(egui::SafeAreaInsets(egui::epaint::MarginF32 {
                        left: m[0],
                        right: m[1],
                        top: m[2],
                        bottom: m[3],
                    })),
                    ..Default::default()
                };
                let _ = ctx.run_ui(input, |ui| eframe::App::ui(app, ui, &mut f));
            };
            for k in 0..4 {
                frame(&mut app, 0.5 + k as f64 * 0.4);
            }
            let win = Rect::from_min_size(Pos2::ZERO, *size);
            let safe = Rect::from_min_max(pos2(m[0], m[2]), pos2(size.x - m[1], size.y - m[3]));
            let modal = app.last_hits.iter().any(|h| h.2);
            let hits: Vec<(Rect, Hit)> = app
                .last_hits
                .iter()
                .filter(|h| (!modal || h.2) && h.0.is_positive() && h.0.width().is_finite())
                .map(|h| (h.0, h.1))
                .collect();
            let mut notes: Vec<String> = vec![];
            for (i, (r, h)) in hits.iter().enumerate() {
                let Hit::Btn(b) = h else { continue };
                if *phone_size && (r.height() < 30.0 || r.width() < 30.0) {
                    notes.push(format!(
                        "small {:?} {:.0}x{:.0} at {:.0},{:.0}",
                        b,
                        r.width(),
                        r.height(),
                        r.min.x,
                        r.min.y
                    ));
                }
                let bound = if *phone_size { safe } else { win };
                if !bound.expand(2.0).contains_rect(*r) {
                    notes.push(format!("outside {:?} at {:?}", b, r));
                }
                for (r2, h2) in hits.iter().skip(i + 1) {
                    let Hit::Btn(b2) = h2 else { continue };
                    if b == b2 {
                        continue;
                    }
                    let x = r.intersect(*r2);
                    if x.is_positive() && x.area() > 0.2 * r.area().min(r2.area()) {
                        notes.push(format!("overlap {:?} {:?} / {:?} {:?}", b, r, b2, r2));
                    }
                }
            }
            let _ = &app.screen;
            notes.sort();
            notes.dedup();
            if !notes.is_empty() || all {
                println!(
                    "{sname} @ {zname} ({:?}, {} hits){}",
                    app.screen,
                    hits.len(),
                    if notes.is_empty() { " ok" } else { ":" }
                );
            }
            for n in notes.iter().take(12) {
                println!("    {n}");
                found += 1;
            }
            if notes.len() > 12 {
                println!("    ... {} more", notes.len() - 12);
                found += notes.len() - 12;
            }
            if let Some(sh) = app.theory.as_ref().and_then(|t| t.job.as_ref()) {
                sh.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
    }
    rb_engine::meta::uninstall();
    let _ = std::fs::remove_file(meta_ui::path());
    rb_engine::top::uninstall();
    let _ = std::fs::remove_file(top_ui::path());
    println!("layout audit: {found} findings");
}

/// A section's page on a phone (no dialog open) holds back none of its own taps or the tab bar's:
/// nothing on it may register as a dialog control.
#[test]
fn phone_pages_never_block_the_tab_bar() {
    let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let file = std::env::temp_dir().join(format!("rb_decks_pages_{}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    std::env::set_var("RB_DECKS_FILE", &file);
    type Scene = fn(&mut App);
    let pages: Vec<(&str, Scene)> = vec![
        ("menu", |a| {
            a.screen = Screen::Menu;
        }),
        ("puzzles", |a| a.open_puzzles()),
        ("decks", |a| {
            a.screen = Screen::Decks;
        }),
        ("league", |a| a.scene_league("league_new")),
        ("theory", |a| a.scene_theory("theory_legends")),
        ("replays", |a| a.open_replays()),
        ("stats", |a| a.open_stats()),
        ("upgrade", |a| a.scene_upgrade("upgrade_all")),
        ("friend", |a| a.open_mp()),
    ];
    for (size, m) in [(vec2(393.0, 852.0), [0.0, 0.0, 59.0, 34.0]), (vec2(852.0, 393.0), [59.0, 59.0, 0.0, 21.0])] {
        for (name, scene) in &pages {
            let ctx = egui::Context::default();
            let mut app = App::blank();
            phone::set_touch(true);
            scene(&mut app);
            for k in 0..3 {
                let mut f = eframe::Frame::_new_kittest();
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    time: Some(0.5 + k as f64 * 0.4),
                    safe_area_insets: Some(egui::SafeAreaInsets(egui::epaint::MarginF32 {
                        left: m[0],
                        right: m[1],
                        top: m[2],
                        bottom: m[3],
                    })),
                    ..Default::default()
                };
                let _ = ctx.run_ui(input, |ui| eframe::App::ui(&mut app, ui, &mut f));
            }
            let modal: Vec<_> = app.last_hits.iter().filter(|h| h.2).map(|h| h.1).collect();
            assert!(modal.is_empty(), "{name} at {size:?}: {modal:?} would hold back the page's taps");
            assert!(
                app.last_hits.iter().any(|h| matches!(h.1, Hit::Btn(Btn::Nav(_)))),
                "{name} at {size:?}: no tab bar"
            );
        }
    }
    phone::set_touch(false);
    let _ = std::fs::remove_file(&file);
}

/// The phone layouts under fingers: taps, holds, swipes and turning the phone, at iPhone sizes
/// upright and sideways with the notch and home bar insets, on every screen the jumps reach.
#[test]
fn random_touch_on_a_phone_never_breaks() {
    let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let file = std::env::temp_dir().join(format!("rb_decks_fuzz_ph_{}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    std::env::set_var("RB_DECKS_FILE", &file);
    let steps: usize = std::env::var("QA_UI_STEPS").ok().and_then(|v| v.parse().ok()).unwrap_or(2500);
    let seeds: u64 = std::env::var("QA_UI_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(2);
    let start: u64 = std::env::var("QA_UI_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    // (size, insets: left, right, top, bottom)
    let sizes = [
        (vec2(393.0, 852.0), [0.0, 0.0, 59.0, 34.0]),
        (vec2(852.0, 393.0), [59.0, 59.0, 0.0, 21.0]),
        (vec2(375.0, 667.0), [0.0, 0.0, 20.0, 0.0]),
        (vec2(667.0, 375.0), [0.0, 0.0, 0.0, 0.0]),
        (vec2(440.0, 956.0), [0.0, 0.0, 62.0, 34.0]),
        (vec2(956.0, 440.0), [62.0, 62.0, 0.0, 21.0]),
    ];
    let frame = |app: &mut App, ctx: &egui::Context, k: usize, t: f64, events: Vec<egui::Event>| {
        let (size, m) = sizes[k];
        let mut f = eframe::Frame::_new_kittest();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(t),
            events,
            safe_area_insets: Some(egui::SafeAreaInsets(egui::epaint::MarginF32 {
                left: m[0],
                right: m[1],
                top: m[2],
                bottom: m[3],
            })),
            ..Default::default()
        };
        let _ = ctx.run_ui(input, |ui| eframe::App::ui(app, ui, &mut f));
    };
    let touch = |p: Pos2, phase: egui::TouchPhase| -> Vec<egui::Event> {
        let mut v = vec![egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(0),
            phase,
            pos: p,
            force: None,
        }];
        match phase {
            egui::TouchPhase::Start => {
                v.push(egui::Event::PointerMoved(p));
                v.push(egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                });
            }
            egui::TouchPhase::Move => v.push(egui::Event::PointerMoved(p)),
            _ => {
                v.push(egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                });
                v.push(egui::Event::PointerGone);
            }
        }
        v
    };
    let junk =
        ["", "RB1-", "3 Gust\n2 Jinx, Loose Cannon", "ﾟ･✿ヾ╲(｡◕‿◕｡)╱✿･ﾟ", "x".repeat(3000).leak(), "OGN-001\nOGN-002"];
    for seed in start..start + seeds {
        let mut r = QRng(seed * 7919 + 3);
        let ctx = egui::Context::default();
        let mut app = App::blank();
        phone::set_touch(true);
        let mut k = r.below(sizes.len());
        let mut t = 0.0;
        let mut log: Vec<String> = vec![];
        let mut on_mp = 0;
        let mut seen: std::collections::BTreeMap<String, u32> = Default::default();
        for step in 0..steps {
            t += 0.25 + r.f() * 0.5;
            // a friend session waiting for someone who never comes: leave after a while
            on_mp = if app.screen == Screen::Mp { on_mp + 1 } else { 0 };
            if on_mp > 40 {
                app.mp_leave();
                app.screen = Screen::Menu;
                on_mp = 0;
            }
            if step % 150 == 75 {
                if let Some(g) = app.g.take() {
                    app.save_live(&g, t);
                }
                if app.mp.is_some() {
                    app.mp_leave();
                }
                app.screen = Screen::Menu;
                frame(&mut app, &ctx, k, t, vec![]);
                let which = r.below(18);
                log.push(format!("{step} jump to scene {which}"));
                let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match which {
                    0 => {
                        app.meta.on = false;
                        app.format = 0;
                        app.start(t)
                    }
                    1 => app.scene_assign(),
                    2 => {
                        app.meta.on = false;
                        app.scene_match("sideboard")
                    }
                    3 => {
                        app.meta.on = false;
                        app.scene_match("setup_bo3")
                    }
                    4 => {
                        let i = r.below(app.library.len());
                        app.start_goldfish(i, r.f() < 0.5, t)
                    }
                    5 => {
                        app.screen = Screen::Decks;
                        app.open_collection();
                        if let Some(b) = app.coll_box.as_mut() {
                            b.text = RUNES_EXPORT.to_string();
                        }
                    }
                    6 => {
                        app.screen = Screen::MetaUpdate;
                        app.meta_view = Some(meta_ui::MetaView {
                            pinned: true,
                            ..meta_ui::MetaView::build(&meta_ui::sample_lists(), 1)
                        });
                    }
                    7 => {
                        app.screen = Screen::TopUpdate;
                        app.top_view = Some(top_ui::sample());
                    }
                    8 => app.scene_table(["table_ffa3", "table_2v2", "table_ffa4"][r.below(3)]),
                    9 => app.scene_league(
                        ["league_new", "league_packs", "league_build", "league_hub", "league_prize", "league_over"]
                            [r.below(6)],
                    ),
                    10 => {
                        let i = r.below(app.library.len());
                        app.open_builder(Some(i));
                    }
                    11 => {
                        app.screen = Screen::Decks;
                        app.import = Some(ImportBox {
                            text: junk[r.below(junk.len())].to_string(),
                            name: String::new(),
                            parsed_for: String::new(),
                            result: None,
                        });
                    }
                    12 => app.scene_theory(["theory_legends", "theory_cards", "theory_start"][r.below(3)]),
                    13 => {
                        app.open_mp();
                    }
                    15 => app.open_puzzles(),
                    16 => {
                        let d = puzzle_ui::today() - r.below(6) as i64;
                        if let Some(p) = rb_engine::puzzle::daily(d) {
                            app.start_puzzle(p, Some(d), None, t)
                        }
                    }
                    17 => {
                        app.on_puzzle_btn(Btn::PzLevel(r.below(3) as u8), t);
                        app.on_puzzle_btn(Btn::PzEndless, t)
                    }
                    _ => app.scene_theory("theory_results"),
                }));
                if let Err(e) = res {
                    let msg = e
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_default();
                    panic!("seed {seed} step {step}: scene {which} panicked: {msg}");
                }
                app.last_change = 0.0;
            }
            let roll = r.f();
            let size = sizes[k].0;
            let p = aim(&app, size, &mut r);
            let what = if roll < 0.60 {
                "tap"
            } else if roll < 0.70 {
                "hold"
            } else if roll < 0.82 {
                "swipe"
            } else if roll < 0.85 {
                "turn"
            } else if roll < 0.88 {
                "type"
            } else if roll < 0.92 {
                "paste"
            } else {
                "wait"
            };
            log.push(format!(
                "{step} {:?} {:?} {what} at {:.0},{:.0} hover {:?}",
                app.screen, app.form, p.x, p.y, app.cur_hover
            ));
            if log.len() > 25 {
                log.remove(0);
            }
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match what {
                "tap" => {
                    frame(&mut app, &ctx, k, t, touch(p, egui::TouchPhase::Start));
                    frame(&mut app, &ctx, k, t + 0.08, touch(p, egui::TouchPhase::End));
                }
                "hold" => {
                    frame(&mut app, &ctx, k, t, touch(p, egui::TouchPhase::Start));
                    for j in 1..4 {
                        frame(&mut app, &ctx, k, t + j as f64 * 0.25, vec![]);
                    }
                    frame(&mut app, &ctx, k, t + 1.0, touch(p, egui::TouchPhase::End));
                }
                "swipe" => {
                    let d = vec2((r.f() as f32 - 0.5) * 300.0, (r.f() as f32 - 0.5) * 900.0);
                    frame(&mut app, &ctx, k, t, touch(p, egui::TouchPhase::Start));
                    for j in 1..=5 {
                        frame(
                            &mut app,
                            &ctx,
                            k,
                            t + j as f64 * 0.03,
                            touch(p + d * (j as f32 / 5.0), egui::TouchPhase::Move),
                        );
                    }
                    frame(&mut app, &ctx, k, t + 0.2, touch(p + d, egui::TouchPhase::End));
                    for j in 0..3 {
                        frame(&mut app, &ctx, k, t + 0.25 + j as f64 * 0.05, vec![]);
                    }
                }
                "turn" => {
                    k = (k + 1 + r.below(sizes.len() - 1)) % sizes.len();
                    frame(&mut app, &ctx, k, t, vec![]);
                }
                "type" => frame(
                    &mut app,
                    &ctx,
                    k,
                    t,
                    vec![egui::Event::Text(junk[r.below(junk.len())].chars().take(300).collect())],
                ),
                "paste" => {
                    std::env::set_var("RB_FAKE_CLIPBOARD", junk[r.below(junk.len())]);
                    frame(&mut app, &ctx, k, t, vec![]);
                }
                _ => {
                    for j in 0..4 {
                        frame(&mut app, &ctx, k, t + j as f64 * 0.3, vec![]);
                    }
                    t += 1.2;
                }
            }));
            if let Err(e) = res {
                let msg = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                panic!("seed {seed} step {step}: panic: {msg}\nlast actions:\n{}", log.join("\n"));
            }
            if let Err(e) = ui_ok(&app) {
                panic!("seed {seed} step {step}: {e} (screen {:?})\nlast actions:\n{}", app.screen, log.join("\n"));
            }
            if !app.form.phone() {
                panic!("seed {seed} step {step}: a phone-sized window drew the desktop layout");
            }
            // every tap target on a phone screen stays inside the window
            let win = Rect::from_min_size(Pos2::ZERO, sizes[k].0);
            if let Some(h) =
                app.last_hits.iter().find(|h| h.0.is_positive() && h.0.width().is_finite() && !h.0.intersects(win))
            {
                panic!("seed {seed} step {step}: {:?} on {:?} is off screen at {:?}", h.1, app.screen, h.0);
            }
            let key = format!(
                "{:?}/{:?}{}",
                app.screen,
                app.form,
                match app.overlay {
                    Some(o) => format!("+{o:?}"),
                    None => String::new(),
                }
            );
            *seen.entry(key).or_insert(0) += 1;
            if app.thinking.is_some() {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }
        if let Some(sh) = app.theory.as_ref().and_then(|t| t.job.as_ref()) {
            sh.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if let Some(j) = &app.speed_job {
            j.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        rb_engine::meta::uninstall();
        let _ = std::fs::remove_file(meta_ui::path());
        rb_engine::top::uninstall();
        let _ = std::fs::remove_file(top_ui::path());
        eprintln!("seed {seed}: {steps} steps, ended on {:?}; visited {:?}", app.screen, seen);
    }
    std::env::remove_var("RB_FAKE_CLIPBOARD");
}

/// The same random input on two apps playing each other over the simulated network (drops
/// included), mixed with real moves so games get somewhere: Concede, Leave, chat, sideboarding,
/// Back to lobby and the rest get hit at every stage. If someone leaves, a new pair starts.
#[test]
fn random_input_with_a_friend_never_breaks() {
    let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let file = std::env::temp_dir().join(format!("rb_decks_fuzz2_{}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    std::env::set_var("RB_DECKS_FILE", &file);
    let steps: usize = std::env::var("QA_UI_STEPS").ok().and_then(|v| v.parse().ok()).unwrap_or(2500);
    let seeds: u64 = std::env::var("QA_UI_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(2);
    let start: u64 = std::env::var("QA_UI_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let size = vec2(1480.0, 920.0);
    for seed in start..start + seeds {
        let mut r = QRng(seed * 7717 + 3);
        mp_ui::TEST_SEEDS.with(|c| c.set(seed * 31 + 7));
        let fresh = || {
            let (la, lb, net) = crate::link::Link::sim(["Host", "Guest"]);
            let (mut a, mut b) = (App::blank(), App::blank());
            a.mp_with(la, true);
            b.mp_with(lb, false);
            a.open_mp();
            b.open_mp();
            (a, b, net)
        };
        let (mut a, mut b, mut net) = fresh();
        let (ca, cb) = (egui::Context::default(), egui::Context::default());
        let (mut t, mut tick) = (0.0, 0u64);
        let mut log: Vec<String> = vec![];
        let mut seen: std::collections::BTreeMap<String, u32> = Default::default();
        let mut gone = 0;
        for step in 0..steps {
            t += 0.3;
            tick += 1;
            net.step(tick, || r.next() % 3);
            if net.up && r.f() < 0.004 {
                net.cut();
            } else if !net.up && r.f() < 0.05 {
                net.restore();
            }
            let side = r.below(2);
            let roll = r.f();
            let xr = if side == 0 { &a } else { &b };
            let p = aim(xr, size, &mut r);
            let what = if roll < 0.35 {
                "move"
            } else if roll < 0.85 {
                "click"
            } else if roll < 0.9 {
                "key"
            } else if roll < 0.95 {
                "type"
            } else {
                "wait"
            };
            log.push(format!("{step} seat {side} {:?} {what} hover {:?}", xr.screen, xr.cur_hover));
            let (k1, k2) = (r.below(4), r.below(4));
            if log.len() > 25 {
                log.remove(0);
            }
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let ((x, ctx), (y, cy)) =
                    if side == 0 { ((&mut a, &ca), (&mut b, &cb)) } else { ((&mut b, &cb), (&mut a, &ca)) };
                match what {
                    "move" => {
                        friend_frame(x, t);
                        ui_frame(x, ctx, size, t, vec![]);
                    }
                    "click" => {
                        ui_frame(x, ctx, size, t, click_events(p, egui::PointerButton::Primary, true));
                        ui_frame(x, ctx, size, t + 0.05, click_events(p, egui::PointerButton::Primary, false));
                    }
                    "key" => {
                        let k = [Key::Escape, Key::Space, Key::Enter, Key::Backspace][k1];
                        ui_frame(x, ctx, size, t, key(k));
                    }
                    "type" => ui_frame(
                        x,
                        ctx,
                        size,
                        t,
                        vec![egui::Event::Text(["gg", "", "\u{7}", "x".repeat(400).as_str()][k2].to_string())],
                    ),
                    _ => ui_frame(x, ctx, size, t, vec![]),
                }
                // the other app keeps drawing and hearing the network too
                ui_frame(y, cy, size, t + 0.1, vec![]);
            }));
            if let Err(e) = res {
                let msg = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                panic!("seed {seed} step {step}: panic: {msg}\nlast actions:\n{}", log.join("\n"));
            }
            for (k, x) in [&a, &b].into_iter().enumerate() {
                if let Err(e) = ui_ok(x) {
                    panic!("seed {seed} step {step}: seat {k}: {e}\nlast actions:\n{}", log.join("\n"));
                }
                *seen
                    .entry(format!("{k}:{:?}{}", x.screen, if x.overlay == Some(Btn::Chat) { "+chat" } else { "" }))
                    .or_insert(0) += 1;
            }
            // someone left: start a new pair after a while
            if a.mp.is_none() || b.mp.is_none() {
                gone += 1;
                if gone > 40 {
                    let n = fresh();
                    a = n.0;
                    b = n.1;
                    net = n.2;
                    gone = 0;
                }
            }
        }
        eprintln!("seed {seed}: {steps} steps; visited {seen:?}");
    }
}

// ------------------------------------------------------------------ playing a friend
/// One frame of one player: the network, the match, and in a game the AI picking this seat's move.
fn friend_frame(app: &mut App, now: f64) {
    app.poll_mp(now);
    app.poll_match();
    app.poll_live(now);
    if app.screen != Screen::Game {
        return;
    }
    let Some(mut g) = app.g.take() else { return };
    let (you, _) = app.seats();
    // a player who left the friend can be in a goldfish game: nothing to drive here
    let Some(mp) = app.mp.as_ref() else {
        app.g = Some(g);
        return;
    };
    if g.winner.is_none() && mp.connected && !mp.awaiting {
        if let Some(i) = mp_ui::auto_input(&g, you) {
            if app.submit(&mut g, i).is_ok() {
                app.changed(&mut g, now);
            }
        }
    }
    app.g = Some(g);
}
fn run_until(a: &mut App, b: &mut App, now: &mut f64, what: &str, done: impl Fn(&App, &App) -> bool) {
    let t0 = std::time::Instant::now();
    while !done(a, b) {
        *now += 0.05;
        friend_frame(a, *now);
        friend_frame(b, *now);
        std::thread::sleep(std::time::Duration::from_micros(30));
        if t0.elapsed().as_secs() > 25 {
            let st = |x: &App| {
                format!(
                    "{:?} turn {:?} inputs {:?} winner {:?}",
                    x.screen,
                    x.g.as_ref().map(|g| g.turn_num),
                    x.g.as_ref().map(|g| g.rec.inputs().len()),
                    x.g.as_ref().and_then(|g| g.winner)
                )
            };
            panic!("timed out waiting for {what}: host {} · guest {}", st(a), st(b));
        }
    }
}
fn in_game(x: &App) -> bool {
    x.screen == Screen::Game && x.g.is_some()
}
fn over(x: &App) -> bool {
    in_game(x) && x.g.as_ref().unwrap().winner.is_some()
}
fn moves(x: &App) -> usize {
    x.g.as_ref().map_or(0, |g| g.rec.inputs().len())
}
/// Both copies of the finished game agree move for move and on the position.
fn same_game(a: &App, b: &App) {
    let (ga, gb) = (a.g.as_ref().unwrap(), b.g.as_ref().unwrap());
    assert_eq!(ga.winner, gb.winner);
    assert_eq!(ga.rec.inputs().len(), gb.rec.inputs().len());
    assert!(
        ga.rec.inputs().iter().zip(gb.rec.inputs()).all(|(x, y)| format!("{x:?}") == format!("{y:?}")),
        "the same moves in the same order"
    );
    assert_eq!(ga.state_hash(), gb.state_hash(), "the same position");
}
fn pick_and_ready(x: &mut App, ctx: &egui::Context, now: f64) {
    x.on_menu_btn(Btn::BfRandom, ctx, now);
    x.on_menu_btn(Btn::SetupStart, ctx, now);
}
fn deck_eq(x: &rb_engine::decks::Deck, y: &rb_engine::decks::Deck) -> bool {
    let s = |v: &Vec<(usize, u32)>| {
        let mut v = v.clone();
        v.sort();
        v
    };
    s(&x.main) == s(&y.main)
        && s(&x.side) == s(&y.side)
        && x.legend == y.legend
        && x.champion == y.champion
        && x.bfs == y.bfs
        && s(&x.runes) == s(&y.runes)
}

struct QRng(u64);
impl QRng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn f(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}
/// One player on the lobby and match screens, clicking at a random pace. Returns true when it
/// just went back to the lobby after a finished match.
fn chaos_ui(x: &mut App, ctx: &egui::Context, now: f64, r: &mut QRng) -> bool {
    let Some(mp) = x.mp.as_ref() else { return false };
    if !mp.connected || r.f() > 0.12 {
        return false;
    }
    let (host, ready, sent) = (mp.host, mp.my_ready, mp.sent_for);
    let (you, foe) = x.seats();
    match x.screen {
        Screen::Mp if x.mtch.is_none() && !ready => {
            if r.f() < 0.3 {
                let ok: Vec<usize> = (0..x.library.len()).filter(|&i| x.library[i].playable.is_ok()).collect();
                x.mp.as_mut().unwrap().my_deck = ok[r.below(ok.len())];
                x.on_mp_btn(Btn::MpDeck(0), now);
            }
            if host {
                x.on_mp_btn(Btn::MpFormat(r.below(2) as u8), now);
            }
            x.on_mp_btn(Btn::MpReady, now);
        }
        Screen::Setup => {
            let m = x.mtch.as_ref().unwrap();
            if sent == Some(m.game_no) {
                return false;
            }
            if m.bo3 && m.results.last().is_some_and(|l| l.0 == foe) {
                x.on_menu_btn(Btn::GoFirst(r.below(2) as u8), ctx, now);
            }
            x.on_menu_btn(Btn::BfRandom, ctx, now);
            x.on_menu_btn(Btn::SetupStart, ctx, now);
        }
        Screen::Sideboard => {
            let d = x.mtch.as_ref().unwrap().decks[you].clone();
            for _ in 0..r.below(3) {
                let (o, i) = (d.main[r.below(d.main.len())].0, d.side[r.below(d.side.len())].0);
                x.on_menu_btn(Btn::SideCard(0, o), ctx, now);
                x.on_menu_btn(Btn::SideCard(1, i), ctx, now);
            }
            x.on_menu_btn(Btn::SideDone, ctx, now);
        }
        Screen::Game if over(x) => {
            let m = x.mtch.as_ref().unwrap();
            if m.bo3 && !m.decided() {
                x.on_btn_for_test(Btn::NextGame, now);
            } else {
                x.on_btn_for_test(Btn::MpLobby, now);
                return true;
            }
        }
        _ => {}
    }
    false
}
fn mp_state(x: &App) -> String {
    let mp = x.mp.as_ref().unwrap();
    format!("{:?} game {:?} moves {} winner {:?} wins {:?} | conn {} await {} ready {}/{} sent {:?} side {:?} their_pick {:?} their_first {:?} their_side {:?} resyncs {} pending {:?}",
        x.screen, x.mtch.as_ref().map(|m| m.game_no), moves(x), x.g.as_ref().and_then(|g| g.winner), x.mtch.as_ref().map(|m| m.wins),
        mp.connected, mp.awaiting, mp.my_ready, mp.their_ready, mp.sent_for, mp.side_sent_for, mp.their_pick.as_ref().map(|p| p.0), mp.their_first, mp.their_side.as_ref().map(|p| p.0), mp.resyncs,
        x.g.as_ref().and_then(|g| g.pending_req().map(|r| (r.player(), format!("{:?}", std::mem::discriminant(r))))))
}
/// Friend matches over a simulated network that delays messages and drops the connection at
/// random moments, with random decks, formats, sideboarding, picks and concessions. Checks that
/// both copies agree whenever they're caught up, nothing gets stuck, and results match.
/// QA_MP_SEEDS=n (default 3) and QA_MP_SEED=start widen it.
#[test]
fn friend_matches_survive_a_bad_network() {
    let seeds: u64 = std::env::var("QA_MP_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    let start: u64 = std::env::var("QA_MP_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let drop_rate: f64 = std::env::var("QA_MP_DROP").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0015);
    let ctx = egui::Context::default();
    for seed in start..start + seeds {
        let mut r = QRng(seed * 7919);
        mp_ui::TEST_SEEDS.with(|c| c.set(seed * 104729 + 17));
        let mut game_seeds: Vec<u64> = vec![];
        let (la, lb, mut net) = crate::link::Link::sim(["Host", "Guest"]);
        let (mut a, mut b) = (App::blank(), App::blank());
        a.mp_with(la, true);
        b.mp_with(lb, false);
        a.open_mp();
        b.open_mp();
        let mut now = 0.0;
        let mut tick = 0u64;
        let mut restore_at: Option<u64> = None;
        let mut done = [0u32; 2];
        let mut last_progress = (String::new(), 0u64);
        let mut concede: Option<(u64, usize, usize)> = None; // (game seed, seat, at move)
        let mut games = 0;
        let mut cuts = 0;
        let mut checks = 0;
        let mut rejoins = 0;
        let mut quiet = (0u64, 0u64);
        let rejoin_rate: f64 = std::env::var("QA_MP_REJOIN").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0003);
        while !(done[0] >= 2
            && a.screen == Screen::Mp
            && b.screen == Screen::Mp
            && a.mtch.is_none()
            && b.mtch.is_none())
        {
            tick += 1;
            now += 0.05;
            let slow = r.f() < 0.02;
            net.step(tick, || if slow { 40 } else { r.next() % 4 });
            friend_frame(&mut a, now);
            friend_frame(&mut b, now);
            if chaos_ui(&mut a, &ctx, now, &mut r) {
                done[0] += 1;
            }
            if chaos_ui(&mut b, &ctx, now, &mut r) {
                done[1] += 1;
            }
            // the connection drops now and then, anywhere, and comes back
            if net.up && r.f() < drop_rate {
                net.cut();
                cuts += 1;
                restore_at = Some(tick + 10 + r.below(250) as u64);
            }
            if restore_at.is_some_and(|t| tick >= t) {
                net.restore();
                restore_at = None;
            }
            // the guest's app closes and a fresh one rejoins with the code
            if net.up && r.f() < rejoin_rate {
                b = App::blank();
                b.mp_with(net.new_guest(), false);
                b.open_mp();
                rejoins += 1;
            }
            // a concession now and then
            if let Some(live) = a.live.as_ref().map(|l| l.seed) {
                if concede.is_none_or(|c| c.0 != live) {
                    games += 1;
                    game_seeds.push(live);
                    concede = Some((live, r.below(2), if r.f() < 0.2 { 1 + r.below(120) } else { usize::MAX }));
                }
                let (_, who, at) = concede.unwrap();
                let x = if who == 0 { &mut a } else { &mut b };
                if in_game(x)
                    && moves(x) >= at
                    && x.g.as_ref().unwrap().winner.is_none()
                    && x.mp.as_ref().unwrap().connected
                {
                    x.on_btn_for_test(Btn::Concede, now);
                    x.on_btn_for_test(Btn::Concede, now);
                }
            }
            // caught up: the same position
            if net.flight.is_empty()
                && net.up
                && in_game(&a)
                && in_game(&b)
                && a.live.as_ref().map(|l| l.seed) == b.live.as_ref().map(|l| l.seed)
                && moves(&a) == moves(&b)
                && !b.mp.as_ref().unwrap().awaiting
                && a.mp.as_ref().unwrap().connected
                && b.mp.as_ref().unwrap().connected
            {
                let (ga, gb) = (a.g.as_ref().unwrap(), b.g.as_ref().unwrap());
                if ga.winner.is_some() == gb.winner.is_some() {
                    checks += 1;
                    assert_eq!(
                        ga.state_hash(),
                        gb.state_hash(),
                        "seed {seed} tick {tick}: out of sync at move {}\nhost {}\nguest {}",
                        moves(&a),
                        mp_state(&a),
                        mp_state(&b)
                    );
                    if ga.winner.is_some() {
                        assert_eq!(ga.winner, gb.winner, "seed {seed}: different winners");
                    }
                }
            }
            // results agree once both have counted a game and the network has been quiet a while
            // (a correction may still be on its way before that)
            if net.sent != quiet.0 || !net.flight.is_empty() || !net.up {
                quiet = (net.sent, tick);
            }
            if tick - quiet.1 > 30 {
                if let (Some(ma), Some(mb)) = (a.mtch.as_ref(), b.mtch.as_ref()) {
                    if ma.recorded && mb.recorded && ma.game_no == mb.game_no {
                        assert_eq!(
                            ma.wins,
                            mb.wins,
                            "seed {seed} tick {tick}: different match scores\nhost  {}\nguest {}",
                            mp_state(&a),
                            mp_state(&b)
                        );
                    }
                    // one match, one id: also after the friend reopened the app
                    if a.mp.as_ref().map(|m| m.matches) == b.mp.as_ref().map(|m| m.matches) {
                        assert_eq!(ma.id, mb.id, "seed {seed} tick {tick}: the match has two ids");
                    }
                }
            }
            // nothing stuck
            let key =
                format!("{} || {}", mp_state(&a), mp_state(&b)).replace("conn true", "").replace("conn false", "");
            if key != last_progress.0 {
                last_progress = (key, tick);
            } else if tick - last_progress.1 > 4000 {
                panic!(
                    "seed {seed} tick {tick}: stuck\nhost  {}\nguest {}\nnet up {} flight {}",
                    mp_state(&a),
                    mp_state(&b),
                    net.up,
                    net.flight.len()
                );
            }
            if tick > 400_000 {
                panic!(
                    "seed {seed}: too long\nhost  {}\nguest {}\nnet up {} flight {}",
                    mp_state(&a),
                    mp_state(&b),
                    net.up,
                    net.flight.len()
                );
            }
        }
        // replays: at most one per seat per game (a resync keeps the same file), each rebuilding cleanly
        let all: Vec<_> =
            crate::replays::list().into_iter().map(|s| s.r).filter(|r| game_seeds.contains(&r.seed)).collect();
        for gs in &game_seeds {
            let mine: Vec<_> = all.iter().filter(|r| r.seed == *gs).collect();
            for k in 0..2 {
                assert!(
                    mine.iter().filter(|r| r.seat == k).count() <= 1 + (k == 1 && rejoins > 0) as usize,
                    "seed {seed}: game {gs:x} has two replays for seat {k}"
                );
            }
            for r in mine {
                let v = replay_ui::Viewer::open((*r).clone()).unwrap();
                assert!(v.err.is_none(), "seed {seed}: replay of {gs:x} seat {} stops early: {:?}", r.seat, v.err);
            }
        }
        eprintln!("seed {seed}: {games} games, {cuts} drops, {rejoins} rejoins, {checks} sync checks, {} resyncs, {} messages, {tick} ticks", b.mp.as_ref().unwrap().resyncs, net.sent);
    }
}

/// A code that isn't one puts you back on Host / Join with the reason and your code kept.
#[test]
fn a_bad_code_goes_back_to_join_with_the_reason() {
    let ctx = egui::Context::default();
    let mut a = App::blank();
    a.on_menu_btn(Btn::Mp, &ctx, 0.0);
    a.mp_code = "hello there".into();
    a.on_menu_btn(Btn::MpJoin, &ctx, 0.0);
    assert!(a.mp.is_some());
    let t = std::time::Instant::now();
    while a.mp.is_some() && t.elapsed().as_secs() < 20 {
        a.poll_mp(0.1);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(a.mp.is_none() && a.screen == Screen::Mp);
    assert!(a.mp_note.as_deref().is_some_and(|n| n.contains("isn't a game code")), "{:?}", a.mp_note);
    assert_eq!(a.mp_code, "hello there");
}

/// Two apps joined in memory play a whole Best of 3: lobby, battlefield picks, sideboarding,
/// the loser choosing who goes first, a forced desync (the guest rebuilds from the host), a
/// dropped connection coming back, chat, replays saved for both seats, then a conceded single game.
#[test]
fn two_friends_play_a_best_of_three() {
    let ctx = egui::Context::default();
    let (la, lb, wire) = crate::link::Link::pair(["Host", "Guest"]);
    let (mut a, mut b) = (App::blank(), App::blank());
    a.mp_with(la, true);
    b.mp_with(lb, false);
    let side: Vec<usize> = a
        .library
        .iter()
        .enumerate()
        .filter(|(_, d)| d.playable.is_ok() && !d.deck.side.is_empty())
        .map(|(i, _)| i)
        .collect();
    assert!(side.len() >= 2, "two decks with sideboards");
    a.mp.as_mut().unwrap().my_deck = side[0];
    b.mp.as_mut().unwrap().my_deck = side[1];
    let mut now = 0.0;
    run_until(&mut a, &mut b, &mut now, "connected", |a, b| {
        a.mp.as_ref().unwrap().connected && b.mp.as_ref().unwrap().connected
    });
    assert_eq!((a.seat, b.seat), (0, 1));
    assert_eq!(a.foe_name(), "Guest");
    assert_eq!(b.foe_name(), "Host");
    // ---- lobby: the host picks Best of 3, the guest can't
    b.on_mp_btn(Btn::MpFormat(1), now);
    assert!(!b.mp.as_ref().unwrap().bo3, "only the host picks the format");
    a.on_mp_btn(Btn::MpFormat(1), now);
    a.on_mp_btn(Btn::MpReady, now);
    run_until(&mut a, &mut b, &mut now, "lobby", |_, b| {
        b.mp.as_ref().unwrap().bo3 && b.mp.as_ref().unwrap().their_ready && b.mp.as_ref().unwrap().their_deck.is_some()
    });
    assert!(a.mtch.is_none(), "nothing starts until both are ready");
    b.on_mp_btn(Btn::MpReady, now);
    run_until(&mut a, &mut b, &mut now, "the match", |a, b| a.screen == Screen::Setup && b.screen == Screen::Setup);
    for k in 0..2 {
        assert!(
            deck_eq(&a.mtch.as_ref().unwrap().decks[k], &b.mtch.as_ref().unwrap().decks[k]),
            "both apps hold both decks"
        );
    }
    assert!(deck_eq(&b.mtch.as_ref().unwrap().decks[1], &b.library[side[1]].deck));
    assert!(a.mtch.as_ref().unwrap().bo3 && b.mtch.as_ref().unwrap().bo3);
    // chat
    a.mp_chat("Good luck, have fun!", now);
    run_until(&mut a, &mut b, &mut now, "chat", |_, b| !b.mp.as_ref().unwrap().chat.is_empty());
    assert_eq!(b.mp.as_ref().unwrap().chat[0], (0, "Good luck, have fun!".to_string()));
    assert_eq!(b.mp.as_ref().unwrap().unread, 1);

    let mut seeds = vec![];
    for game in 1..=3u32 {
        // ---- set up the game: sideboard (game 2+), the loser chooses who goes first, pick, ready
        let last = a.mtch.as_ref().unwrap().results.last().map(|r| r.0);
        if game > 1 {
            a.on_btn_for_test(Btn::NextGame, now);
            b.on_btn_for_test(Btn::NextGame, now);
            assert!(a.screen == Screen::Sideboard && b.screen == Screen::Sideboard);
            // the guest swaps a card in
            let d0 = b.mtch.as_ref().unwrap().decks[1].clone();
            if let Some(inn) = d0.side.iter().map(|x| x.0).find(|c| !d0.main.iter().any(|m| m.0 == *c)) {
                b.on_menu_btn(Btn::SideCard(0, d0.main[0].0), &ctx, now);
                b.on_menu_btn(Btn::SideCard(1, inn), &ctx, now);
            }
            a.on_menu_btn(Btn::SideDone, &ctx, now);
            b.on_menu_btn(Btn::SideDone, &ctx, now);
            let loser = 1 - last.unwrap();
            let (l, w) = if loser == 0 { (&mut a, &mut b) } else { (&mut b, &mut a) };
            l.on_menu_btn(Btn::SetupStart, &ctx, now);
            assert!(
                l.mp.as_ref().unwrap().sent_for != Some(game) || l.mtch.as_ref().unwrap().my_pick.is_some(),
                "not ready without a pick"
            );
            l.on_menu_btn(Btn::GoFirst(0), &ctx, now);
            pick_and_ready(l, &ctx, now);
            pick_and_ready(w, &ctx, now);
        } else {
            pick_and_ready(&mut a, &ctx, now);
            pick_and_ready(&mut b, &ctx, now);
        }
        run_until(&mut a, &mut b, &mut now, "the game to start", |a, b| {
            in_game(a) && in_game(b) && moves(a) == moves(b)
        });
        let (ga, gb) = (a.g.as_ref().unwrap(), b.g.as_ref().unwrap());
        assert_eq!(ga.state_hash(), gb.state_hash(), "game {game} starts the same on both (after {} moves)", moves(&a));
        assert!(ga.players.iter().all(|p| p.human) && gb.players.iter().all(|p| p.human));
        assert_eq!((ga.players[0].name.as_str(), gb.players[1].name.as_str()), ("You", "You"));
        assert_eq!((ga.players[1].name.as_str(), gb.players[0].name.as_str()), ("Guest", "Host"));
        if let Some(w) = last {
            assert_eq!(ga.first, 1 - w, "the loser chose to go first");
        }
        if game > 1 {
            assert!(
                deck_eq(&a.mtch.as_ref().unwrap().decks[1], &b.mtch.as_ref().unwrap().decks[1]),
                "the host has the guest's sideboarded deck"
            );
        }
        let m = a.mtch.as_ref().unwrap();
        for k in 0..2 {
            assert!(
                !m.results.iter().any(|r| (if k == 0 { r.1 } else { r.2 }) == ga.bfs[k].id.idx()),
                "no battlefield twice"
            );
        }
        seeds.push(a.live.as_ref().expect("recording").seed);
        assert_eq!(b.live.as_ref().expect("recording").seed, *seeds.last().unwrap());
        if game == 2 {
            // a desync: the guest's copy goes wrong; the next move's digest catches it and the host resends the game
            // (between prompts: answering one re-runs the effect from a snapshot, which would undo the damage)
            run_until(&mut a, &mut b, &mut now, "some moves", |a, b| {
                moves(a) > 30 && moves(a) == moves(b) && b.g.as_ref().unwrap().pending.is_none()
            });
            b.g.as_mut().unwrap().seed ^= 0x5eed;
            run_until(&mut a, &mut b, &mut now, "the resync", |a, b| {
                b.mp.as_ref().unwrap().resyncs >= 1 && moves(b) >= moves(a) && moves(a) > 40
            });
            // a dropped connection: no one can move until it's back, then the host resends the game
            wire.cut();
            run_until(&mut a, &mut b, &mut now, "the drop", |a, b| {
                !a.mp.as_ref().unwrap().connected && !b.mp.as_ref().unwrap().connected
            });
            // (a move already on its way when the line dropped can still land)
            for _ in 0..20 {
                now += 0.05;
                friend_frame(&mut a, now);
                friend_frame(&mut b, now);
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            let stuck = moves(&a);
            for _ in 0..50 {
                now += 0.05;
                friend_frame(&mut a, now);
                friend_frame(&mut b, now);
            }
            assert_eq!(moves(&a), stuck, "no moves while disconnected");
            wire.restore();
            run_until(&mut a, &mut b, &mut now, "the reconnect", |a, b| {
                a.mp.as_ref().unwrap().connected
                    && b.mp.as_ref().unwrap().connected
                    && b.mp.as_ref().unwrap().resyncs >= 2
            });
        }
        run_until(&mut a, &mut b, &mut now, "the game to end", |a, b| over(a) && over(b) && moves(a) == moves(b));
        same_game(&a, &b);
        eprintln!(
            "game {game}: {} moves, turn {}, {}",
            moves(&a),
            a.g.as_ref().unwrap().turn_num,
            a.g.as_ref().unwrap().win_reason
        );
        friend_frame(&mut a, now);
        friend_frame(&mut b, now);
        let (ma, mb) = (a.mtch.as_ref().unwrap(), b.mtch.as_ref().unwrap());
        assert_eq!(ma.wins, mb.wins, "both count the same result");
        assert_eq!(ma.wins.iter().sum::<u32>(), game);
        // replays: one per seat, each rebuilding the same game
        let mine: Vec<_> =
            crate::replays::list().into_iter().map(|s| s.r).filter(|r| r.seed == *seeds.last().unwrap()).collect();
        assert_eq!(mine.len(), 2, "a replay for each player");
        for r in &mine {
            assert_eq!(r.humans, Some(vec![true, true]));
            assert!(
                r.label.starts_with(if r.seat == 0 {
                    "vs Guest · Best of 3, game"
                } else {
                    "vs Host · Best of 3, game"
                }),
                "{}",
                r.label
            );
            let v = replay_ui::Viewer::open(r.clone()).unwrap();
            assert!(v.err.is_none(), "{:?}", v.err);
            assert_eq!(
                v.states.last().unwrap().state_hash(),
                a.g.as_ref().unwrap().state_hash(),
                "seat {}'s replay ends where the game did",
                r.seat
            );
        }
        assert_eq!(mine.iter().map(|r| r.seat).sum::<usize>(), 1);
        // watching the guest's copy puts you in the guest's seat
        if game == 1 {
            let ctx = egui::Context::default();
            let mut w = App::blank();
            w.on_menu_btn(Btn::Replays, &ctx, now);
            let i = w
                .rlist
                .as_ref()
                .unwrap()
                .items
                .iter()
                .position(|s| s.r.seed == *seeds.last().unwrap() && s.r.seat == 1)
                .unwrap();
            w.on_replay_btn(Btn::RWatch(i), now);
            assert_eq!((w.screen == Screen::Replay, w.seat), (true, 1));
            assert_eq!(w.viewer.as_ref().unwrap().game().players[1].name, "You");
            w.on_replay_btn(Btn::RBack, now);
            w.on_replay_btn(Btn::RBack, now);
            assert_eq!(w.seat, 0, "back to your usual seat");
            // and straight out through the viewer's Menu button too
            w.on_menu_btn(Btn::Replays, &ctx, now);
            w.on_replay_btn(Btn::RWatch(i), now);
            assert_eq!(w.seat, 1);
            w.on_replay_btn(Btn::Menu, now);
            assert_eq!((w.screen == Screen::Menu, w.seat), (true, 0), "leaving by Menu resets the seat");
        }
        if ma.decided() {
            break;
        }
    }
    assert!(a.mtch.as_ref().unwrap().decided());
    // stats: each side logged every game of the match from its own seat, and one match won or lost
    assert_eq!(a.mtch.as_ref().unwrap().id, b.mtch.as_ref().unwrap().id, "one match id on both sides");
    let recs = crate::stats::load();
    for (seat, app, them) in [(0usize, &a, "Guest"), (1, &b, "Host")] {
        let m = app.mtch.as_ref().unwrap();
        let mine: Vec<&crate::stats::Rec> = recs.iter().filter(|r| r.seat == seat && r.match_id == m.id).collect();
        assert_eq!(mine.len() as u32, m.wins.iter().sum::<u32>(), "seat {seat}: one record per game");
        assert!(mine.iter().all(|r| !r.vs_ai() && r.bo3 && r.friend == them), "seat {seat}: {mine:?}");
        let t = crate::stats::matches(&mine);
        assert_eq!((t.n(), t.w == 1), (1, m.wins[seat] >= 2), "seat {seat}: the match counts once, the right way");
    }
    // ---- back to the lobby, a single game, and a concession
    a.on_btn_for_test(Btn::MpLobby, now);
    b.on_btn_for_test(Btn::MpLobby, now);
    assert!(a.screen == Screen::Mp && a.mtch.is_none() && !a.mp.as_ref().unwrap().my_ready);
    a.on_mp_btn(Btn::MpFormat(0), now);
    a.on_mp_btn(Btn::MpReady, now);
    run_until(&mut a, &mut b, &mut now, "the host ready", |_, b| {
        b.mp.as_ref().unwrap().their_ready && !b.mp.as_ref().unwrap().bo3
    });
    b.on_mp_btn(Btn::MpReady, now);
    run_until(&mut a, &mut b, &mut now, "a single game", |a, b| a.screen == Screen::Setup && b.screen == Screen::Setup);
    assert!(!b.mtch.as_ref().unwrap().bo3);
    pick_and_ready(&mut a, &ctx, now);
    pick_and_ready(&mut b, &ctx, now);
    run_until(&mut a, &mut b, &mut now, "the game to start", |a, b| in_game(a) && in_game(b));
    run_until(&mut a, &mut b, &mut now, "a few moves", |a, b| moves(a) > 10 && moves(a) == moves(b));
    b.on_btn_for_test(Btn::Concede, now);
    assert!(b.g.as_ref().unwrap().winner.is_none(), "conceding asks twice");
    b.on_btn_for_test(Btn::Concede, now);
    run_until(&mut a, &mut b, &mut now, "the concession", |a, b| over(a) && over(b));
    assert_eq!((a.g.as_ref().unwrap().winner, b.g.as_ref().unwrap().winner), (Some(0), Some(0)));
    assert_eq!(a.g.as_ref().unwrap().win_reason, "Guest conceded");
    assert_eq!(b.g.as_ref().unwrap().win_reason, "You conceded");
    // leaving: the other side hears it
    b.on_btn_for_test(Btn::MpLeave, now);
    b.on_btn_for_test(Btn::MpLeave, now);
    assert!(b.mp.is_none() && b.screen == Screen::Menu && b.seat == 0);
    run_until(&mut a, &mut b, &mut now, "the leave", |a, _| !a.mp.as_ref().unwrap().connected);
}

// ------------------------------------------------------------------ fingers on the game board (touch.rs)
/// A phone held upright, a finger, and the quiet board scene: you to play, Fury runes to spare.
struct Finger {
    app: App,
    ctx: egui::Context,
    t: f64,
}
impl Finger {
    fn new() -> Finger {
        phone::set_touch(true);
        let mut app = App::blank();
        app.scene_board();
        {
            let g = app.g.as_mut().unwrap();
            g.players[H].runes.clear();
            runes(g, Dom::Fury, 8);
        }
        let mut f = Finger { app, ctx: egui::Context::default(), t: 10.0 };
        f.idle(0.1);
        f
    }
    fn g(&mut self) -> &mut Game {
        self.app.g.as_mut().unwrap()
    }
    fn frame(&mut self, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(393.0, 852.0))),
            time: Some(self.t),
            events,
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let _ = self.ctx.run_ui(input, |ui| eframe::App::ui(app, ui, &mut f));
        self.t += 1.0 / 60.0;
    }
    fn idle(&mut self, secs: f64) {
        let end = self.t + secs;
        while self.t < end {
            self.frame(vec![]);
        }
    }
    fn touch(p: Pos2, phase: egui::TouchPhase) -> Vec<egui::Event> {
        let mut v = vec![egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(0),
            phase,
            pos: p,
            force: None,
        }];
        let button = |pressed| egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        match phase {
            egui::TouchPhase::Start => v.extend([egui::Event::PointerMoved(p), button(true)]),
            egui::TouchPhase::Move => v.push(egui::Event::PointerMoved(p)),
            _ => v.extend([button(false), egui::Event::PointerGone]),
        }
        v
    }
    fn down(&mut self, p: Pos2) {
        self.frame(Self::touch(p, egui::TouchPhase::Start));
    }
    fn up(&mut self, p: Pos2) {
        self.frame(Self::touch(p, egui::TouchPhase::End));
        self.idle(0.05);
    }
    /// Hold still at `p` for `secs`.
    fn hold(&mut self, p: Pos2, secs: f64) {
        let end = self.t + secs;
        while self.t < end {
            self.frame(vec![egui::Event::PointerMoved(p)]);
        }
    }
    /// Slide from `a` to `b` over `secs`.
    fn slide(&mut self, a: Pos2, b: Pos2, secs: f64) {
        let n = (secs * 60.0).max(2.0) as usize;
        for i in 1..=n {
            let p = a + (b - a) * (i as f32 / n as f32);
            self.frame(Self::touch(p, egui::TouchPhase::Move));
        }
    }
    fn tap(&mut self, p: Pos2) {
        self.down(p);
        self.hold(p, 0.08);
        self.up(p);
    }
    fn at(&self, h: Hit) -> Pos2 {
        self.app.last_hits.iter().rev().find(|x| x.1 == h).map(|x| x.0.center()).unwrap_or_else(|| panic!("no {h:?}"))
    }
    fn in_hand(&mut self, uid: u32) -> bool {
        self.g().players[H].hand.iter().any(|c| c.uid == uid)
    }
    fn give(&mut self, name: &str) -> u32 {
        let c = give(self.g(), Cid::named(name));
        self.idle(0.1);
        c
    }
}

#[test]
fn holding_a_hand_card_reads_it_and_never_plays_it() {
    let mut f = Finger::new();
    let c = f.give("Blazing Scorcher");
    let p = f.at(Hit::Hand(c));
    f.down(p);
    f.hold(p, 0.2);
    assert!(f.app.grip.is_some_and(|gr| gr.reading(f.t)), "a finger on a hand card shows it straight away");
    f.hold(p, 1.4);
    assert!(f.app.drag.is_none(), "holding is not dragging");
    f.up(p);
    assert!(f.in_hand(c), "holding a card to read it never plays it");
    assert!(matches!(f.app.sel, Sel::None), "nor selects it");
    // slide along the hand while reading: still nothing when the finger lifts
    let other = f.give("Recruit");
    let (a, b) = (f.at(Hit::Hand(c)), f.at(Hit::Hand(other)));
    f.down(a);
    f.slide(a, b, 0.3);
    assert_eq!(f.app.grip.and_then(|gr| gr.card), Some(other), "the card under the finger is the one read");
    f.up(b);
    assert!(f.in_hand(c) && f.in_hand(other) && matches!(f.app.sel, Sel::None));
}

#[test]
fn a_quick_tap_selects_a_hand_card_and_play_plays_it() {
    let mut f = Finger::new();
    let c = f.give("Blazing Scorcher");
    let p = f.at(Hit::Hand(c));
    f.tap(p);
    assert!(matches!(&f.app.sel, Sel::Card { card, .. } if card.uid == c), "a tap selects");
    let play = f.at(Hit::Btn(Btn::Play));
    f.tap(play);
    assert!(!f.in_hand(c), "the tray's Play plays it");
}

#[test]
fn pulling_a_card_up_and_letting_go_plays_it_where_it_lands() {
    let mut f = Finger::new();
    // the board scene: you hold battlefield 0, so a unit can go there or to your base
    let c = f.give("Blazing Scorcher");
    let (from, to) = (f.at(Hit::Hand(c)), f.at(Hit::Bf(0)));
    f.down(from);
    f.slide(from, to, 0.3);
    assert_eq!(f.app.drag, Some(Hit::Hand(c)), "pulled out of the hand, the card is picked up");
    assert_eq!(f.app.drop_dest(f.app.g.as_ref().unwrap(), to, &f.app.last_hits), Some(Dest::Bf(0)));
    f.up(to);
    assert!(f.g().bfs[0].units.iter().any(|u| u.id == Cid::named("Blazing Scorcher")), "played where it was dropped");
    // and onto your base
    runes(f.g(), Dom::Fury, 8);
    let c = f.give("Blazing Scorcher");
    let (from, to) = (f.at(Hit::Hand(c)), f.at(Hit::Base));
    f.down(from);
    f.slide(from, to, 0.3);
    f.up(to);
    assert!(!f.in_hand(c));
    assert_eq!(f.g().players[H].base.iter().filter(|u| u.id == Cid::named("Blazing Scorcher")).count(), 2);
}

#[test]
fn a_card_dragged_back_into_the_hand_is_put_away() {
    let mut f = Finger::new();
    let c = f.give("Blazing Scorcher");
    let (from, up) = (f.at(Hit::Hand(c)), f.at(Hit::Bf(1)));
    f.down(from);
    f.slide(from, up, 0.25);
    assert_eq!(f.app.drag, Some(Hit::Hand(c)));
    f.slide(up, from, 0.25);
    assert!(f.app.drag.is_none(), "back in the hand, it's put down");
    f.up(from);
    assert!(f.in_hand(c) && matches!(f.app.sel, Sel::None), "nothing played, nothing selected");
}

#[test]
fn a_spell_dropped_on_its_target_is_cast_at_it() {
    let mut f = Finger::new();
    let e = unit(f.g(), A, Cid::named("Eager Apprentice"), Dest::Bf(1));
    let c = f.give("Void Seeker");
    let (from, to) = (f.at(Hit::Hand(c)), f.at(Hit::Unit(e)));
    f.down(from);
    f.slide(from, to, 0.3);
    assert!(matches!(f.app.sel, Sel::Card { mode: Mode::Tg, .. }), "aiming");
    f.up(to);
    assert!(!f.in_hand(c), "cast");
    assert!(f.g().chain.len() == 1 || f.g().unit(e).is_none(), "at the unit it was dropped on");
    // missing the target: it stays up, waiting for a tap on one
    f.idle(4.0);
    assert!(f.g().chain.is_empty(), "the first one resolved");
    let c = f.give("Void Seeker");
    let e2 = unit(f.g(), A, Cid::named("Eager Apprentice"), Dest::Bf(1));
    f.idle(0.1);
    let (from, miss) = (f.at(Hit::Hand(c)), f.at(Hit::Base));
    f.down(from);
    f.slide(from, miss, 0.3);
    f.up(miss);
    assert!(f.in_hand(c) && matches!(f.app.sel, Sel::Card { mode: Mode::Tg, .. }));
    let tg = f.at(Hit::Unit(e2));
    f.tap(tg);
    assert!(!f.in_hand(c));
}

#[test]
fn holding_a_unit_reads_it_and_dragging_it_moves_it() {
    let mut f = Finger::new();
    let u = f.g().players[H].base.iter().find(|u| u.id == Cid::named("Blazing Scorcher")).unwrap().uid;
    let p = f.at(Hit::Unit(u));
    f.down(p);
    f.hold(p, 0.2);
    assert!(!f.app.grip.unwrap().reading(f.t), "a quick touch isn't a read yet");
    f.hold(p, 0.4);
    assert!(f.app.grip.unwrap().reading(f.t), "held still, it reads");
    f.up(p);
    assert!(matches!(f.app.sel, Sel::None), "lifting after a read does nothing");
    // a drag moves it
    let (from, to) = (f.at(Hit::Unit(u)), f.at(Hit::Bf(0)));
    f.down(from);
    f.slide(from, to, 0.3);
    assert_eq!(f.app.drag, Some(Hit::Unit(u)));
    f.up(to);
    assert_eq!(f.g().loc_of(u), Some(Loc::Bf(0)));
}

#[test]
fn abilities_sit_beside_what_has_them() {
    let mut f = Finger::new();
    // a legend with an ability: tap it, and its ability buttons sit next to it
    let li = ["Viktor, Herald of the Arcane", "Jinx, Loose Cannon"].into_iter().map(Cid::named).find(|id| {
        let mut g = f.app.g.clone().unwrap();
        g.players[H].legend.id = *id;
        !g.abilities_of(g.players[H].legend.uid).is_empty()
    });
    let id = li.expect("a legend with an ability");
    f.g().players[H].legend.id = id;
    f.idle(0.1);
    let lg = f.at(Hit::Legend(H));
    f.tap(lg);
    let lr = f.app.last_hits.iter().find(|h| h.1 == Hit::Legend(H)).unwrap().0;
    let ab = f.app.last_hits.iter().find(|h| matches!(h.1, Hit::Btn(Btn::Ab(_)))).expect("an ability button").0;
    assert!(ab.center().distance(lr.center()) < 160.0, "beside the legend, not in a tray across the screen");
    assert!(ab.height() >= 36.0 && ab.width() >= 100.0, "big enough to hit");
}
