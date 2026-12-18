//! Goldfish: a deck against an opponent who does nothing, to see how fast it wins on its own.
//!
//! The opponent keeps its hand, never plays a card and passes everything (it still answers a
//! question one of your cards asks it, the way the AI would). It plays the Viktor starter, whose
//! legend never acts on its own, on one of your other battlefields, so both battlefields in the
//! game come from your list and every one of them is yours to take.
//!
//! "Turn" here means your turn: going second, your first turn is the game's second.

use crate::ai::{self, Level, Policy};
use crate::cards::{Cid, DeckId, DeckList};
use crate::game::{Action, Game, Phase};
use crate::matchplay::with_bf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Give up on a game after this many of your turns (it counts as not won).
pub const MAX_TURNS: u32 = 20;

/// The do-nothing opponent's deck, on `bf` (one of your battlefields you aren't playing).
pub fn dummy(bf: Cid) -> DeckList {
    let mut d = with_bf(&DeckId::Viktor.list(), bf);
    d.name = "Goldfish".into();
    d
}

/// The battlefields for goldfish game `k`: yours, then the opponent's (another of yours).
pub fn battlefields(me: &DeckList, k: usize) -> (Cid, Cid) {
    let n = me.bfs.len().max(1);
    let a = me.bfs[k % n];
    let b = me.bfs.iter().copied().cycle().skip(k % n + 1).take(n).find(|&x| x != a).unwrap_or(a);
    (a, b)
}

/// The opponent's move: keep its hand, pass, end its turn; answer a question with the AI.
pub fn dummy_step(g: &mut Game, pol: &Policy) -> bool {
    // the dummy turns down anything optional (Card Sharp's Gold token, an optional pick), so it
    // never gains or does anything; choices it can't refuse go to the AI
    if let Some(r) = g.pending_req().filter(|r| r.player() == 1).cloned() {
        let no = match r {
            crate::game::Req::YesNo { .. } => Some(crate::game::Ans::Bool(false)),
            crate::game::Req::PickUnit { optional: true, .. } | crate::game::Req::PickCard { optional: true, .. } => {
                Some(crate::game::Ans::Uid(None))
            }
            _ => None,
        };
        if let Some(a) = no {
            if g.answer(1, a).is_ok() {
                return true;
            }
        }
        return ai::ai_step_with(g, [pol, pol]);
    }
    if g.phase == Phase::Mulligan && !g.mull[1] {
        return g.dispatch(1, Action::Mulligan(vec![])).is_ok();
    }
    if g.priority == Some(1) {
        let a = if !g.chain.is_empty() || g.showdown.is_some() { Action::Pass } else { Action::EndTurn };
        return g.dispatch(1, a).is_ok();
    }
    false
}

/// Whose move it is (seat), if anyone's.
pub fn to_act(g: &Game) -> Option<usize> {
    if let Some(r) = g.pending_req() {
        return Some(r.player());
    }
    if g.phase == Phase::Mulligan {
        return Some(if !g.mull[0] { 0 } else { 1 });
    }
    g.priority
}

/// One goldfish game's numbers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub first: bool,
    /// your turn it was won on (None: not by `MAX_TURNS`, or it stalled)
    pub won_turn: Option<u32>,
    /// your turns played (the winning one included)
    pub turns: u32,
    /// your turns in which you played no card
    pub dead: u32,
    /// cards you played
    pub plays: u32,
    /// runes left ready when you ended your turns
    pub unused: u32,
    /// your points at the end of each of your turns
    pub pts: Vec<i32>,
    /// the game stopped without a winner before the turn limit (nobody could move, or a
    /// move was refused twice): an engine or AI problem, not a slow deck
    pub stalled: bool,
}

/// Play one goldfish game: the AI at `level` pilots `me` on battlefield `bf` against the dummy on `their_bf`.
pub fn play(me: &DeckList, bf: Cid, their_bf: Cid, seed: u64, first: bool, level: Level) -> Run {
    play_game(me, bf, their_bf, seed, first, level).0
}

