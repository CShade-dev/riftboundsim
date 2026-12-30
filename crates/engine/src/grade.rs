//! Move grading: how good each decision of a finished 1v1 game was, the way chess sites label moves.
//!
//! **Fair to the player:** a decision is judged on what they could know when they made it. Every
//! look-ahead plays in guessed worlds (`belief`: the opponent's hidden cards replaced by a guess
//! from public information, both decks reshuffled), never with the real hidden cards.
//!
//! For each decision (`judge`):
//! 1. list every legal option (`puzzle::choices`), and keep the best few by a quick look-ahead;
//! 2. play each on in the same guessed worlds and read off the win chance (`momentum::quick`);
//! 3. compare the move made with the best alternatives again, in *fresh* worlds. The best of ten
//!    estimates is always a lucky one, so a loss measured where the alternative was picked would
//!    call good moves mistakes;
//! 4. if that would earn a remark (good or bad), check it once more with stronger players.
//!
//! A move pays only for what it cost itself. It's read with the best of three continuations: the
//! AI's, what the player really did next, and the best line found from their *next* decision on.
//! So a turn is judged backwards (`judge_turn`): a play that only makes sense with the next one
//! isn't marked down, and an attack missed all turn is charged once, where the chance went.
//!
//! When a win is near, the puzzle solver looks for one this turn; its line competes like any other
//! option (it has to hold up in the guessed worlds, where the opponent may have an answer).
//!
//! What's lost is win chance (0.10 = ten points). `classify` turns it into a label.
//! `examples/gradecheck.rs` checks the grades against puzzles, AI levels and a second opinion.

use crate::ai::{self, AiParams, Level, Policy, SMART_CHOICES};
use crate::belief::{redeal, Rng};
use crate::game::{Action, Ans, Game, Mode, Phase, Req};
use crate::momentum;
use crate::puzzle;
use crate::replay::Input;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Grade {
    Brilliant,
    Great,
    Best,
    Excellent,
    Good,
    Inaccuracy,
    Mistake,
    Miss,
    Blunder,
    /// Only one thing to do. Not counted.
    Forced,
}
impl Grade {
    pub const ALL: [Grade; 10] = [
        Grade::Brilliant,
        Grade::Great,
        Grade::Best,
        Grade::Excellent,
        Grade::Good,
        Grade::Inaccuracy,
        Grade::Mistake,
        Grade::Miss,
        Grade::Blunder,
        Grade::Forced,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Grade::Brilliant => "Brilliant",
            Grade::Great => "Great",
            Grade::Best => "Best",
            Grade::Excellent => "Excellent",
            Grade::Good => "Good",
            Grade::Inaccuracy => "Inaccuracy",
            Grade::Mistake => "Mistake",
            Grade::Miss => "Miss",
            Grade::Blunder => "Blunder",
            Grade::Forced => "Forced",
        }
    }
    /// Worth a look because something better was there.
    pub fn is_bad(self) -> bool {
        matches!(self, Grade::Inaccuracy | Grade::Mistake | Grade::Miss | Grade::Blunder)
    }
    /// Worth a look because it was special.
    pub fn is_special(self) -> bool {
        matches!(self, Grade::Brilliant | Grade::Great)
    }
}

/// Win chance lost, up to which a move is Excellent, Good, an Inaccuracy, a Mistake.
pub const CUTS: [f32; 4] = [0.02, 0.05, 0.10, 0.20];
/// The next best move is at least this much worse: the move made was the one to find.
const ONLY_MOVE: f32 = 0.10;
/// Closer than this is as good as the best.
const TIE: f32 = 0.01;
/// Points from which a win this turn is looked for.
const NEAR: i32 = 5;
/// A position value given up on the spot (`ai::evaluate` points: a small unit, a card and some
/// runes) that makes a best move look wrong at first sight.
const GIVES_UP: f64 = 12.0;

/// One judged decision.
#[derive(Clone, Debug, PartialEq)]
pub struct Judged {
    /// the input's index in the replay (it was made at position `at`)
    pub at: usize,
    pub pi: usize,
    pub grade: Grade,
    /// the player's own win chance with the move made, and with the best alternative
    pub played: f32,
    pub other: f32,
    /// win chance lost, less what could be noise (0 when nothing better was found)
    pub loss: f32,
    /// the best alternative found (what to play instead when `loss` counts)
    pub alt: Option<Input>,
    /// worlds behind the final comparison
    pub worlds: u32,
}

