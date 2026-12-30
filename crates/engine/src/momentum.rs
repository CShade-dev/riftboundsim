//! Who was ahead, and when: the win chance at each point of a finished 1v1 game, for the replay
//! viewer's graph and the post-game recap.
//!
//! Both hands (and facedown cards) are the real ones, so this says who was really ahead, not what
//! either player could have known. What's still to come isn't known: both decks and rune decks are
//! reshuffled for every try, so a lucky draw shows up as a jump when it's drawn, not before.
//!
//! The estimate at a position mixes two things: `quick`, a reading of the board fitted on finished
//! games, and tries: the game played on from there by the AI on both sides. The reading counts as
//! `PRIOR` tries, so few tries give a steady number and many let the tries decide.
//! `examples/momcheck.rs` fits the reading and checks the numbers against how games ended.

use crate::ai::{self, Level, Policy};
use crate::belief::Rng;
use crate::game::{Action, Game, Mode};
use crate::replay::{Input, Replay};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

/// How many tries `quick` is worth.
pub const PRIOR: f32 = 6.0;
/// `quick`'s weights: position value, whose turn it is, and position value as the game gets closer
/// to its end (see `features`). Fitted by `momcheck`.
pub const FIT: [f32; 3] = [0.29, 0.06, 0.78];

/// One point of the graph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// index into the replay's positions
    pub at: usize,
    /// player 0's win chance
    pub p: f32,
    /// tries behind it (0: only the quick reading; the end of the game is certain)
    pub tries: u32,
    pub wins: f32,
    pub quick: f32,
    /// the turn (`Game::turn_num`), whose it is, and whether the game is over here
    pub turn: u32,
    pub active: usize,
    pub over: bool,
    /// that player's own turn number, as the log counts it
    pub own_turn: u32,
}
impl Point {
    pub fn new(at: usize, g: &Game) -> Point {
        let q = quick(g);
        Point {
            at,
            p: q,
            tries: 0,
            wins: 0.0,
            quick: q,
            turn: g.turn_num,
            active: g.active,
            over: g.winner.is_some(),
            own_turn: g.players[g.active].turns,
        }
    }
}

pub fn features(g: &Game) -> [f32; 3] {
    features_with(g, 0.0)
}
fn features_with(g: &Game, extra: f64) -> [f32; 3] {
    let e = ((ai::evaluate(g, 0) + extra) / 100.0).clamp(-6.0, 6.0) as f32;
    let lead = g.players.iter().map(|p| p.points).max().unwrap_or(0) as f32 / 8.0;
    [e, if g.active == 0 { 1.0 } else { -1.0 }, e * lead]
}
/// Player 0's win chance read off the board alone.
pub fn quick(g: &Game) -> f32 {
    quick_with(g, 0.0)
}
/// The same with `extra` added to player 0's position value (what the reading leaves out).
pub fn quick_with(g: &Game, extra: f64) -> f32 {
    if let Some(w) = g.winner {
        return if w == 0 { 1.0 } else { 0.0 };
    }
    let z: f32 = features_with(g, extra).iter().zip(FIT).map(|(a, b)| a * b).sum();
    1.0 / (1.0 + (-z).exp())
}
pub fn blend(quick: f32, wins: f32, tries: u32) -> f32 {
    (quick * PRIOR + wins) / (PRIOR + tries as f32)
}

/// The players of a try: the Normal AI. (Without its look-aheads a try is ten times quicker, but
/// the numbers are clearly worse: `momcheck`, Brier 0.143 against 0.122 for the same 24 tries.)
pub fn policy() -> Policy {
    Policy { threads: Some(1), ..Policy::quick(Level::Normal) }
}

