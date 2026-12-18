//! Make the app's puzzles: play AI games, stop where a side can force a win, keep the good ones.
//!
//!   cargo run --release --example puzzles -- mine <from> <to> <out.jsonl>   games with seeds from..to
//!   cargo run --release --example puzzles -- build <cands.jsonl>... [--out data/puzzles.json]
//!   cargo run --release --example puzzles -- check                          the bundled ones still win
//!   cargo run --release --example puzzles -- show <id>                      a puzzle's position and line
//!
//! Mining: Normal-vs-Normal games between the meta and top decks. At the start of each turn where
//! the side to move has 6 or more points, the solver looks for a forced win this turn: against an
//! opponent with no cards (Easy) and against their real hand with every reply (Medium, Hard). The
//! turn before a game's winning turn is tried as a two-turn puzzle: the line the winner played, the
//! Normal AI's turn, then a forced win. A puzzle is kept only if it also wins with the decks
//! reshuffled (so it never depends on a card you can't see), and it needs at least two decisions.
use rb_engine::ai::{self, Policy};
use rb_engine::belief::Rng;
use rb_engine::cards::{def, DeckList};
use rb_engine::game::*;
use rb_engine::puzzle::{self, Bundle, Found, Level, Opp, Puzzle};
use rb_engine::replay::{Input, Replay};
use serde::{Deserialize, Serialize};
use std::io::Write;

/// A mined puzzle with what the rating needs.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Cand {
    p: Puzzle,
    /// The Normal AI, playing your side from the position, wins in time.
    normal_wins: bool,
    /// The opponent had more than one reply somewhere in the search.
    saw_reply: bool,
    nodes: u64,
    secs: f64,
    /// First moves that still win, of how many there are (one-turn puzzles).
    #[serde(default)]
    alts: u32,
    #[serde(default)]
    root: u32,
}

const BUDGET: u64 = 40_000;
const DEPTH: u32 = 7;

fn decks() -> Vec<DeckList> {
    let mut v: Vec<DeckList> = vec![];
    for e in rb_engine::meta::entries() {
        if let Ok(d) = e.deck().playable() {
            v.push(d);
        }
    }
    for e in rb_engine::top::entries() {
        if let Ok(d) = e.deck().playable() {
            if !v.iter().any(|x| x.legend == d.legend && x.main == d.main) {
                v.push(d);
            }
        }
    }
    v
}

fn legend_name(d: &DeckList) -> String {
    def(d.legend).name.split(',').next().unwrap_or("").trim().to_string()
}

/// The game cut at input `n`, from `me`'s side (names: You / Opponent).
fn cut(decks: &[DeckList; 2], seed: u64, inputs: &[Input], n: usize, me: usize) -> Replay {
    let names = if me == 0 { ["You", "Opponent"] } else { ["Opponent", "You"] };
    let mut r = Replay::new(decks, names, seed, None, 0);
    r.inputs = inputs[..n].to_vec();
    r
}