/// `play`, also handing back the finished game (for looking into one).
pub fn play_game(me: &DeckList, bf: Cid, their_bf: Cid, seed: u64, first: bool, level: Level) -> (Run, Game) {
    let mut g = Game::with_decks(
        [with_bf(me, bf), dummy(their_bf)],
        ["You", "Goldfish"],
        seed,
        Some(if first { 0 } else { 1 }),
    );
    let pol = Policy::quick(level);
    let mut run = Run { first, ..Default::default() };
    let mut mine = false;
    let mut played = 0u32;
    let mut started = false;
    let mut steps = 0;
    while g.winner.is_none() && steps < 8000 {
        steps += 1;
        // a new turn: close the books on yours
        if g.phase != Phase::Mulligan && (!started || mine != (g.active == 0)) {
            if started && mine {
                run.turns += 1;
                if played == 0 {
                    run.dead += 1;
                }
                run.plays += played;
                run.pts.push(g.players[0].points);
            }
            started = true;
            mine = g.active == 0;
            played = 0;
            if run.turns >= MAX_TURNS {
                break;
            }
        }
        if mine {
            played = played.max(g.players[0].played);
        }
        match to_act(&g) {
            Some(1) => {
                if !dummy_step(&mut g, &pol) {
                    break;
                }
            }
            Some(_) if g.pending_req().is_some() || g.phase == Phase::Mulligan => {
                if !ai::ai_step_with(&mut g, [&pol, &pol]) {
                    break;
                }
            }
            Some(_) => {
                let a = ai::ai_act_with(&g, 0, &pol);
                let ready = g.players[0].runes.iter().filter(|r| !r.exhausted).count() as u32;
                let end = matches!(a, Action::EndTurn);
                if g.dispatch(0, a).is_ok() {
                    if end {
                        run.unused += ready;
                    }
                } else {
                    let fb = if !g.chain.is_empty() || g.showdown.is_some() { Action::Pass } else { Action::EndTurn };
                    if matches!(fb, Action::EndTurn) {
                        run.unused += ready;
                    }
                    if g.dispatch(0, fb).is_err() {
                        break;
                    }
                }
            }
            None => break,
        }
    }
    run.stalled = g.winner.is_none() && run.turns < MAX_TURNS;
    if g.winner == Some(0) {
        if mine {
            played = played.max(g.players[0].played);
            run.turns += 1;
            if played == 0 {
                run.dead += 1;
            }
            run.plays += played;
        }
        // won by holding at the start of your turn, before you did anything: that turn still counts
        else if g.active == 0 {
            run.turns += 1;
        }
        run.pts.push(g.players[0].points);
        run.won_turn = Some(run.turns);
    }
    (run, g)
}

/// Many goldfish games, summarised.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub runs: Vec<Run>,
}
impl Report {
    pub fn games(&self) -> usize {
        self.runs.len()
    }
    fn avg(v: impl Iterator<Item = u32>) -> Option<f32> {
        let v: Vec<u32> = v.collect();
        (!v.is_empty()).then(|| v.iter().sum::<u32>() as f32 / v.len() as f32)
    }
    /// average winning turn: all games, going first, going second
    pub fn avg_turn(&self, first: Option<bool>) -> Option<f32> {
        Self::avg(self.runs.iter().filter(|r| first.is_none_or(|f| r.first == f)).filter_map(|r| r.won_turn))
    }
    /// share of games won by your turn `t`
    pub fn by_turn(&self, t: u32) -> f32 {
        if self.runs.is_empty() {
            return 0.0;
        }
        self.runs.iter().filter(|r| r.won_turn.is_some_and(|w| w <= t)).count() as f32 / self.runs.len() as f32
    }
    /// games not won within `MAX_TURNS`
    pub fn not_won(&self) -> usize {
        self.runs.iter().filter(|r| r.won_turn.is_none()).count()
    }
    /// games that stalled (see `Run::stalled`)
    pub fn stalled(&self) -> usize {
        self.runs.iter().filter(|r| r.stalled).count()
    }
    fn turns(&self) -> u32 {
        self.runs.iter().map(|r| r.turns).sum::<u32>().max(1)
    }
    /// share of your turns with no card played
    pub fn dead_rate(&self) -> f32 {
        self.runs.iter().map(|r| r.dead).sum::<u32>() as f32 / self.turns() as f32
    }
    /// cards played per turn
    pub fn plays_per_turn(&self) -> f32 {
        self.runs.iter().map(|r| r.plays).sum::<u32>() as f32 / self.turns() as f32
    }
    /// runes left ready per turn
    pub fn unused_per_turn(&self) -> f32 {
        self.runs.iter().map(|r| r.unused).sum::<u32>() as f32 / self.turns() as f32
    }
    /// average points after your turn `t` (a game already won counts its final score)
    pub fn points_after(&self, t: u32) -> f32 {
        if self.runs.is_empty() || t == 0 {
            return 0.0;
        }
        self.runs.iter().map(|r| r.pts.get(t as usize - 1).or(r.pts.last()).copied().unwrap_or(0) as f32).sum::<f32>()
            / self.runs.len() as f32
    }
    /// how many games were won on each of your turns 1..=MAX_TURNS
    pub fn histogram(&self) -> Vec<u32> {
        let mut h = vec![0; MAX_TURNS as usize];
        for r in &self.runs {
            if let Some(t) = r.won_turn {
                h[(t.clamp(1, MAX_TURNS) - 1) as usize] += 1;
            }
        }
        h
    }
    /// One line for lists: "wins on turn 6.4 (5.9 first · 6.9 second) · 88% by turn 7"
    pub fn summary(&self) -> String {
        let Some(a) = self.avg_turn(None) else { return format!("didn't win within {MAX_TURNS} turns") };
        let t = (a.round() as u32).max(1);
        format!(
            "wins on turn {a:.1} ({} first · {} second) · {:.0}% by turn {t}",
            self.avg_turn(Some(true)).map_or("–".into(), |x| format!("{x:.1}")),
            self.avg_turn(Some(false)).map_or("–".into(), |x| format!("{x:.1}")),
            self.by_turn(t) * 100.0
        )
    }
}