/// The game played on from `g` with what's to come reshuffled: 1 if player 0 wins, 0.5 if it stalls.
/// None if `quit` says stop.
///
/// `ended`: the player whose turn it is ended it here, so the try does too. (Otherwise the AI may
/// first make a play nobody made, and the turn change looks like a swing that wasn't one.)
pub fn play_on(g: &Game, seed: u64, ended: bool, pol: &Policy, quit: &dyn Fn() -> bool) -> Option<f32> {
    let mut c = g.search_copy();
    let mut r = Rng(seed ^ 0x6D6F_6D65_6E74_756D);
    for p in &mut c.players {
        r.shuffle(&mut p.deck);
        r.shuffle(&mut p.rune_deck);
        p.human = false;
    }
    c.seed = r.next();
    if ended {
        let _ = c.dispatch(c.active, Action::EndTurn);
    }
    let mut steps = 0;
    while c.winner.is_none() && steps < 4000 && c.turn_num < 150 {
        if steps % 16 == 0 && quit() {
            return None;
        }
        if !ai::ai_step_with(&mut c, [pol, pol]) {
            break;
        }
        steps += 1;
    }
    Some(match c.winner {
        Some(0) => 1.0,
        Some(_) => 0.0,
        None => 0.5,
    })
}

/// Which positions get a point: every one where nothing is half done (no choice waiting and an empty
/// chain, so a spell counts once it has resolved), thinned to where something changed, plus the last.
pub fn positions(states: &[Game]) -> Vec<usize> {
    let mut v: Vec<usize> = vec![];
    for (i, g) in states.iter().enumerate() {
        let last = i + 1 == states.len();
        let settled = g.turn_num >= 1 && g.pending.is_none() && g.chain.is_empty() && g.showdown.is_none();
        if g.winner.is_some() {
            v.push(i);
            break;
        }
        if settled || last {
            // the same position again (a pass that changed nothing): keep the first
            if let Some(&k) = v.last() {
                if states[k].log_n == g.log_n && states[k].active == g.active {
                    continue;
                }
            }
            if g.pending.is_none() {
                v.push(i);
            }
        }
    }
    v
}
/// The first of `pos` in each turn (as indices into `pos`): what gets tries first.
pub fn turn_starts(states: &[Game], pos: &[usize]) -> Vec<usize> {
    let mut seen = 0;
    let mut v = vec![];
    for (k, &i) in pos.iter().enumerate() {
        if states[i].turn_num != seen {
            seen = states[i].turn_num;
            v.push(k);
        }
    }
    v
}

#[derive(Default)]
pub struct Shared {
    pub cancel: AtomicBool,
    pub points: Mutex<Vec<Point>>,
    /// tries done, of how many
    pub done: AtomicU32,
    pub of: AtomicU32,
    pub finished: AtomicBool,
}

/// Work out the whole graph, updating `sh` as it goes: the quick reading everywhere at once, then
/// tries at the turn starts, then everywhere, a few at a time so the whole line sharpens together.
/// `inputs` are the replay's: input `i` was made at position `i`.
pub fn run(states: &[Game], inputs: &[Input], tries: u32, threads: usize, sh: &Shared) {
    if states.first().is_none_or(|g| g.mode != Mode::Duel) {
        sh.finished.store(true, Ordering::Relaxed);
        return;
    }
    let pos = positions(states);
    let pts: Vec<Point> = pos.iter().map(|&at| Point::new(at, &states[at])).collect();
    *sh.points.lock().unwrap() = pts;
    let open: Vec<usize> = (0..pos.len()).filter(|&k| states[pos[k]].winner.is_none()).collect();
    let starts = turn_starts(states, &pos);
    let mut jobs: Vec<(usize, u32)> = vec![];
    for t in 0..tries {
        jobs.extend(starts.iter().filter(|k| open.contains(k)).map(|&k| (k, t)));
    }
    for t in 0..tries {
        jobs.extend(open.iter().filter(|k| !starts.contains(k)).map(|&k| (k, t)));
    }
    sh.of.store(jobs.len() as u32, Ordering::Relaxed);
    let ended: Vec<bool> =
        pos.iter().map(|&i| matches!(inputs.get(i), Some(Input::Act { a: Action::EndTurn, .. }))).collect();
    let ended = &ended;
    let next = AtomicU32::new(0);
    let pol = policy();
    let quit = || sh.cancel.load(Ordering::Relaxed);
    let (jobs, next, quit) = (&jobs, &next, &quit);
    std::thread::scope(|s| {
        for _ in 0..threads.max(1) {
            // (a game can't be shared between threads: each gets its own copies of the positions)
            let mine: Vec<Game> = pos.iter().map(|&i| states[i].search_copy()).collect();
            s.spawn(move || loop {
                let q = next.fetch_add(1, Ordering::Relaxed) as usize;
                let Some(&(k, t)) = jobs.get(q) else { return };
                // try t uses the same seed at every point: neighbours differ by the game, less by luck
                let Some(r) = play_on(&mine[k], t as u64 + 1, ended[k], &pol, quit) else { return };
                let mut v = sh.points.lock().unwrap();
                let x = &mut v[k];
                x.tries += 1;
                x.wins += r;
                x.p = blend(x.quick, x.wins, x.tries);
                drop(v);
                sh.done.fetch_add(1, Ordering::Relaxed);
            });
        }
    });
    if !quit() {
        sh.finished.store(true, Ordering::Relaxed);
    }
}

