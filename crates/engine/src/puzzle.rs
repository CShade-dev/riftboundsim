//! Puzzles: a position from a real game where one side can force a win by a deadline (the end of
//! this turn, or of their next one), and the solver that proves it.
//!
//! A puzzle is stored as the game that led to it (a `Replay` cut at the position), so it rebuilds
//! exactly; `position()` then applies the puzzle's own setup (an Easy puzzle's opponent has no
//! cards). The solver tries every legal choice for the solving side (`choices`: each play with each
//! set of targets and extra costs, each move of each group of units, abilities, hides, every answer
//! to a prompt) and, depending on `Opp`, either lets the opponent do nothing, every reply it has
//! (a forced win must beat all of them), or what the Normal AI would do.
//!
//! The daily schedule: Monday and Tuesday are Easy one-turn puzzles (the opponent has nothing),
//! Wednesday and Thursday Medium and Friday Hard one-turn puzzles (their hand face up, best reply),
//! Saturday Medium and Sunday Hard two-turn puzzles (the Normal AI plays its turn in between).

use crate::ai::{self, Policy};
use crate::game::*;
use crate::replay::{Input, Recorder, Replay};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Write as _;

/// What the opponent does while the solver (or the player) looks for the win.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Opp {
    /// Nothing: no cards, passes, answers its prompts the obvious way.
    Passive,
    /// Every reply it has during your turn; the line must beat each one.
    Best,
    /// The Normal AI, on its own turn and during yours.
    Ai,
}

// ============================================================================ choices

/// Whoever has to act now: a prompt's player, else the player with priority.
pub fn actor(g: &Game) -> Option<usize> {
    if g.winner.is_some() {
        return None;
    }
    if let Some(r) = g.pending_req() {
        return Some(r.player());
    }
    if g.phase == Phase::Mulligan {
        return (0..g.players.len()).find(|&i| !g.mull[i]);
    }
    g.priority
}

/// Apply an input; false if it's illegal.
pub fn apply(g: &mut Game, i: &Input) -> bool {
    Replay::apply(g, i).is_ok()
}

/// Every choice `pi` has right now, in a useful order: moves (how battlefields are won), plays,
/// abilities, hides, then passing or ending the turn. Answers to a prompt when one is up.
pub fn choices(g: &Game, pi: usize) -> Vec<Input> {
    let act = |a: Action| Input::Act { p: pi, a };
    if let Some(req) = g.pending_req() {
        if req.player() != pi {
            return vec![];
        }
        return answers(g, req).into_iter().map(|a| Input::Ans { p: pi, a }).collect();
    }
    if !g.has_priority(pi) {
        return vec![];
    }
    let open = g.is_open_main(pi);
    let mut v: Vec<Input> = vec![];
    if !open {
        v.push(act(Action::Pass));
    }
    if open {
        let ready = g.movable_units(pi);
        let mut dests: Vec<Dest> = (0..g.bfs.len()).map(Dest::Bf).collect();
        dests.push(Dest::Base);
        for d in dests {
            let us: Vec<u32> = ready.iter().copied().filter(|&u| g.can_move_to(u, d)).collect();
            for s in groups(&us) {
                v.push(act(Action::Move { uids: s, dest: d }));
            }
        }
    }
    for c in ai::playables(g, pi) {
        for a in play_variants(&c) {
            v.push(act(a));
        }
    }
    let p = &g.players[pi];
    let mut srcs = vec![p.legend.uid];
    srcs.extend(g.units().iter().filter(|u| u.ctrl == pi).map(|u| u.uid));
    srcs.extend(p.gear.iter().map(|x| x.uid));
    for s in srcs {
        for e in g.abilities_of(s) {
            if e.ab.mana {
                continue;
            }
            let Ok(tg) = g.ability_info(pi, &e) else { continue };
            for targets in target_sets(tg.as_ref()) {
                v.push(act(Action::Ability { payer: e.payer, src: e.src, idx: e.idx, targets }));
            }
        }
    }
    if open {
        for c in &p.hand {
            if let Ok(bfs) = g.hide_info(pi, c) {
                for bf in bfs {
                    v.push(act(Action::Hide { uid: c.uid, bf }));
                }
            }
        }
        v.push(act(Action::EndTurn));
    }
    v
}