/// How much work a decision gets.
#[derive(Clone, Copy, Debug)]
pub struct Depth {
    /// options kept after the quick look
    pub keep: usize,
    /// worlds to pick the best alternatives in
    pub pick: u32,
    /// fresh worlds to compare them with the move made in, at most
    pub check: u32,
    /// worlds for the second look with stronger players (0: none)
    pub confirm: u32,
    /// positions the solver may try when a win is near
    pub solve: u64,
    /// changes the guesses (for a second opinion)
    pub salt: u64,
}
impl Default for Depth {
    fn default() -> Self {
        Depth { keep: 10, pick: 16, check: 96, confirm: 64, solve: 20_000, salt: 0 }
    }
}
/// How many turns a look-ahead plays: this one and five more, like the Hard AI's.
const HORIZON: u32 = 6;

/// The options at a decision, the move made first. Empty when it isn't one that's judged: a pass on
/// your own spell, a concession.
pub fn options(g: &Game, made: &Input) -> Vec<Input> {
    let pi = made.player();
    let mut v: Vec<Input> = vec![];
    match made {
        Input::Act { a: Action::Concede, .. } => return v,
        Input::Act { a: Action::Mulligan(_), .. } => {
            let hand: Vec<u32> = g.players[pi].hand.iter().map(|c| c.uid).collect();
            let mut sets = vec![vec![]];
            for i in 0..hand.len() {
                sets.push(vec![hand[i]]);
                sets.extend((i + 1..hand.len()).map(|j| vec![hand[i], hand[j]]));
            }
            v.extend(sets.into_iter().map(|s| Input::Act { p: pi, a: Action::Mulligan(s) }));
        }
        Input::Act { a: Action::Pass, .. } if g.chain.last().is_some_and(|c| c.pi == pi) => return v,
        _ => v = puzzle::choices(g, pi),
    }
    let made_n = norm(made);
    v.retain(|x| norm(x) != made_n);
    v.insert(0, made.clone());
    v
}
/// The same choice written another way (units moved in another order) counts as the same.
fn norm(i: &Input) -> Input {
    let mut i = i.clone();
    match &mut i {
        Input::Act { a: Action::Move { uids, .. }, .. } => uids.sort_unstable(),
        Input::Act { a: Action::Mulligan(v), .. } | Input::Ans { a: Ans::Cards(v), .. } => v.sort_unstable(),
        Input::Ans { a: Ans::Assign(v), .. } => {
            v.retain(|x| x.1 > 0);
            v.sort_unstable();
        }
        _ => {}
    }
    i
}

/// A world `pi` could be in: like `ai::determinized`, also in the middle of a choice.
fn world(g: &Game, pi: usize, seed: u64) -> Game {
    let mut c = g.search_copy();
    for p in &mut c.players {
        p.human = false;
    }
    let foe = 1 - pi;
    let req = c.pending_req().cloned();
    let mut c = match c.pending.take() {
        None => return ai::determinized(&c, pi, seed),
        Some(mut pd) => {
            // answering plays the action again from before it: the guess goes there. Cards being
            // looked at stay where they are, or the choice itself would change
            let seen: Vec<u32> = match &req {
                Some(Req::PickCard { options, .. }) => options.clone(),
                _ => vec![],
            };
            let s = &mut *pd.snapshot;
            s.quiet = true;
            s.log = vec![];
            s.fx = vec![];
            for p in &mut s.players {
                p.human = false;
            }
            let mut r = Rng(seed ^ 0x67_7261_6465);
            let f = &s.players[foe];
            if f.hand.iter().chain(f.deck.iter()).any(|c| seen.contains(&c.uid)) {
                shuffle_rest(&mut s.players[foe].deck, &seen, &mut r);
            } else {
                redeal(s, foe, &mut r);
            }
            shuffle_rest(&mut s.players[pi].deck, &seen, &mut r);
            for p in &mut s.players {
                r.shuffle(&mut p.rune_deck);
            }
            c.pending = Some(pd);
            c
        }
    };
    c.quiet = true;
    c
}
/// Shuffle a deck but for the cards already seen (from the deepest of them up to the top).
fn shuffle_rest(deck: &mut [crate::game::Card], seen: &[u32], r: &mut Rng) {
    let (top, bottom) =
        (deck.iter().position(|c| seen.contains(&c.uid)), deck.iter().rposition(|c| seen.contains(&c.uid)));
    match (top, bottom) {
        (Some(a), Some(b)) => {
            // whichever end they're at
            if deck.len() - 1 - b <= a {
                shuffle(&mut deck[..a], r);
            } else {
                shuffle(&mut deck[b + 1..], r);
            }
        }
        _ => shuffle(deck, r),
    }
}
fn shuffle(v: &mut [crate::game::Card], r: &mut Rng) {
    for i in (1..v.len()).rev() {
        v.swap(i, (r.next() % (i as u64 + 1)) as usize);
    }
}