/// The same position with the decks (and rune decks, and luck) reshuffled.
fn reshuffle(g: &Game, k: u64) -> Game {
    let mut c = g.clone();
    let mut r = Rng(g.seed ^ (k + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    for p in 0..c.players.len() {
        let mut d = std::mem::take(&mut c.players[p].deck);
        r.shuffle(&mut d);
        c.players[p].deck = d;
        let mut rd = std::mem::take(&mut c.players[p].rune_deck);
        r.shuffle(&mut rd);
        c.players[p].rune_deck = rd;
    }
    c.seed = r.next();
    c
}

/// My decisions in a line (not passes or answers).
fn decisions(line: &[Input], me: usize) -> u32 {
    line.iter().filter(|i| matches!(i, Input::Act { p, a } if *p == me && !matches!(a, Action::Pass))).count() as u32
}

/// Does the Normal AI, playing `me` (the opponent as the puzzle has it), win by the deadline?
fn normal_finds(g: &Game, me: usize, deadline: u32, opp: Opp) -> bool {
    let pol = Policy::default();
    let mut s = g.clone();
    for _ in 0..3000 {
        if s.winner.is_some() || s.turn_num > deadline {
            break;
        }
        let Some(a) = puzzle::actor(&s) else { break };
        if a != me && s.active == me && opp == Opp::Passive {
            let i = match s.pending_req() {
                Some(r) if r.player() == a => Input::Ans { p: a, a: ai::ai_choose(&s, r) },
                _ => Input::Act { p: a, a: Action::Pass },
            };
            if !puzzle::apply(&mut s, &i) {
                break;
            }
            continue;
        }
        if !ai::ai_step_with(&mut s, [&pol, &pol]) {
            break;
        }
    }
    s.winner == Some(me)
}

/// A one-turn puzzle at this position, if there's one: (opponent mode, line, saw a reply, nodes).
fn one_turn(g: &Game, me: usize) -> Option<(Opp, Vec<Input>, bool, u64)> {
    // their real hand, every reply
    let mut s = puzzle::Solver::new(me, g.turn_num, Opp::Best, BUDGET).limited(60.0);
    if let Found::Win(l) = s.solve(g, DEPTH) {
        if s.saw_reply && robust(g, me, Opp::Best, &l) {
            return Some((Opp::Best, l, true, s.nodes));
        }
    }
    let nodes = s.nodes;
    // no cards
    let mut e = g.clone();
    puzzle::empty_hand(&mut e, 1 - me);
    let mut s = puzzle::Solver::new(me, g.turn_num, Opp::Passive, BUDGET).limited(60.0);
    if let Found::Win(l) = s.solve(&e, DEPTH) {
        if robust(&e, me, Opp::Passive, &l) {
            return Some((Opp::Passive, l, false, nodes + s.nodes));
        }
    }
    None
}

/// Wins with the decks reshuffled three ways too (the line itself, or another found by the solver).
fn robust(g: &Game, me: usize, opp: Opp, line: &[Input]) -> bool {
    let deadline = g.turn_num + if opp == Opp::Ai { 2 } else { 0 };
    (0..3).all(|k| {
        let w = reshuffle(g, k);
        let mut t = w.clone();
        if line.iter().all(|i| puzzle::apply(&mut t, i)) && t.winner == Some(me) {
            return true;
        }
        matches!(
            puzzle::forced_win_limited(
                &w,
                me,
                deadline,
                if opp == Opp::Ai { Opp::Ai } else { opp },
                BUDGET / 2,
                DEPTH,
                30.0
            ),
            Found::Win(_)
        )
    })
}

/// How many first moves still force the win, of how many there are (ending the turn left out).
fn first_moves(g: &Game, me: usize, opp: Opp) -> (u32, u32) {
    let cs: Vec<Input> =
        puzzle::choices(g, me).into_iter().filter(|c| !matches!(c, Input::Act { a: Action::EndTurn, .. })).collect();
    let mut wins = 0;
    for c in &cs {
        let mut ch = g.clone();
        if !puzzle::apply(&mut ch, c) {
            continue;
        }
        if matches!(puzzle::forced_win_limited(&ch, me, g.turn_num, opp, 8_000, DEPTH - 1, 10.0), Found::Win(_)) {
            wins += 1;
        }
    }
    (wins, cs.len() as u32)
}

/// A two-turn puzzle: `mine` (my inputs during the first turn, as played), then the Normal AI's
/// turn, then a forced win, in this world and three reshuffled ones.
fn two_turn(g: &Game, me: usize, mine: &[Input]) -> Option<(Vec<Input>, u64)> {
    let t0 = g.turn_num;
    let pol = Policy::default();
    let mut nodes = 0;
    // ending the turn straight away mustn't win too (then the first turn doesn't matter)
    {
        let mut s = g.clone();
        if !puzzle::apply(&mut s, &Input::Act { p: me, a: Action::EndTurn }) {
            return None;
        }
        let mut guard = 0;
        while s.winner.is_none() && s.turn_num <= t0 + 1 && guard < 800 {
            guard += 1;
            if puzzle::ai_input(&mut s, &pol).is_none() {
                break;
            }
        }
        if s.winner == Some(me) {
            return None;
        }
        if s.winner.is_none()
            && s.turn_num == t0 + 2
            && matches!(puzzle::forced_win_limited(&s, me, t0 + 2, Opp::Ai, BUDGET / 2, DEPTH, 30.0), Found::Win(_))
        {
            return None;
        }
    }
    let mut first: Option<Vec<Input>> = None;
    for k in 0..4u64 {
        let mut s = if k == 0 { g.clone() } else { reshuffle(g, k - 1) };
        let mut line: Vec<Input> = vec![];
        let mut mi = 0;
        // turn one: my inputs in order; the opponent as the Normal AI
        let mut guard = 0;
        while s.winner.is_none() && s.turn_num == t0 && guard < 400 {
            guard += 1;
            let a = puzzle::actor(&s)?;
            if a == me {
                let i = mine.get(mi)?.clone();
                mi += 1;
                if !puzzle::apply(&mut s, &i) {
                    return None;
                }
                line.push(i);
            } else {
                line.extend(puzzle::ai_input(&mut s, &pol)?);
            }
        }
        if mi < mine.len() || s.winner.is_some() {
            return None;
        }
        // their turn
        guard = 0;
        while s.winner.is_none() && s.turn_num == t0 + 1 && guard < 600 {
            guard += 1;
            line.extend(puzzle::ai_input(&mut s, &pol)?);
        }
        if s.winner.is_some() || s.turn_num != t0 + 2 {
            return None;
        }
        let mut sv = puzzle::Solver::new(me, t0 + 2, Opp::Ai, BUDGET).limited(60.0);
        let r = sv.solve(&s, DEPTH);
        nodes += sv.nodes;
        match r {
            Found::Win(l) => {
                if k == 0 {
                    line.extend(l);
                    first = Some(line);
                }
            }
            _ => return None,
        }
    }
    first.map(|l| (l, nodes))
}

fn mine(from: u64, to: u64, out: &str) {
    let ds = decks();
    eprintln!("{} decks", ds.len());
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(out).expect("output file");
    let pol = Policy::default();
    let (mut found, mut tried) = (0, 0);
    for seed in from..to {
        let mut r = Rng(seed.wrapping_mul(0xD6E8_FEB8_6659_FD93));
        let (a, b) = (r.below(ds.len()), r.below(ds.len()));
        let pair = [ds[a].clone(), ds[b].clone()];
        let mut g = Game::with_decks(pair.clone(), ["You", "Opponent"], seed, None);
        g.rec.start();
        // turn starts: (input index, player, the game then)
        let mut starts: Vec<(usize, usize, Game)> = vec![];
        let mut last_turn = 0;
        let mut steps = 0;
        while g.winner.is_none() && steps < 6000 && g.turn_num < 60 {
            if g.phase == Phase::Main
                && g.turn_num != last_turn
                && g.pending.is_none()
                && g.chain.is_empty()
                && g.showdown.is_none()
                && g.priority == Some(g.active)
                && g.step == Step::Main
            {
                last_turn = g.turn_num;
                starts.push((g.rec.inputs().len(), g.active, g.clone()));
            }
            if !ai::ai_step_with(&mut g, [&pol, &pol]) {
                break;
            }
            steps += 1;
        }
        let inputs = g.rec.inputs().to_vec();
        let title = format!("{} vs {}", legend_name(&pair[0]), legend_name(&pair[1]));
        let mut emit = |p: Puzzle, normal_wins: bool, saw_reply: bool, nodes: u64, secs: f64, alts: (u32, u32)| {
            let c = Cand { p, normal_wins, saw_reply, nodes, secs, alts: alts.0, root: alts.1 };
            writeln!(f, "{}", serde_json::to_string(&c).unwrap()).unwrap();
            found += 1;
        };
        for (k, (n, me, st)) in starts.iter().enumerate() {
            let me = *me;
            let title =
                if me == 0 { title.clone() } else { format!("{} vs {}", legend_name(&pair[1]), legend_name(&pair[0])) };
            // ---- one turn
            if st.players[me].points >= 6 {
                tried += 1;
                let t = std::time::Instant::now();
                if let Some((opp, line, saw, nodes)) = one_turn(st, me) {
                    let depth = decisions(&line, me);
                    if depth >= 2 {
                        let pos = if opp == Opp::Passive {
                            let mut e = st.clone();
                            puzzle::empty_hand(&mut e, 1 - me);
                            e
                        } else {
                            st.clone()
                        };
                        let nw = normal_finds(&pos, me, st.turn_num, opp);
                        let alts = first_moves(&pos, me, opp);
                        let p = Puzzle {
                            id: format!("s{seed}t{}", st.turn_num),
                            game: cut(&pair, seed, &inputs, *n, me),
                            me,
                            turns: 1,
                            opp,
                            solution: line,
                            depth,
                            level: Level::Easy,
                            score: 0.0,
                            title: title.clone(),
                        };
                        emit(p, nw, saw, nodes, t.elapsed().as_secs_f64(), alts);
                    }
                }
            }
            // ---- two turns: the winner's turn before the winning one
            if g.winner == Some(me) && st.turn_num + 2 == g.turn_num && st.players[me].points >= 3 {
                if let Some((n2, _, _)) = starts.get(k + 1) {
                    tried += 1;
                    let t = std::time::Instant::now();
                    // not already a one-turn win
                    if matches!(
                        puzzle::forced_win_limited(st, me, st.turn_num, Opp::Ai, BUDGET / 2, DEPTH, 30.0),
                        Found::Win(_)
                    ) {
                        continue;
                    }
                    let mine: Vec<Input> = inputs[*n..*n2].iter().filter(|i| i.player() == me).cloned().collect();
                    if let Some((line, nodes)) = two_turn(st, me, &mine) {
                        let depth = decisions(&line, me);
                        if depth >= 3 {
                            let nw = normal_finds(st, me, st.turn_num + 2, Opp::Ai);
                            let p = Puzzle {
                                id: format!("s{seed}t{}x", st.turn_num),
                                game: cut(&pair, seed, &inputs, *n, me),
                                me,
                                turns: 2,
                                opp: Opp::Ai,
                                solution: line,
                                depth,
                                level: Level::Medium,
                                score: 0.0,
                                title,
                            };
                            emit(p, nw, false, nodes, t.elapsed().as_secs_f64(), (0, 0));
                        }
                    }
                }
            }
        }
        eprintln!("seed {seed}: {} turns, tried {tried}, found {found}", g.turn_num);
    }
}

/// How hard a puzzle is (higher is harder).
fn rate(c: &Cand) -> f32 {
    let p = &c.p;
    let answers = p.solution.iter().filter(|i| matches!(i, Input::Ans { p: q, .. } if *q == p.me)).count() as f32;
    let tricky = p
        .solution
        .iter()
        .filter(|i| matches!(i, Input::Act { p: q, a: Action::Ability { .. } | Action::Hide { .. } } if *q == p.me))
        .count() as f32;
    // few first moves that work is what makes a puzzle a puzzle
    let unique = if c.root > 0 { 2.0 * (1.0 - c.alts as f32 / c.root as f32) } else { 0.0 };
    p.depth as f32
        + if c.normal_wins { 0.0 } else { 2.5 }
        + if c.saw_reply { 1.0 } else { 0.0 }
        + 0.3 * answers
        + 0.5 * tricky
        + unique
}

fn build(files: &[String], out: &str) {
    let mut cs: Vec<Cand> = vec![];
    for f in files {
        for l in std::fs::read_to_string(f).expect("candidates").lines() {
            let Ok(c) = serde_json::from_str::<Cand>(l) else { continue };
            if cs.iter().any(|x| x.p.id == c.p.id && x.p.turns == c.p.turns) {
                continue;
            }
            if let Err(e) = c.p.check() {
                eprintln!("dropped {}: {e}", c.p.id);
                continue;
            }
            cs.push(c);
        }
    }
    for c in &mut cs {
        c.p.score = rate(c);
    }
    let mut puzzles: Vec<Puzzle> = vec![];
    let mut week: Vec<Vec<String>> = vec![vec![]; 7];
    // Easy: no cards (Monday the gentler half, Tuesday the rest)
    // (a puzzle where most first moves win isn't much of one)
    let loose = |c: &Cand, max: f32| c.root > 0 && c.alts as f32 / c.root as f32 > max;
    let mut easy: Vec<&Cand> =
        cs.iter().filter(|c| c.p.turns == 1 && c.p.opp == Opp::Passive && !loose(c, 0.85)).collect();
    easy.sort_by(|a, b| a.p.score.total_cmp(&b.p.score));
    // one turn with replies: Medium below the median, Hard above
    let mut best: Vec<&Cand> =
        cs.iter().filter(|c| c.p.turns == 1 && c.p.opp == Opp::Best && !loose(c, 0.75)).collect();
    best.sort_by(|a, b| a.p.score.total_cmp(&b.p.score));
    let mut two: Vec<&Cand> = cs.iter().filter(|c| c.p.turns == 2).collect();
    two.sort_by(|a, b| a.p.score.total_cmp(&b.p.score));
    let split = |v: &Vec<&Cand>, frac: f32| -> usize { ((v.len() as f32) * frac).round() as usize };
    let add = |c: &Cand, lv: Level, day: Option<usize>, puzzles: &mut Vec<Puzzle>, week: &mut Vec<Vec<String>>| {
        let mut p = c.p.clone();
        p.level = lv;
        p.id = format!(
            "{}{:03}",
            match (p.turns, lv) {
                (2, _) => "W",
                (_, Level::Easy) => "E",
                (_, Level::Medium) => "M",
                _ => "H",
            },
            puzzles.iter().filter(|q| q.level == lv && q.turns == p.turns).count() + 1
        );
        if let Some(d) = day {
            week[d].push(p.id.clone());
        }
        puzzles.push(p);
    };
    let he = split(&easy, 0.5);
    for (i, c) in easy.iter().enumerate() {
        add(c, Level::Easy, Some(if i < he { 0 } else { 1 }), &mut puzzles, &mut week);
    }
    // Medium: Wednesday and Thursday alternate; Hard: Friday
    // Hard: the top 40% by rating that few first moves solve; the rest Medium
    let hb = split(&best, 0.6);
    let mut k = 0;
    for (i, c) in best.iter().enumerate() {
        if i >= hb && !loose(c, 0.6) {
            add(c, Level::Hard, Some(4), &mut puzzles, &mut week);
        } else {
            add(c, Level::Medium, Some(2 + k % 2), &mut puzzles, &mut week);
            k += 1;
        }
    }
    let ht = split(&two, 0.5);
    for (i, c) in two.iter().enumerate() {
        add(
            c,
            if i < ht { Level::Medium } else { Level::Hard },
            Some(if i < ht { 5 } else { 6 }),
            &mut puzzles,
            &mut week,
        );
    }
    // each weekday's puzzles in a mixed order (not easiest first), the same every build
    for (d, ids) in week.iter_mut().enumerate() {
        let mut r = Rng(0x5EED + d as u64);
        r.shuffle(ids);
    }
    let b = Bundle { puzzles, week };
    std::fs::write(out, puzzle::pack(&b)).expect("write bundle");
    eprintln!(
        "{} puzzles: Mon {} Tue {} Wed {} Thu {} Fri {} Sat {} Sun {}",
        b.puzzles.len(),
        b.week[0].len(),
        b.week[1].len(),
        b.week[2].len(),
        b.week[3].len(),
        b.week[4].len(),
        b.week[5].len(),
        b.week[6].len()
    );
}

/// What the solver says at each candidate position (for tuning).
fn probe(from: u64, to: u64) {
    let ds = decks();
    let pol = Policy::default();
    for seed in from..to {
        let mut r = Rng(seed.wrapping_mul(0xD6E8_FEB8_6659_FD93));
        let (a, b) = (r.below(ds.len()), r.below(ds.len()));
        let pair = [ds[a].clone(), ds[b].clone()];
        let mut g = Game::with_decks(pair.clone(), ["You", "Opponent"], seed, None);
        let mut last_turn = 0;
        let mut steps = 0;
        while g.winner.is_none() && steps < 6000 && g.turn_num < 60 {
            if g.phase == Phase::Main
                && g.turn_num != last_turn
                && g.pending.is_none()
                && g.chain.is_empty()
                && g.showdown.is_none()
                && g.priority == Some(g.active)
                && g.step == Step::Main
            {
                last_turn = g.turn_num;
                let me = g.active;
                if g.players[me].points >= 6 {
                    for opp in [Opp::Best, Opp::Passive] {
                        let mut e = g.clone();
                        if opp == Opp::Passive {
                            puzzle::empty_hand(&mut e, 1 - me);
                        }
                        let t = std::time::Instant::now();
                        let mut s = puzzle::Solver::new(me, g.turn_num, opp, BUDGET);
                        let f = s.solve(&e, DEPTH);
                        let what = match &f {
                            Found::Win(l) => format!(
                                "WIN d{} {:?}",
                                decisions(l, me),
                                l.iter().filter(|i| i.player() == me).take(6).collect::<Vec<_>>()
                            ),
                            Found::No => "no".into(),
                            Found::Unknown => "unknown".into(),
                        };
                        println!(
                            "seed {seed} turn {} p{me} pts {}-{} {opp:?}: {} nodes {} {:.2}s root {}",
                            g.turn_num,
                            g.players[me].points,
                            g.players[1 - me].points,
                            what.chars().take(300).collect::<String>(),
                            s.nodes,
                            t.elapsed().as_secs_f64(),
                            puzzle::choices(&e, me).len()
                        );
                    }
                }
            }
            if !ai::ai_step_with(&mut g, [&pol, &pol]) {
                break;
            }
            steps += 1;
        }
        println!("seed {seed}: winner {:?} on turn {}", g.winner, g.turn_num);
    }
}

fn main() {
    // the solver recurses deeply: give it room
    std::thread::Builder::new().stack_size(1 << 29).spawn(run).unwrap().join().unwrap();
}

fn run() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        Some("mine") => mine(args[1].parse().unwrap(), args[2].parse().unwrap(), &args[3]),
        Some("build") => {
            let out = args
                .iter()
                .position(|a| a == "--out")
                .map(|i| args[i + 1].clone())
                .unwrap_or_else(|| "crates/engine/data/puzzles.json.z".into());
            let files: Vec<String> = args[1..].iter().take_while(|a| *a != "--out").cloned().collect();
            build(&files, &out);
        }
        Some("probe") => probe(args[1].parse().unwrap(), args[2].parse().unwrap()),
        Some("check") => {
            let b = puzzle::bundle();
            let bad: Vec<String> = b.puzzles.iter().filter_map(|p| p.check().err()).collect();
            for e in &bad {
                eprintln!("{e}");
            }
            println!("{} puzzles, {} broken", b.puzzles.len(), bad.len());
        }
        Some("prune") => {
            // drop puzzles whose position or solution no longer plays out (a rules fix changed the
            // game they came from), and their places in the week
            let out = args
                .iter()
                .position(|a| a == "--out")
                .map(|i| args[i + 1].clone())
                .unwrap_or_else(|| "crates/engine/data/puzzles.json.z".into());
            let mut b = puzzle::bundle().clone();
            let bad: Vec<String> = b.puzzles.iter().filter(|p| p.check().is_err()).map(|p| p.id.clone()).collect();
            b.puzzles.retain(|p| !bad.contains(&p.id));
            for day in b.week.iter_mut() {
                day.retain(|id| !bad.contains(id));
            }
            std::fs::write(&out, puzzle::pack(&b)).expect("write");
            println!(
                "dropped {} ({}); {} left; week sizes {:?}",
                bad.len(),
                bad.join(" "),
                b.puzzles.len(),
                b.week.iter().map(|d| d.len()).collect::<Vec<_>>()
            );
        }
        Some("defend") => defend(args.get(1).map(|s| s.as_str())),
        Some("why") => {
            // where a puzzle's prefix or solution stops applying, and the engine's reason
            let p = puzzle::by_id(&args[1]).expect("no such puzzle");
            let mut g = match p.game.start() {
                Ok(g) => g,
                Err(e) => {
                    println!("start: {e}");
                    return;
                }
            };
            for (k, i) in p.game.inputs.iter().enumerate() {
                if let Err(e) = Replay::apply(&mut g, i) {
                    println!("prefix input {k} {i:?}: {e}");
                    for l in g.log.iter().rev().take(12).collect::<Vec<_>>().into_iter().rev() {
                        println!("   {}", l.text);
                    }
                    return;
                }
            }
            let mut g = p.position().unwrap();
            for (k, i) in p.solution.iter().enumerate() {
                if let Err(e) = Replay::apply(&mut g, i) {
                    println!("solution step {} {i:?}: {e}", k + 1);
                    println!("pending {:?}", g.pending_req());
                    for l in g.log.iter().rev().take(12).collect::<Vec<_>>().into_iter().rev() {
                        println!("   {}", l.text);
                    }
                    return;
                }
            }
            println!("applies; winner {:?}", g.winner);
        }
        Some("day") => {
            let d: i64 = args[1].parse().unwrap();
            let p = puzzle::daily(d).expect("no puzzle");
            println!("{}", p.id);
        }
        Some("show") => {
            let p = puzzle::by_id(&args[1]).expect("no such puzzle");
            let g = p.position().unwrap();
            println!(
                "{} · {} · {:?} · {} · depth {} · score {:.1}",
                p.id,
                p.title,
                p.level,
                p.goal(),
                p.depth,
                p.score
            );
            for (i, pl) in g.players.iter().enumerate() {
                println!(
                    "P{i} {} pts {} hand {:?}",
                    pl.name,
                    pl.points,
                    pl.hand.iter().map(|c| def(c.id).name).collect::<Vec<_>>()
                );
            }
            println!(
                "me {} active {} priority {:?} turn {} step {:?} chain {} pending {}",
                p.me,
                g.active,
                g.priority,
                g.turn_num,
                g.step,
                g.chain.len(),
                g.pending.is_some()
            );
            for i in &p.solution {
                println!("  {i:?}");
            }
        }
        _ => {
            eprintln!("mine <from> <to> <out.jsonl> | build <files...> [--out file] | check | show <id> | defend [id]")
        }
    }
}