/// Groups of units to move together: every group of up to four units; with more, each one alone,
/// all of them, and all but one.
fn groups(us: &[u32]) -> Vec<Vec<u32>> {
    if us.is_empty() {
        return vec![];
    }
    if us.len() <= 4 {
        let mut out: Vec<Vec<u32>> = (1u32..(1 << us.len()))
            .map(|m| us.iter().enumerate().filter(|(i, _)| m & (1 << i) != 0).map(|(_, &u)| u).collect())
            .collect();
        // bigger groups first: all-in is the usual winning move
        out.sort_by_key(|s: &Vec<u32>| std::cmp::Reverse(s.len()));
        return out;
    }
    let mut out = vec![us.to_vec()];
    for i in 0..us.len() {
        let mut s = us.to_vec();
        s.remove(i);
        out.push(s);
    }
    for &u in us {
        out.push(vec![u]);
    }
    out
}

/// Each way to choose targets: every set of `min..=n` options (at most 40).
fn target_sets(tg: Option<&TgInfo>) -> Vec<Vec<u32>> {
    let Some(t) = tg else { return vec![vec![]] };
    let mut out = vec![];
    for k in (t.min..=t.n.min(t.options.len())).rev() {
        combos(&t.options, k, &mut vec![], 0, &mut out);
        if out.len() >= 40 {
            break;
        }
    }
    out.truncate(40);
    if out.is_empty() {
        out.push(vec![]);
    }
    out
}
fn combos(xs: &[u32], k: usize, cur: &mut Vec<u32>, from: usize, out: &mut Vec<Vec<u32>>) {
    if out.len() >= 40 {
        return;
    }
    if cur.len() == k {
        out.push(cur.clone());
        return;
    }
    for i in from..xs.len() {
        cur.push(xs[i]);
        combos(xs, k, cur, i + 1, out);
        cur.pop();
    }
}

/// Each way to play a card: its targets, where it goes, what it sacrifices, accelerated or not,
/// with or without its optional extra cost (at most 48).
fn play_variants(c: &ai::Playable) -> Vec<Action> {
    let info = &c.info;
    let locs: Vec<Option<Dest>> = match &info.locs {
        Some(l) if !l.is_empty() => l.iter().map(|d| Some(*d)).collect(),
        _ => vec![None],
    };
    let sacs: Vec<Option<u32>> = match &info.sac {
        Some(s) if !s.is_empty() => s.iter().map(|u| Some(*u)).collect(),
        _ => vec![None],
    };
    let accels: Vec<bool> = if info.can_accel { vec![false, true] } else { vec![false] };
    let mut discounts: Vec<(bool, Option<u32>)> = vec![];
    if !info.must_discount {
        discounts.push((false, None));
    }
    if info.can_discount {
        if info.discard_opts.is_empty() {
            discounts.push((true, None));
        } else {
            for &d in &info.discard_opts {
                discounts.push((true, Some(d)));
            }
        }
    }
    if discounts.is_empty() {
        discounts.push((false, None));
    }
    let mut out = vec![];
    for targets in target_sets(info.tg.as_ref()) {
        for &loc in &locs {
            for &sac in &sacs {
                for &accelerate in &accels {
                    for &(discount, discard_uid) in &discounts {
                        out.push(Action::Play {
                            uid: if c.from_hidden.is_some() { None } else { Some(c.card.uid) },
                            from_hidden: c.from_hidden,
                            loc,
                            targets: targets.clone(),
                            accelerate,
                            discount,
                            discard_uid,
                            sac,
                        });
                        if out.len() >= 48 {
                            return out;
                        }
                    }
                }
            }
        }
    }
    out
}