/// `pi`'s win chance at the end of a look-ahead.
fn read(g: &Game, pi: usize) -> f32 {
    if let Some(w) = g.winner {
        return if w == pi { 1.0 } else { 0.0 };
    }
    // a facedown card is still a card (else hiding one looks like losing it)
    let fd = |o: usize| {
        g.bfs.iter().flat_map(|b| [&b.facedown, &b.facedown2]).flatten().filter(|f| f.owner == o).count() as f64
    };
    let extra = AiParams::TUNED.ew[5] * (fd(0) - fd(1));
    let p = momentum::quick_with(g, extra);
    if pi == 0 {
        p
    } else {
        1.0 - p
    }
}

/// Play `first` in world `w`, then `line` (what the player really did next, as far as it still
/// applies), then both sides by `pol` to the horizon. None: the move can't be made there.
fn future(mut w: Game, pi: usize, first: &Input, line: &[Input], pol: &Policy) -> Option<f32> {
    let end = w.turn_num.max(1) + HORIZON - 1;
    let turn = w.turn_num;
    if !puzzle::apply(&mut w, first) {
        return None;
    }
    let mut line = line.iter().peekable();
    let mut steps = 0;
    while w.winner.is_none() && w.turn_num <= end && steps < 4000 {
        steps += 1;
        let mine = line.peek().is_some() && w.turn_num == turn && puzzle::actor(&w) == Some(pi);
        if mine && follow(&mut w, pi, &mut line) {
            continue;
        }
        if !ai::ai_step_with(&mut w, [pol, pol]) {
            break;
        }
    }
    Some(read(&w, pi))
}
/// The next step of the player's own line, if it fits here. False: the AI decides this one.
fn follow<'a>(w: &mut Game, pi: usize, line: &mut std::iter::Peekable<impl Iterator<Item = &'a Input>>) -> bool {
    if let Some(req) = w.pending_req() {
        let Some(Input::Ans { a, .. }) = line.peek() else { return false };
        if w.sanitize(req, a.clone()) != *a {
            return false;
        }
        let a = a.clone();
        line.next();
        return w.answer(pi, a).is_ok();
    }
    if w.is_open_main(pi) {
        // passes and answers from here on belonged to things that went another way
        while line.peek().is_some_and(|i| matches!(i, Input::Ans { .. } | Input::Act { a: Action::Pass, .. })) {
            line.next();
        }
    }
    let Some(Input::Act { a, .. }) = line.peek() else { return false };
    let ok = w.dispatch(pi, a.clone()).is_ok();
    if ok {
        line.next();
    } else if w.is_open_main(pi) {
        // the plan doesn't work here: the AI takes over for good
        for _ in line.by_ref() {}
    }
    ok
}

/// Mean and standard error of the paired differences.
#[derive(Clone, Copy, Default)]
struct Pair {
    n: f64,
    sum: f64,
    sq: f64,
    a: f64,
    b: f64,
}
impl Pair {
    fn add(&mut self, a: f32, b: f32) {
        let d = (b - a) as f64;
        self.n += 1.0;
        self.sum += d;
        self.sq += d * d;
        self.a += a as f64;
        self.b += b as f64;
    }
    fn mean(&self) -> f64 {
        self.sum / self.n.max(1.0)
    }
    fn err(&self) -> f64 {
        if self.n < 2.0 {
            return 1.0;
        }
        let m = self.mean();
        // (a floor: a handful of equal futures isn't certainty)
        (((self.sq / self.n - m * m).max(0.0) + 0.002) / (self.n - 1.0)).sqrt()
    }
}