/// The speed test: `n` goldfish games (half going first), battlefields rotated, on `threads`
/// threads. `done` counts finished games; set `stop` to end early with what's done.
pub fn speed_test(
    me: &DeckList,
    n: usize,
    seed: u64,
    level: Level,
    threads: usize,
    stop: &AtomicBool,
    done: &AtomicU32,
) -> Report {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let runs = std::sync::Mutex::new(vec![]);
    std::thread::scope(|s| {
        for _ in 0..threads.max(1) {
            s.spawn(|| loop {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let k = next.fetch_add(1, Ordering::Relaxed);
                if k >= n {
                    break;
                }
                let (a, b) = battlefields(me, k / 2);
                let r = play(me, a, b, seed.wrapping_add(k as u64 * 7919), k.is_multiple_of(2), level);
                runs.lock().unwrap().push((k, r));
                done.fetch_add(1, Ordering::Relaxed);
            });
        }
    });
    let mut v = runs.into_inner().unwrap();
    v.sort_by_key(|x| x.0);
    Report { runs: v.into_iter().map(|x| x.1).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_dummy_turns_down_card_sharps_gold() {
        // Card Sharp offers each opponent a Gold token: the goldfish says no and keeps an empty board
        let ekko =
            crate::top::bundled().iter().find(|e| e.legend.starts_with("Ekko")).unwrap().deck().playable().unwrap();
        let sharp = crate::catalog::catalog().by_name("Card Sharp").unwrap();
        assert!(ekko.main.iter().any(|&(c, _)| c.idx() == sharp), "the Ekko top deck plays Card Sharp");
        let mut offered = 0;
        for seed in 1..=40 {
            let (_, g) = play_game(&ekko, ekko.bfs[0], ekko.bfs[1], seed, seed % 2 == 0, Level::Normal);
            offered += g.log.iter().filter(|l| l.text.contains("Card Sharp")).count().min(1);
            assert!(
                !g.log.iter().any(|l| l.text.starts_with("Goldfish") && l.text.contains("Gold token")),
                "seed {seed}: the goldfish took a Gold token"
            );
            // it only ever plays a card when one of yours makes it (Promising Future: "ignoring its cost")
            assert!(
                g.log
                    .iter()
                    .filter(|l| l.text.starts_with("Goldfish plays"))
                    .all(|l| l.text.contains("ignoring its cost")),
                "seed {seed}: the goldfish played a card by itself"
            );
        }
        assert!(offered > 0, "Card Sharp was played in some of these games");
    }
    #[test]
    fn a_starter_deck_wins_on_its_own_and_counts_turns() {
        let me = DeckId::Jinx.list();
        let stop = AtomicBool::new(false);
        let done = AtomicU32::new(0);
        let r = speed_test(&me, 8, 11, Level::Normal, 2, &stop, &done);
        assert_eq!(r.games(), 8);
        assert_eq!(done.load(Ordering::Relaxed), 8);
        assert!(r.runs.iter().filter(|x| x.first).count() == 4);
        let a = r.avg_turn(None).expect("it wins some");
        assert!((3.0..=MAX_TURNS as f32).contains(&a), "{a}");
        for x in &r.runs {
            if let Some(t) = x.won_turn {
                assert!(
                    t <= x.turns.max(1)
                        && x.dead <= x.turns
                        && x.pts.len() as u32 == x.turns
                        && *x.pts.last().unwrap() >= 8
                );
            }
        }
        assert!(r.points_after(1) < r.points_after(3) && r.points_after(3) < r.points_after(5));
        assert!(r.summary().starts_with("wins on turn"));
        // the same seed plays the same games
        let r2 = speed_test(&me, 8, 11, Level::Normal, 1, &stop, &done);
        assert_eq!(r.runs, r2.runs);
    }
    #[test]
    fn the_dummy_plays_one_of_your_other_battlefields() {
        let me = DeckId::Jinx.list();
        for k in 0..6 {
            let (a, b) = battlefields(&me, k);
            assert!(me.bfs.contains(&a) && me.bfs.contains(&b));
            if me.bfs.len() > 1 {
                assert_ne!(a, b);
            }
        }
    }
}