/// Every answer to a prompt (the AI's own answer first).
fn answers(g: &Game, req: &Req) -> Vec<Ans> {
    let first = ai::ai_choose(g, req);
    let mut v: Vec<Ans> = match req {
        Req::Discard { p, n, .. } => {
            let hand: Vec<u32> = g.players[*p].hand.iter().map(|c| c.uid).collect();
            let mut o = vec![];
            combos(&hand, (*n).min(hand.len()), &mut vec![], 0, &mut o);
            o.into_iter().map(Ans::Cards).collect()
        }
        Req::YesNo { .. } => vec![Ans::Bool(true), Ans::Bool(false)],
        Req::PickUnit { options, optional, .. } | Req::PickCard { options, optional, .. } => {
            let mut o: Vec<Ans> = options.iter().map(|&u| Ans::Uid(Some(u))).collect();
            if *optional {
                o.push(Ans::Uid(None));
            }
            o
        }
        Req::PickLoc { options, .. } => options.iter().map(|&d| Ans::Loc(d)).collect(),
        Req::Mode { options, .. } => (0..options.len()).map(Ans::Mode).collect(),
        Req::Assign { list, total, .. } => assignments(list, *total).into_iter().map(Ans::Assign).collect(),
    };
    v.retain(|a| *a != first);
    v.insert(0, first);
    v
}

/// Ways to assign combat damage: lethal to each unit in turn, in every order (up to 24 orders);
/// whatever's left goes to the last one. The engine rejects orders the rules don't allow.
fn assignments(list: &[AssignEntry], total: i32) -> Vec<Vec<(u32, i32)>> {
    let n = list.len();
    if n == 0 {
        return vec![vec![]];
    }
    let mut orders: Vec<Vec<usize>> = vec![];
    permute(&mut (0..n).collect::<Vec<_>>(), 0, &mut orders);
    orders.truncate(24);
    let mut out: Vec<Vec<(u32, i32)>> = vec![];
    for o in orders {
        let mut left = total;
        let mut a: Vec<(u32, i32)> = list.iter().map(|e| (e.uid, 0)).collect();
        for &i in &o {
            let give = list[i].lethal.max(0).min(left);
            a[i].1 += give;
            left -= give;
        }
        if left > 0 {
            a[*o.last().unwrap()].1 += left;
        }
        if !out.contains(&a) {
            out.push(a);
        }
    }
    out
}
fn permute(xs: &mut Vec<usize>, k: usize, out: &mut Vec<Vec<usize>>) {
    if out.len() >= 24 {
        return;
    }
    if k == xs.len() {
        out.push(xs.clone());
        return;
    }
    for i in k..xs.len() {
        xs.swap(k, i);
        permute(xs, k + 1, out);
        xs.swap(k, i);
    }
}

/// What the Normal AI does next, as the input it makes (and the game with it done).
pub fn ai_input(g: &mut Game, pol: &Policy) -> Option<Vec<Input>> {
    g.rec = Recorder::default();
    g.rec.start();
    let ok = ai::ai_step_with(g, [pol, pol]);
    let made = g.rec.inputs().to_vec();
    g.rec = Recorder::default();
    if ok && !made.is_empty() {
        Some(made)
    } else {
        None
    }
}

/// An opponent who does nothing: answers its prompts the obvious way and passes.
fn passive_input(g: &Game, pi: usize) -> Input {
    match g.pending_req() {
        Some(r) if r.player() == pi => Input::Ans { p: pi, a: ai::ai_choose(g, r) },
        _ => Input::Act { p: pi, a: Action::Pass },
    }
}

// ============================================================================ the solver