/// A turn that swung the game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swing {
    /// the turn (`Game::turn_num`) and whose it was
    pub turn: u32,
    pub active: usize,
    pub own_turn: u32,
    /// player 0's win chance as the turn began and as the next one did
    pub from: f32,
    pub to: f32,
    /// the position (index into the replay's positions) after the biggest single step of that swing
    pub at: usize,
}
impl Swing {
    pub fn size(&self) -> f32 {
        (self.to - self.from).abs()
    }
}
/// A change smaller than this could be noise, so it isn't called a swing.
pub const MIN_SWING: f32 = 0.12;

/// The biggest swings, largest first, at most `n`. A game that ends by conceding isn't a swing.
pub fn swings(pts: &[Point], n: usize, conceded: bool) -> Vec<Swing> {
    // a conceded game's last jump isn't play
    let pts = match pts.split_last() {
        Some((l, rest)) if conceded && l.over => rest,
        _ => pts,
    };
    let mut v: Vec<Swing> = vec![];
    let mut a = 0;
    while a + 1 < pts.len() {
        // to the first point of the next turn (or the last one)
        let b = (a + 1..pts.len()).find(|&k| pts[k].turn != pts[a].turn).unwrap_or(pts.len() - 1);
        let up = if pts[b].p >= pts[a].p { 1.0 } else { -1.0 };
        let d = |k: usize| (pts[k].p - pts[k - 1].p) * up;
        let step = (a + 1..=b).max_by(|&x, &y| d(x).total_cmp(&d(y))).unwrap_or(b);
        v.push(Swing {
            turn: pts[a].turn,
            active: pts[a].active,
            own_turn: pts[a].own_turn,
            from: pts[a].p,
            to: pts[b].p,
            at: pts[step].at,
        });
        a = b;
    }
    v.retain(|s| s.size() >= MIN_SWING);
    v.sort_by(|x, y| y.size().total_cmp(&x.size()));
    v.truncate(n);
    v
}

/// What each player did over the game, counted from its effects.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tally {
    pub conquers: u32,
    pub holds: u32,
    pub other_points: u32,
    pub played: u32,
    /// units lost
    pub lost: u32,
    pub drawn: u32,
}
pub fn tally(states: &[Game]) -> [Tally; 2] {
    use crate::game::FxKind;
    let mut t = [Tally::default(); 2];
    let mut seen = states.first().map_or(0, |g| g.fx_n);
    for g in states.iter().skip(1) {
        let new: Vec<&FxKind> = g.fx.iter().filter(|f| f.seq >= seen).map(|f| &f.kind).collect();
        let mut conq: Vec<(usize, usize)> = vec![];
        for k in &new {
            if let FxKind::Conquer { pi, bf } = k {
                conq.push((*pi, *bf));
            }
        }
        for k in new {
            match k {
                FxKind::Score { pi, bf } if *pi < 2 => match bf {
                    Some(b) => {
                        if let Some(i) = conq.iter().position(|c| *c == (*pi, *b)) {
                            conq.remove(i);
                            t[*pi].conquers += 1;
                        } else {
                            t[*pi].holds += 1;
                        }
                    }
                    None => t[*pi].other_points += 1,
                },
                FxKind::Play { pi, .. } if *pi < 2 => t[*pi].played += 1,
                FxKind::Die { pi, .. } if *pi < 2 => t[*pi].lost += 1,
                FxKind::Draw(pi) if *pi < 2 => t[*pi].drawn += 1,
                _ => {}
            }
        }
        seen = seen.max(g.fx_n);
    }
    t
}