/// The players of the look-aheads: Normal's heuristics with choices tried out, as in Hard's futures.
fn fast() -> Policy {
    Policy { threads: Some(1), ..Policy::with(AiParams { smart: SMART_CHOICES, ..AiParams::TUNED }) }
}

/// A line that wins this turn if the opponent has nothing, as `pi`'s own inputs.
fn win_now(g: &Game, pi: usize, seed: u64, budget: u64) -> Option<Vec<Input>> {
    if !g.is_open_main(pi) || g.players[pi].points < NEAR {
        return None;
    }
    let mut s = puzzle::Solver::new(pi, g.turn_num, puzzle::Opp::Passive, budget);
    s.natural = false;
    match s.solve(&world(g, pi, seed), 6) {
        puzzle::Found::Win(l) => Some(l.into_iter().filter(|x| x.player() == pi).collect()),
        _ => None,
    }
}

/// Judge one player's decisions `idx` (in order, all in one turn), last first. Calls `each` with
/// every one as it's done (None: it isn't a decision that's judged). False if `quit` said stop.
pub fn judge_turn(
    states: &[Game],
    inputs: &[Input],
    idx: &[usize],
    d: &Depth,
    quit: &dyn Fn() -> bool,
    each: &mut dyn FnMut(Option<Judged>),
) -> bool {
    let mut plan: Vec<Input> = vec![];
    for &i in idx.iter().rev() {
        let r = judge(states, inputs, i, &plan, d, quit);
        if quit() {
            return false;
        }
        match r {
            Some((j, best)) => {
                plan = best;
                each(Some(j));
            }
            None => {
                plan.insert(0, inputs[i].clone());
                each(None);
            }
        }
    }
    true
}