/// A position's identity for the search: everything that decides what can still happen this turn.
/// (Two positions that only differ in something left out here may be merged: that can only hide a
/// win, never invent one, since every win is a real line that gets checked.)
pub fn fingerprint(g: &Game) -> u64 {
    let mut s = String::with_capacity(2048);
    let _ = write!(s, "{}|{:?}|{:?}|{:?}|{}|{:?}|", g.turn_num, g.step, g.priority, g.active, g.passes, g.scored);
    for p in &g.players {
        let _ = write!(
            s,
            "P{} {} {} {} {:?} {:?} {} {} {}|",
            p.points, p.xp, p.pool_e, p.pool_p, p.pool_dom, p.once, p.next_less, p.next_unit_ready, p.hidden_played
        );
        for c in &p.hand {
            let _ = write!(s, "h{},", c.uid);
        }
        for r in &p.runes {
            let _ = write!(s, "r{:?},", r);
        }
        let _ = write!(s, "L{:?}|D{}|T{}|B{}|", p.legend, p.deck.len(), p.trash.len(), p.banished.len());
        for u in &p.base {
            let _ = write!(s, "u{:?},", u);
        }
        for x in &p.gear {
            let _ = write!(s, "g{:?},", x);
        }
        if let Some(c) = &p.champion {
            let _ = write!(s, "c{},", c.uid);
        }
    }
    for b in &g.bfs {
        let _ = write!(s, "F{:?}|", b);
    }
    let _ = write!(s, "C{:?}|S{:?}|Q{}|", g.chain, g.showdown, g.trig_q.len());
    if let Some(p) = &g.pending {
        let _ = write!(s, "R{:?}{:?}", p.req, p.answers);
    }
    let _ = write!(s, "{:?}{:?}{:?}", g.granted_acts, g.double_dmg, g.ksante);
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// What a search found.
#[derive(Clone, Debug)]
pub enum Found {
    /// A forced win: the inputs from the position to the win (both sides').
    Win(Vec<Input>),
    /// No win within the depth searched.
    No,
    /// Ran out of budget.
    Unknown,
}

enum R {
    Win(Vec<Input>),
    No,
    Cut,
}

/// The deepest a line may go in steps (choices and replies, passes included).
const MAX_PLY: u32 = 60;

/// A depth-first search for a forced win.
pub struct Solver {
    pub me: usize,
    /// The last turn number the win can come on.
    pub deadline: u32,
    pub opp: Opp,
    /// Positions to try before giving up.
    pub budget: u64,
    pub nodes: u64,
    /// The opponent had a real choice somewhere (more than one reply).
    pub saw_reply: bool,
    /// Order the opponent's replies the way the Normal AI would pick them (so a shown solution has
    /// it doing the natural thing). Off for quick checks, where order doesn't matter.
    pub natural: bool,
    /// Give up at this time.
    pub until: Option<std::time::Instant>,
    fails: HashMap<u64, u32>,
    normal: Policy,
    over: bool,
}

impl Solver {
    pub fn new(me: usize, deadline: u32, opp: Opp, budget: u64) -> Solver {
        Solver {
            me,
            deadline,
            opp,
            budget,
            nodes: 0,
            saw_reply: false,
            natural: true,
            until: None,
            fails: HashMap::new(),
            normal: Policy::default(),
            over: false,
        }
    }
    /// The same, giving up after `secs` seconds.
    pub fn limited(mut self, secs: f64) -> Solver {
        self.until = Some(std::time::Instant::now() + std::time::Duration::from_secs_f64(secs));
        self
    }

    /// Search with growing depth (decisions of `me`, not counting passes and prompt answers) up to `max_depth`.
    pub fn solve(&mut self, g: &Game, max_depth: u32) -> Found {
        let mut root = g.clone();
        root.log.clear();
        root.fx.clear();
        for d in 1..=max_depth {
            match self.node(root.clone(), d, 0) {
                R::Win(l) => return Found::Win(l),
                R::No => return Found::No,
                R::Cut => {
                    if self.over {
                        return Found::Unknown;
                    }
                }
            }
        }
        if self.over {
            Found::Unknown
        } else {
            Found::No
        }
    }

    fn spend(&mut self) -> bool {
        self.nodes += 1;
        if self.nodes > self.budget
            || (self.nodes.is_multiple_of(64) && self.until.is_some_and(|u| std::time::Instant::now() > u))
        {
            self.over = true;
        }
        self.over
    }

    fn node(&mut self, mut g: Game, depth: u32, ply: u32) -> R {
        // free steps (passes, answers) that never settle: give up on the line
        if ply > MAX_PLY {
            return R::No;
        }
        let mut pre: Vec<Input> = vec![];
        // the opponent's forced or chosen steps, until it's our choice or the game is decided
        loop {
            if let Some(w) = g.winner {
                return if g.same_team(w, self.me) { R::Win(pre) } else { R::No };
            }
            if g.turn_num > self.deadline {
                return R::No;
            }
            let Some(a) = actor(&g) else { return R::No };
            if g.same_team(a, self.me) && a == self.me {
                break;
            }
            if self.spend() {
                return R::Cut;
            }
            if g.active != self.me || self.opp == Opp::Ai {
                match ai_input(&mut g, &self.normal) {
                    Some(mut i) => pre.append(&mut i),
                    None => return R::No,
                }
                continue;
            }
            match self.opp {
                Opp::Passive => {
                    let i = passive_input(&g, a);
                    if !apply(&mut g, &i) {
                        return R::No;
                    }
                    pre.push(i);
                }
                _ => {
                    return match self.reply(g, a, depth, ply) {
                        R::Win(mut l) => {
                            pre.append(&mut l);
                            R::Win(pre)
                        }
                        r => r,
                    }
                }
            }
        }
        let prompting = g.pending.is_some();
        if !prompting && depth == 0 {
            return R::Cut;
        }
        let key = fingerprint(&g);
        if self.fails.get(&key).is_some_and(|&d| d >= depth) {
            return R::No;
        }
        let mut cs = choices(&g, self.me);
        // the last turn: ending it can't win
        if g.turn_num >= self.deadline {
            cs.retain(|c| !matches!(c, Input::Act { a: Action::EndTurn, .. }));
        }
        let mut cut = false;
        for c in cs {
            if self.spend() {
                return R::Cut;
            }
            let mut ch = g.clone();
            if !apply(&mut ch, &c) {
                continue;
            }
            let cost = match &c {
                Input::Act { a: Action::Pass, .. } | Input::Ans { .. } => 0,
                _ => 1,
            };
            if cost > depth {
                cut = true;
                continue;
            }
            match self.node(ch, depth - cost, ply + 1) {
                R::Win(mut l) => {
                    pre.push(c);
                    pre.append(&mut l);
                    return R::Win(pre);
                }
                R::No => {}
                R::Cut => {
                    cut = true;
                    if self.over {
                        return R::Cut;
                    }
                }
            }
        }
        if cut {
            return R::Cut;
        }
        self.fails.insert(key, depth);
        R::No
    }

    /// The opponent's choice during our turn: every reply must still lose for them. The line kept
    /// is the one where they do what the Normal AI would (so the shown solution is the natural one).
    fn reply(&mut self, g: Game, a: usize, depth: u32, ply: u32) -> R {
        let mut opts = choices(&g, a);
        if self.natural {
            let mut pref = g.clone();
            if let Some(p) = ai_input(&mut pref, &self.normal).and_then(|v| v.into_iter().next()) {
                opts.retain(|x| *x != p);
                opts.insert(0, p);
            }
        }
        if opts.len() > 1 {
            self.saw_reply = true;
        }
        let mut line: Option<Vec<Input>> = None;
        let mut cut = false;
        let mut any = false;
        for c in opts {
            if self.spend() {
                return R::Cut;
            }
            let mut ch = g.clone();
            if !apply(&mut ch, &c) {
                continue;
            }
            any = true;
            match self.node(ch, depth, ply + 1) {
                R::No => return R::No,
                R::Cut => {
                    cut = true;
                    if self.over {
                        return R::Cut;
                    }
                }
                R::Win(l) => {
                    if line.is_none() {
                        let mut v = vec![c];
                        v.extend(l);
                        line = Some(v);
                    }
                }
            }
        }
        if cut {
            return R::Cut;
        }
        if !any {
            return R::No;
        }
        match line {
            Some(l) => R::Win(l),
            None => R::No,
        }
    }
}

/// Can `me` force a win by `deadline` from here? (A fresh solver each call.)
pub fn forced_win(g: &Game, me: usize, deadline: u32, opp: Opp, budget: u64, max_depth: u32) -> Found {
    Solver::new(me, deadline, opp, budget).solve(g, max_depth)
}
/// The same, giving up after `secs` seconds.
pub fn forced_win_limited(
    g: &Game,
    me: usize,
    deadline: u32,
    opp: Opp,
    budget: u64,
    max_depth: u32,
    secs: f64,
) -> Found {
    Solver::new(me, deadline, opp, budget).limited(secs).solve(g, max_depth)
}

/// The opponent's reply in a Best puzzle: one that leaves `me` without a forced win this turn if
/// there is one (each tried with `budget`, all of them within about two seconds), else what the
/// Normal AI would do.
pub fn best_reply(g: &Game, me: usize, deadline: u32, budget: u64) -> Option<Input> {
    let a = actor(g)?;
    let mut pref = g.clone();
    let normal = ai_input(&mut pref, &Policy::default()).and_then(|v| v.into_iter().next());
    let mut opts = choices(g, a);
    if let Some(p) = &normal {
        opts.retain(|x| x != p);
        opts.insert(0, p.clone());
    }
    let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
    for c in &opts {
        if std::time::Instant::now() > until {
            break;
        }
        let mut ch = g.clone();
        if !apply(&mut ch, c) {
            continue;
        }
        let mut s = Solver::new(me, deadline, Opp::Best, budget);
        s.natural = false;
        s.until = Some(until);
        if matches!(s.solve(&ch, 8), Found::No) {
            return Some(c.clone());
        }
    }
    normal.or_else(|| opts.into_iter().next())
}

// ============================================================================ puzzles

/// Easy, Medium or Hard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
pub enum Level {
    Easy,
    Medium,
    Hard,
}
impl Level {
    pub const ALL: [Level; 3] = [Level::Easy, Level::Medium, Level::Hard];
    pub fn name(self) -> &'static str {
        match self {
            Level::Easy => "Easy",
            Level::Medium => "Medium",
            Level::Hard => "Hard",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Puzzle {
    pub id: String,
    /// The game up to the position.
    pub game: Replay,
    /// The side you play.
    pub me: usize,
    /// 1: win this turn; 2: win by the end of your next turn.
    pub turns: u32,
    pub opp: Opp,
    /// From the position to the win, both sides' inputs.
    pub solution: Vec<Input>,
    /// Your decisions in the solution (moves, plays, abilities; not passes or answers).
    pub depth: u32,
    pub level: Level,
    /// How hard it rated (higher is harder), for ordering within a level.
    pub score: f32,
    /// "Jinx vs Viktor".
    pub title: String,
}

impl Puzzle {
    /// The position: the game replayed to the cut, then the puzzle's setup.
    pub fn position(&self) -> Result<Game, String> {
        let mut g = self.game.start()?;
        for (k, i) in self.game.inputs.iter().enumerate() {
            if Replay::apply(&mut g, i).is_err() {
                return Err(format!("puzzle {}: input {} no longer applies", self.id, k + 1));
            }
        }
        if self.opp == Opp::Passive {
            empty_hand(&mut g, 1 - self.me);
        }
        for (i, p) in g.players.iter_mut().enumerate() {
            p.human = i == self.me;
        }
        g.log.clear();
        g.fx.clear();
        Ok(g)
    }
    /// The last turn number the win can come on, from the position.
    pub fn deadline(&self, g: &Game) -> u32 {
        g.turn_num + 2 * (self.turns - 1)
    }
    /// The goal as a line: "Win this turn" or "Win by the end of your next turn".
    pub fn goal(&self) -> &'static str {
        if self.turns == 1 {
            "Win this turn"
        } else {
            "Win by the end of your next turn"
        }
    }
    /// Check the stored solution still wins from the position.
    pub fn check(&self) -> Result<(), String> {
        let mut g = self.position()?;
        for (k, i) in self.solution.iter().enumerate() {
            if !apply(&mut g, i) {
                return Err(format!("puzzle {}: solution step {} no longer applies", self.id, k + 1));
            }
        }
        if g.winner == Some(self.me) {
            Ok(())
        } else {
            Err(format!("puzzle {}: the solution no longer wins", self.id))
        }
    }
}

/// An Easy puzzle's opponent has no cards: its hand and its facedown cards go to the bottom of its deck.
pub fn empty_hand(g: &mut Game, pi: usize) {
    let hand = std::mem::take(&mut g.players[pi].hand);
    g.players[pi].deck.extend(hand);
    for b in 0..g.bfs.len() {
        for slot in [true, false] {
            let f = if slot { &mut g.bfs[b].facedown } else { &mut g.bfs[b].facedown2 };
            if f.as_ref().is_some_and(|f| f.owner == pi) {
                let c = f.take().unwrap().card;
                g.players[pi].deck.push(c);
            }
        }
    }
}

/// The puzzles that come with the app, and which go on which weekday.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Bundle {
    pub puzzles: Vec<Puzzle>,
    /// Monday to Sunday: puzzle ids in the order they come up.
    pub week: Vec<Vec<String>>,
}

static BUNDLE: std::sync::OnceLock<Bundle> = std::sync::OnceLock::new();
/// The bundled puzzles (data/puzzles.json.z: the JSON, deflated).
pub fn bundle() -> &'static Bundle {
    BUNDLE.get_or_init(|| {
        let read = |z: &[u8]| -> Option<Bundle> {
            serde_json::from_slice(&miniz_oxide::inflate::decompress_to_vec(z).ok()?).ok()
        };
        crate::content::get()
            .and_then(|o| o.puzzles)
            .and_then(read)
            .or_else(|| read(include_bytes!("../data/puzzles.json.z")))
            .unwrap_or_default()
    })
}
/// Write a bundle the way `bundle()` reads it.
pub fn pack(b: &Bundle) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec(serde_json::to_string(b).unwrap_or_default().as_bytes(), 9)
}
pub fn by_id(id: &str) -> Option<&'static Puzzle> {
    bundle().puzzles.iter().find(|p| p.id == id)
}