/// How long the in-app defender (Medium and Hard one-turn puzzles) thinks at each of its decisions
/// along the solution, as the app calls it, and whether it picks the solution's reply.
fn defend(only: Option<&str>) {
    let b = puzzle::bundle();
    let mut all: Vec<f64> = vec![];
    let (mut same, mut diff) = (0, 0);
    for p in b.puzzles.iter().filter(|p| p.opp == Opp::Best && only.is_none_or(|o| p.id == o)) {
        let mut g = p.position().unwrap();
        let deadline = p.deadline(&g);
        let mut worst = 0.0f64;
        let mut n = 0;
        for i in &p.solution {
            let who = match i {
                rb_engine::replay::Input::Act { p, .. } | rb_engine::replay::Input::Ans { p, .. } => *p,
            };
            if who != p.me {
                let t0 = std::time::Instant::now();
                let r = puzzle::best_reply(&g, p.me, deadline, 3000);
                let dt = t0.elapsed().as_secs_f64();
                worst = worst.max(dt);
                all.push(dt);
                n += 1;
                if r.as_ref().is_some_and(|r| format!("{r:?}") == format!("{i:?}")) {
                    same += 1;
                } else {
                    diff += 1;
                }
            }
            if !puzzle::apply(&mut g, i) {
                println!("{}: the solution doesn't apply", p.id);
                break;
            }
        }
        println!("{} {:?}: {n} replies, worst {:.2} s", p.id, p.level, worst);
    }
    all.sort_by(|a, b| a.total_cmp(b));
    let q = |f: f64| all.get(((all.len() as f64 - 1.0) * f) as usize).copied().unwrap_or(0.0);
    println!("{} replies: median {:.2} s, 90% {:.2} s, max {:.2} s, total {:.0} s; same reply as the solution {same}, other {diff}", all.len(), q(0.5), q(0.9), q(1.0), all.iter().sum::<f64>());
}