/// Judge input `i` of a game: `states[k]` is the position input `k` was made in, `plan` the best
/// line found from the player's next decision this turn. Returns the verdict and the best line
/// from here. None: not a decision that's judged, or `quit` said stop.
pub fn judge(
    states: &[Game],
    inputs: &[Input],
    i: usize,
    plan: &[Input],
    d: &Depth,
    quit: &dyn Fn() -> bool,
) -> Option<(Judged, Vec<Input>)> {
    let (g, made) = (states.get(i)?, inputs.get(i)?);
    if g.mode != Mode::Duel || g.winner.is_some() {
        return None;
    }
    let pi = made.player();
    let opts = options(g, made);
    if opts.is_empty() {
        return None;
    }
    let forced = Judged { at: i, pi, grade: Grade::Forced, played: 0.0, other: 0.0, loss: 0.0, alt: None, worlds: 0 };
    let with_made = |l: &[Input]| -> Vec<Input> { std::iter::once(made.clone()).chain(l.iter().cloned()).collect() };
    if opts.len() == 1 {
        return Some((forced, with_made(plan)));
    }
    let base = d.salt ^ g.seed ^ (g.log_n << 20) ^ ((i as u64) << 44) ^ pi as u64;
    let seed = |stage: u64, k: u32| base.wrapping_add(stage << 32).wrapping_add(k as u64 * 7919);
    // what the player really did next, this turn
    let line: Vec<Input> = (i + 1..inputs.len())
        .take_while(|&k| states.get(k).is_some_and(|s| s.turn_num == g.turn_num && s.winner.is_none()))
        .filter(|&k| inputs[k].player() == pi)
        .map(|k| inputs[k].clone())
        .collect();
    let line = if g.phase == Phase::Mulligan { vec![] } else { line };
    let plan = if g.phase == Phase::Mulligan || plan == line { vec![] } else { plan.to_vec() };
    // what the plain AI would do: always worth comparing, and what "obvious" means below
    let normal = match (made, g.pending_req()) {
        (Input::Act { .. }, _) => Input::Act { p: pi, a: ai::heuristic(g, pi, &AiParams::TUNED) },
        (_, Some(r)) => Input::Ans { p: pi, a: ai::ai_choose(g, r) },
        _ => return None,
    };

    // 1. a quick look at everything
    let mut keep: Vec<Input> = opts[1..].to_vec();
    if keep.len() > d.keep {
        let v: Vec<f64> = match made {
            Input::Act { a, .. } if !matches!(a, Action::Mulligan(_)) => {
                let acts: Vec<Action> = keep
                    .iter()
                    .filter_map(|x| if let Input::Act { a, .. } = x { Some(a.clone()) } else { None })
                    .collect();
                ai::one_ply(&world(g, pi, seed(0, 0)), pi, &AiParams { smart: SMART_CHOICES, ..AiParams::TUNED }, &acts)
            }
            _ => {
                let ws: Vec<Game> = (0..3).map(|k| world(g, pi, seed(0, k))).collect();
                keep.iter()
                    .map(|x| {
                        ws.iter().filter_map(|w| future(w.clone(), pi, x, &[], &fast())).map(|p| p as f64).sum::<f64>()
                    })
                    .collect()
            }
        };
        if quit() {
            return None;
        }
        let mut idx: Vec<usize> = (0..keep.len()).collect();
        idx.sort_by(|&a, &b| {
            let own = |k: usize| norm(&normal) == norm(&keep[k]);
            own(b).cmp(&own(a)).then(v[b].total_cmp(&v[a]))
        });
        idx.truncate(d.keep);
        keep = idx.into_iter().map(|k| keep[k].clone()).collect();
    }
    // an option is a first move and, for a win the solver found, the rest of the line
    let mut keep: Vec<(Input, Vec<Input>)> = keep.into_iter().map(|x| (x, vec![])).collect();
    if let Some(mut l) = win_now(g, pi, seed(5, 0), d.solve).filter(|l| !l.is_empty()) {
        let first = l.remove(0);
        // (the move made, when it starts that line, gets it as its plan further down)
        keep.push((first, l));
    }
    let solved = keep.last().filter(|x| !x.1.is_empty() && norm(&x.0) == norm(made)).map(|x| x.1.clone());
    if solved.is_some() {
        keep.pop();
    }

    // 2. the best alternatives, and which reading of the move made is the better one
    let pol = fast();
    let mut sum = vec![0.0f64; keep.len()];
    let mut bad = vec![false; keep.len()];
    // the ways to go on after the move made
    let lines: Vec<Vec<Input>> = std::iter::once(vec![])
        .chain([line, plan, solved.unwrap_or_default()].into_iter().filter(|l| !l.is_empty()))
        .collect();
    let mut on = vec![0.0f64; lines.len()];
    let half = (d.pick / 2).max(1);
    let mut live: Vec<usize> = (0..keep.len()).collect();
    for k in 0..d.pick {
        if quit() {
            return None;
        }
        let w = world(g, pi, seed(1, k));
        for &o in &live {
            match future(w.clone(), pi, &keep[o].0, &keep[o].1, &pol) {
                Some(p) => sum[o] += p as f64,
                None => bad[o] = true,
            }
        }
        live.retain(|&o| !bad[o]);
        for (x, l) in on.iter_mut().zip(&lines) {
            *x += future(w.clone(), pi, made, l, &pol).unwrap_or(0.0) as f64;
        }
        if k + 1 == half {
            // the better ones get the rest
            live.sort_by(|&a, &b| sum[b].total_cmp(&sum[a]));
            live.truncate(4);
        }
    }
    if live.is_empty() {
        return Some((forced, with_made(&plan_of(&lines, &on))));
    }
    live.sort_by(|&a, &b| sum[b].total_cmp(&sum[a]));
    live.truncate(2);
    let own = plan_of(&lines, &on);

    // 3. fresh worlds
    let mut pr = vec![Pair::default(); live.len()];
    let compare = |pr: &mut [Pair], k: u32, stage: u64, pol: &Policy| {
        let w = world(g, pi, seed(stage, k));
        let a = future(w.clone(), pi, made, &own, pol).unwrap_or(0.0);
        for (x, &o) in pr.iter_mut().zip(&live) {
            if let Some(b) = future(w.clone(), pi, &keep[o].0, &keep[o].1, pol) {
                x.add(a, b);
            }
        }
    };
    let lead = |pr: &[Pair]| (0..pr.len()).max_by(|&a, &b| pr[a].mean().total_cmp(&pr[b].mean())).unwrap_or(0);
    for k in 0..d.check {
        if quit() {
            return None;
        }
        compare(&mut pr, k, 2, &pol);
        if k >= 23 && k % 8 == 7 {
            let x = &pr[lead(&pr)];
            // clearly nothing to say, or clearly past the last cut
            if x.mean().abs() + 1.5 * x.err() < CUTS[0] as f64 || x.mean() - 2.5 * x.err() > CUTS[3] as f64 {
                break;
            }
        }
    }
    let mut b = lead(&pr);
    // 4. a remark needs a second look by stronger players
    let remark = |x: &Pair| x.mean() - x.err() >= CUTS[1] as f64 || -x.mean() - x.err() >= 0.04;
    if d.confirm > 0 && remark(&pr[b]) {
        let strong = Policy { threads: Some(1), ..Policy::quick(Level::Normal) };
        let mut p2 = vec![Pair::default(); live.len()];
        for k in 0..d.confirm {
            if quit() {
                return None;
            }
            compare(&mut p2, k, 3, &strong);
        }
        pr = p2;
        b = lead(&pr);
    }
    let x = pr[b];
    let (m, e) = (x.mean() as f32, x.err() as f32);
    let (played, other) = ((x.a / x.n) as f32, (x.b / x.n) as f32);
    let loss = (m - e).max(0.0);
    let up = -m - e;
    let obvious = opts.len() < 3 || norm(&normal) == norm(made);
    let grade = classify(m, loss, up, played, other, obvious, || gives_up(g, pi, made, seed(4, 0)));
    let (alt, rest) = keep[live[b]].clone();
    let best = if loss > 0.0 { std::iter::once(alt.clone()).chain(rest).collect() } else { with_made(&own) };
    Some((Judged { at: i, pi, grade, played, other, loss, alt: Some(alt), worlds: x.n as u32 }, best))
}
/// The continuation that did best.
fn plan_of(lines: &[Vec<Input>], on: &[f64]) -> Vec<Input> {
    // (ties go to the first)
    let mut b = 0;
    for k in 1..lines.len() {
        if on[k] > on[b] {
            b = k;
        }
    }
    lines[b].clone()
}