/// What each weekday asks for (Monday first): turns, opponent, level.
pub const WEEK: [(u32, Opp, Level); 7] = [
    (1, Opp::Passive, Level::Easy),
    (1, Opp::Passive, Level::Easy),
    (1, Opp::Best, Level::Medium),
    (1, Opp::Best, Level::Medium),
    (1, Opp::Best, Level::Hard),
    (2, Opp::Ai, Level::Medium),
    (2, Opp::Ai, Level::Hard),
];
pub const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

/// Day numbers count from the first daily puzzle, Monday 7 December 2026 (day 0).
pub fn day_of(y: i32, m: u32, d: u32) -> i64 {
    days_from_civil(y, m, d) - days_from_civil(2026, 12, 7)
}
/// The date of a day number.
pub fn date_of(day: i64) -> (i32, u32, u32) {
    civil_from_days(day + days_from_civil(2026, 12, 7))
}
/// 0 = Monday.
pub fn weekday(day: i64) -> usize {
    day.rem_euclid(7) as usize
}
/// The puzzle for a day (None before the first day or with nothing bundled for its weekday).
pub fn daily(day: i64) -> Option<&'static Puzzle> {
    if day < 0 {
        return None;
    }
    let ids = bundle().week.get(weekday(day))?;
    if ids.is_empty() {
        return None;
    }
    by_id(&ids[(day / 7) as usize % ids.len()])
}