/// Positions of a replay, or why not.
pub fn states_of(r: &Replay) -> Result<Vec<Game>, String> {
    if r.mode != Mode::Duel {
        return Err("Momentum is for 1v1 games".into());
    }
    Ok(r.states()?.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::DeckId;

    fn game(seed: u64) -> (Replay, Vec<Game>) {
        let decks = [DeckId::Jinx.list(), DeckId::Viktor.list()];
        let mut r = Replay::new(&decks, ["You", "Opponent"], seed, None, 0);
        let mut g = r.start().unwrap();
        let pol = Policy::new(Level::Normal);
        while g.winner.is_none() && ai::ai_step_with(&mut g, [&pol, &pol]) {}
        r.finish(&g);
        let s = states_of(&r).unwrap();
        (r, s)
    }

    #[test]
    fn the_graph_covers_the_game_and_ends_at_the_result() {
        let (r, s) = game(21);
        let sh = Shared::default();
        run(&s, &r.inputs, 6, 2, &sh);
        assert!(sh.finished.load(Ordering::Relaxed));
        let v = sh.points.lock().unwrap().clone();
        assert!(v.len() > 10 && v.windows(2).all(|w| w[0].at < w[1].at));
        assert!(v.iter().all(|x| (0.0..=1.0).contains(&x.p)));
        let end = v.last().unwrap();
        assert_eq!(end.p, if r.winner == Some(0) { 1.0 } else { 0.0 });
        assert!(v[..v.len() - 1].iter().all(|x| x.tries == 6), "every open point got its tries");
        // the same whatever the threads
        let sh1 = Shared::default();
        run(&s, &r.inputs, 6, 1, &sh1);
        assert_eq!(*sh1.points.lock().unwrap(), v);
        // swings: big enough, biggest first, inside the game
        let w = swings(&v, 3, false);
        assert!(w.len() <= 3 && w.windows(2).all(|x| x[0].size() >= x[1].size()));
        assert!(w.iter().all(|x| x.size() >= MIN_SWING && s[x.at].turn_num >= x.turn));
    }

    #[test]
    fn trying_a_position_leaves_the_replay_alone() {
        let (_, s) = game(22);
        let k = positions(&s)[8];
        let h = s[k].state_hash();
        assert!(play_on(&s[k], 1, false, &policy(), &|| false).is_some());
        assert!(play_on(&s[k], 1, false, &policy(), &|| true).is_none(), "told to stop");
        assert_eq!(s[k].state_hash(), h);
    }

    #[test]
    fn the_tally_adds_up_to_the_score() {
        for seed in 30..36 {
            let (r, s) = game(seed);
            let t = tally(&s);
            for (p, x) in t.iter().enumerate() {
                assert_eq!(
                    (x.conquers + x.holds + x.other_points) as i32,
                    r.points[p],
                    "seed {seed} player {p}: {x:?}"
                );
                assert!(x.played > 0 && x.drawn > 0);
            }
        }
    }

    #[test]
    fn conceding_is_not_a_swing() {
        let (_, s) = game(23);
        let pos = positions(&s);
        // a flat line that jumps only at the end
        let v: Vec<Point> = pos
            .iter()
            .map(|&at| Point { p: if s[at].winner.is_some() { 1.0 } else { 0.4 }, ..Point::new(at, &s[at]) })
            .collect();
        assert!(swings(&v, 3, true).is_empty());
        assert_eq!(swings(&v, 3, false).len(), 1);
    }
}