/// The label. `m`: how much better the best alternative looked; `loss`: win chance lost; `up`: how much better the move made is than everything else
/// (both less their margin of error); `obvious`: what anyone would play; `gives` says whether it gives something up at once.
fn classify(m: f32, loss: f32, up: f32, played: f32, other: f32, obvious: bool, gives: impl Fn() -> bool) -> Grade {
    if loss >= CUTS[2] {
        // a winning chance passed up in a game that's still there to play
        return if other >= 0.75 && played >= 0.4 {
            Grade::Miss
        } else if loss >= CUTS[3] {
            Grade::Blunder
        } else {
            Grade::Mistake
        };
    }
    if loss >= CUTS[1] {
        return Grade::Inaccuracy;
    }
    if loss >= CUTS[0] {
        return Grade::Good;
    }
    if loss > 0.0 || m > TIE {
        return Grade::Excellent;
    }
    // special moves have to matter: not when everything wins anyway, nor when nothing does
    if other < 0.9 && played > 0.15 {
        if up >= ONLY_MOVE / 2.0 && played >= 0.4 && gives() {
            return Grade::Brilliant;
        }
        if up >= ONLY_MOVE && !obvious {
            return Grade::Great;
        }
    }
    Grade::Best
}

/// Does the move leave its player's position worth clearly less once it has resolved?
fn gives_up(g: &Game, pi: usize, made: &Input, seed: u64) -> bool {
    if !matches!(made, Input::Act { a: Action::Play { .. } | Action::Move { .. } | Action::Ability { .. }, .. }) {
        return false;
    }
    let mut w = world(g, pi, seed);
    let before = ai::evaluate(&w, pi);
    if !puzzle::apply(&mut w, made) {
        return false;
    }
    let pol = fast();
    let mut n = 0;
    while w.winner.is_none() && (w.pending.is_some() || !w.chain.is_empty() || w.showdown.is_some()) && n < 200 {
        if !ai::ai_step_with(&mut w, [&pol, &pol]) {
            break;
        }
        n += 1;
    }
    w.winner.is_none() && before - ai::evaluate(&w, pi) >= GIVES_UP
}