// (Howard Hinnant's date algorithms)
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y } as i64;
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((yoe + era * 400 + if m <= 2 { 1 } else { 0 }) as i32, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn days_and_weekdays() {
        assert_eq!(day_of(2026, 12, 7), 0);
        assert_eq!(weekday(0), 0, "7 Dec 2026 is a Monday");
        assert_eq!(day_of(2026, 12, 13), 6);
        assert_eq!(weekday(day_of(2026, 12, 13)), 6, "13 Dec 2026 is a Sunday");
        assert_eq!(day_of(2027, 1, 1), 25);
        assert_eq!(date_of(25), (2027, 1, 1));
        assert_eq!(date_of(day_of(2028, 2, 29)), (2028, 2, 29));
    }
    /// Every puzzle that comes with the app still sets up and its solution still wins (a rules
    /// change that breaks one shows here), and every weekday's list names real puzzles.
    #[test]
    fn every_bundled_puzzle_still_wins() {
        let b = bundle();
        let bad: Vec<String> = b.puzzles.iter().filter_map(|p| p.check().err()).collect();
        assert!(bad.is_empty(), "{} of {} puzzles broken: {:?}", bad.len(), b.puzzles.len(), &bad[..bad.len().min(5)]);
        assert_eq!(b.week.len(), 7);
        for (d, ids) in b.week.iter().enumerate() {
            for id in ids {
                let p = by_id(id).unwrap_or_else(|| panic!("{} lists {id}, which isn't bundled", WEEKDAYS[d]));
                let (turns, opp, _) = WEEK[d];
                assert_eq!((p.turns, p.opp), (turns, opp), "{id} on {}", WEEKDAYS[d]);
            }
        }
        for p in &b.puzzles {
            assert!(p.depth >= 2, "{}: a puzzle needs at least two decisions", p.id);
        }
    }
}