/// A player's accuracy, 0 to 100: the average over their decisions of how little each gave away
/// (100 for the best move, about 66 for five points of win chance lost, 43 for ten, 18 for twenty:
/// steeper than chess sites, because most Riftbound decisions have several good answers and
/// everyone would sit in the high nineties). None without decisions.
pub fn accuracy(v: &[Judged], pi: usize) -> Option<f32> {
    let (mut sum, mut all) = (0.0, 0.0);
    for x in v.iter().filter(|x| x.pi == pi && x.grade != Grade::Forced) {
        // a move counts for more while the game is open than once it's as good as over
        let p = x.played.max(x.other).clamp(0.0, 1.0);
        let w = 0.1 + 4.0 * p * (1.0 - p) + x.loss;
        sum += w * (103.0 * (-8.0 * x.loss).exp() - 3.0).clamp(0.0, 100.0);
        all += w;
    }
    (all > 0.0).then(|| sum / all)
}
pub fn count(v: &[Judged], pi: usize, g: Grade) -> usize {
    v.iter().filter(|x| x.pi == pi && x.grade == g).count()
}

#[derive(Default)]
pub struct Shared {
    pub cancel: AtomicBool,
    /// in the game's order
    pub judged: Mutex<Vec<Judged>>,
    pub done: AtomicU32,
    pub of: AtomicU32,
    pub finished: AtomicBool,
}

/// Judge a whole game, `first`'s decisions before the other player's.
pub fn run(states: &[Game], inputs: &[Input], first: usize, d: &Depth, threads: usize, sh: &Shared) {
    let n = inputs.len().min(states.len());
    // a job: one player's decisions in one turn
    let mut jobs: Vec<Vec<usize>> = vec![];
    if states.first().is_some_and(|g| g.mode == Mode::Duel) {
        for pi in [first, 1 - first] {
            let mut turn = None;
            for i in (0..n).filter(|&i| inputs[i].player() == pi) {
                let t = Some((pi, states[i].turn_num));
                if turn != t {
                    turn = t;
                    jobs.push(vec![]);
                }
                jobs.last_mut().unwrap().push(i);
            }
        }
    }
    sh.of.store(jobs.iter().map(|j| j.len() as u32).sum(), Ordering::Relaxed);
    let next = AtomicU32::new(0);
    let quit = || sh.cancel.load(Ordering::Relaxed);
    let (jobs, next, quit) = (&jobs, &next, &quit);
    std::thread::scope(|s| {
        for _ in 0..threads.max(1) {
            // (a game can't be shared between threads: each gets its own copies)
            let mine: Vec<Game> = states.iter().map(|g| g.search_copy()).collect();
            s.spawn(move || loop {
                let k = next.fetch_add(1, Ordering::Relaxed) as usize;
                let Some(idx) = jobs.get(k) else { return };
                let go = judge_turn(&mine, inputs, idx, d, quit, &mut |j| {
                    if let Some(j) = j {
                        let mut v = sh.judged.lock().unwrap();
                        let at = v.partition_point(|x| x.at < j.at);
                        v.insert(at, j);
                    }
                    sh.done.fetch_add(1, Ordering::Relaxed);
                });
                if !go {
                    return;
                }
            });
        }
    });
    if !quit() {
        sh.finished.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::DeckId;
    use crate::replay::Replay;

    fn game(seed: u64) -> (Replay, Vec<Game>) {
        let mut r = Replay::new(&[DeckId::Jinx.list(), DeckId::Viktor.list()], ["You", "Opponent"], seed, None, 0);
        let mut g = r.start().unwrap();
        let pol = Policy::new(Level::Normal);
        while g.winner.is_none() && ai::ai_step_with(&mut g, [&pol, &pol]) {}
        r.finish(&g);
        let s = r.states().unwrap().0;
        (r, s)
    }
    fn small() -> Depth {
        Depth { keep: 4, pick: 4, check: 8, confirm: 0, solve: 500, salt: 0 }
    }
    fn all(s: &[Game], i: &[Input], threads: usize) -> Vec<Judged> {
        let sh = Shared::default();
        run(s, i, 0, &small(), threads, &sh);
        assert!(sh.finished.load(Ordering::Relaxed));
        assert_eq!(sh.done.load(Ordering::Relaxed), sh.of.load(Ordering::Relaxed));
        let v = sh.judged.lock().unwrap().clone();
        v
    }

    #[test]
    fn a_game_is_judged_the_same_whatever_the_threads() {
        let (r, s) = game(31);
        let v = all(&s, &r.inputs, 2);
        assert_eq!(v, all(&s, &r.inputs, 1));
        assert!(v.windows(2).all(|w| w[0].at < w[1].at), "in order, each once");
        assert!(v.iter().any(|x| x.pi == 0) && v.iter().any(|x| x.pi == 1));
        for x in &v {
            assert!(x.loss >= 0.0 && (0.0..=1.0).contains(&x.played));
            assert_eq!(x.pi, r.inputs[x.at].player());
            assert!(!x.grade.is_bad() || x.alt.is_some());
        }
        for p in 0..2 {
            assert!((0.0..=100.0).contains(&accuracy(&v, p).unwrap()));
        }
    }
    #[test]
    fn verdicts_never_use_the_hidden_cards() {
        let (r, s) = game(32);
        // the opponent's hand swapped with cards from its deck: nothing the player could see changes
        let i = (0..r.inputs.len())
            .find(|&i| {
                let g = &s[i];
                r.inputs[i].player() == 0 && g.is_open_main(0) && g.turn_num >= 4 && !g.players[1].hand.is_empty()
            })
            .unwrap();
        let mut t = s.clone();
        for g in &mut t[i..] {
            let p = &mut g.players[1];
            for k in 0..p.hand.len().min(p.deck.len()) {
                let (h, d) = (&mut p.hand[k], &mut p.deck[k]);
                std::mem::swap(&mut h.id, &mut d.id);
            }
        }
        let no = || false;
        let a = judge(&s, &r.inputs, i, &[], &small(), &no).unwrap();
        let b = judge(&t, &r.inputs, i, &[], &small(), &no).unwrap();
        assert_eq!(a, b);
    }
    #[test]
    fn giving_up_a_won_puzzle_is_marked_and_solving_it_is_not() {
        let d = Depth { check: 32, confirm: 0, ..Depth::default() };
        let no = || false;
        let mut bad = 0;
        // (points level or behind, so ending the turn really gives the win away)
        let close = |p: &&puzzle::Puzzle| {
            p.turns == 1 && p.position().is_ok_and(|g| g.is_open_main(p.me) && g.players[1 - p.me].points >= 7)
        };
        for p in puzzle::bundle().puzzles.iter().filter(close).take(4) {
            let g = p.position().unwrap();
            let quit = [Input::Act { p: p.me, a: Action::EndTurn }];
            let end = judge(std::slice::from_ref(&g), &quit, 0, &[], &d, &no).unwrap().0;
            bad += u32::from(end.grade.is_bad());
            let mut states = vec![g];
            for i in &p.solution {
                let mut c = states.last().unwrap().clone();
                assert!(puzzle::apply(&mut c, i));
                states.push(c);
            }
            let idx: Vec<usize> = (0..p.solution.len()).filter(|&i| p.solution[i].player() == p.me).collect();
            judge_turn(&states, &p.solution, &idx, &d, &no, &mut |j| {
                assert!(j.is_none_or(|j| !j.grade.is_bad()), "puzzle {}", p.id);
            });
        }
        assert!(bad >= 3, "{bad} of 4");
    }
    #[test]
    fn labels_follow_what_was_lost() {
        let l = |m: f32, up: f32, played: f32, other: f32, obvious: bool, gives: bool| {
            classify(m, m.max(0.0), up, played, other, obvious, || gives)
        };
        assert_eq!(l(0.0, 0.0, 0.5, 0.5, false, false), Grade::Best);
        assert_eq!(l(0.015, 0.0, 0.5, 0.515, false, false), Grade::Excellent);
        assert_eq!(l(0.03, 0.0, 0.5, 0.53, false, false), Grade::Good);
        assert_eq!(l(0.07, 0.0, 0.5, 0.57, false, false), Grade::Inaccuracy);
        assert_eq!(l(0.15, 0.0, 0.5, 0.65, false, false), Grade::Mistake);
        assert_eq!(l(0.15, 0.0, 0.65, 0.8, false, false), Grade::Miss);
        assert_eq!(l(0.5, 0.0, 0.3, 0.8, false, false), Grade::Blunder);
        assert_eq!(l(-0.2, 0.15, 0.7, 0.5, false, false), Grade::Great);
        assert_eq!(l(-0.2, 0.15, 0.7, 0.5, true, false), Grade::Best, "anyone would play it");
        assert_eq!(l(-0.2, 0.15, 0.7, 0.5, true, true), Grade::Brilliant);
        assert_eq!(l(-0.05, 0.04, 1.0, 0.95, false, true), Grade::Best, "everything wins");
    }
}
