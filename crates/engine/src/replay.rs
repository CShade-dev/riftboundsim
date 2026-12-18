//! Replays: a game is its two decks, the seed, who went first and every input in order.
//! The engine is deterministic (the RNG lives in the state), so applying the same inputs to the
//! same start rebuilds every position exactly.
//!
//! Cards are stored by catalog code ("OGN-001") rather than catalog index, so a saved replay still
//! loads after the card data is refreshed.

use crate::cards::{Cid, DeckList, Dom};
use crate::catalog::catalog;
use crate::game::{Action, Ans, Game};
use serde::{Deserialize, Serialize};

pub const VERSION: u32 = 1;

/// One input: an action, or the answer to a prompt.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Input {
    Act { p: usize, a: Action },
    Ans { p: usize, a: Ans },
}
impl Input {
    pub fn player(&self) -> usize {
        match self {
            Input::Act { p, .. } | Input::Ans { p, .. } => *p,
        }
    }
}

/// The inputs recorded on a live game. Cloning a game does not clone its recorder: the copies
/// the AI makes to look ahead must not add to the record.
#[derive(Default, Debug)]
pub struct Recorder(Option<Vec<Input>>);
impl Clone for Recorder {
    fn clone(&self) -> Self {
        Recorder(None)
    }
}
impl Recorder {
    pub fn start(&mut self) {
        self.0 = Some(vec![]);
    }
    pub fn on(&self) -> bool {
        self.0.is_some()
    }
    pub fn inputs(&self) -> &[Input] {
        self.0.as_deref().unwrap_or(&[])
    }
    pub(crate) fn push(&mut self, i: Input) {
        if let Some(v) = &mut self.0 {
            v.push(i);
        }
    }
}

/// A deck as the replay stores it: card codes and rune domains by name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RDeck {
    pub name: String,
    pub legend: String,
    pub champion: String,
    pub main: Vec<(String, usize)>,
    pub runes: Vec<(String, usize)>,
    pub bfs: Vec<String>,
}
fn key(c: Cid) -> String {
    catalog().get(c.idx()).key.clone()
}
fn cid(k: &str) -> Result<Cid, String> {
    catalog().by_code(k).and_then(|i| catalog().cid(i)).ok_or_else(|| format!("unknown card {k}"))
}
impl RDeck {
    pub fn of(d: &DeckList) -> RDeck {
        RDeck {
            name: d.name.clone(),
            legend: key(d.legend),
            champion: key(d.champion),
            main: d.main.iter().map(|(c, n)| (key(*c), *n)).collect(),
            runes: d.runes.iter().map(|(dm, n)| (dm.name().to_string(), *n)).collect(),
            bfs: d.bfs.iter().map(|c| key(*c)).collect(),
        }
    }
    pub fn list(&self) -> Result<DeckList, String> {
        Ok(DeckList {
            name: self.name.clone(),
            legend: cid(&self.legend)?,
            champion: cid(&self.champion)?,
            main: self.main.iter().map(|(k, n)| cid(k).map(|c| (c, *n))).collect::<Result<_, _>>()?,
            runes: self
                .runes
                .iter()
                .map(|(d, n)| Dom::parse(d).map(|x| (x, *n)).ok_or_else(|| format!("unknown domain {d}")))
                .collect::<Result<_, _>>()?,
            bfs: self.bfs.iter().map(|k| cid(k)).collect::<Result<_, _>>()?,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Replay {
    pub version: u32,
    /// Unix seconds when the game started.
    pub when: u64,
    pub names: Vec<String>,
    pub decks: Vec<RDeck>,
    pub seed: u64,
    pub first: Option<usize>,
    pub inputs: Vec<Input>,
    // ---- for the list (filled in when the game is saved)
    #[serde(default)]
    pub starred: bool,
    #[serde(default)]
    pub winner: Option<usize>,
    #[serde(default)]
    pub turns: u32,
    #[serde(default)]
    pub points: Vec<i32>,
    /// AI difficulty, format and game number: "Hard · Best of 3, game 2".
    #[serde(default)]
    pub label: String,
    /// Card art printings per deck: (card code, printing code).
    #[serde(default)]
    pub printings: Vec<Vec<(String, String)>>,
    /// Which player sat at this screen (1 when you joined a friend's game).
    #[serde(default)]
    pub seat: usize,
    /// Which players chose their own moves (both, against a friend). Unset: whoever is named "You".
    #[serde(default)]
    pub humans: Option<Vec<bool>>,
    /// How it was won ("reached 8 points", "Friend conceded"...), filled in when saved.
    #[serde(default)]
    pub reason: String,
    /// Games of one Best of 3 share this (0: not part of a match / older replays).
    #[serde(default)]
    pub match_id: u64,
    /// 1v1 (older replays), free-for-all or 2v2; seats are in turn order.
    #[serde(default)]
    pub mode: crate::game::Mode,
}

impl Replay {
    pub fn new(decks: &[DeckList; 2], names: [&str; 2], seed: u64, first: Option<usize>, when: u64) -> Replay {
        Replay::with_mode(decks, &names, seed, first, when, crate::game::Mode::Duel)
    }
    /// A replay for any mode: one deck and name per seat, in turn order.
    pub fn with_mode(
        decks: &[DeckList],
        names: &[&str],
        seed: u64,
        first: Option<usize>,
        when: u64,
        mode: crate::game::Mode,
    ) -> Replay {
        let n = decks.len();
        Replay {
            version: VERSION,
            when,
            names: names.iter().map(|s| s.to_string()).collect(),
            decks: decks.iter().map(RDeck::of).collect(),
            seed,
            first,
            inputs: vec![],
            starred: false,
            winner: None,
            turns: 0,
            points: vec![0; n],
            label: String::new(),
            printings: vec![vec![]; n],
            seat: 0,
            humans: None,
            reason: String::new(),
            match_id: 0,
            mode,
        }
    }
    /// The game at its start, recording.
    pub fn start(&self) -> Result<Game, String> {
        let decks = self.decks.iter().map(|d| d.list()).collect::<Result<Vec<_>, _>>()?;
        let names: Vec<&str> = self.names.iter().map(|s| s.as_str()).collect();
        let mut g = Game::with_mode(decks, &names, self.seed, self.first, self.mode);
        if let Some(h) = &self.humans {
            for (i, x) in h.iter().enumerate() {
                if let Some(p) = g.players.get_mut(i) {
                    p.human = *x;
                }
            }
        }
        g.rec.start();
        Ok(g)
    }
    /// Copy the inputs and the outcome from the finished (or abandoned) game.
    pub fn finish(&mut self, g: &Game) {
        self.inputs = g.rec.inputs().to_vec();
        self.winner = g.winner;
        self.turns = g.turn_num;
        self.points = g.players.iter().map(|p| p.points).collect();
        self.reason = g.win_reason.clone();
    }
    /// Apply one input. Errors mean the input no longer fits (the rules changed since it was saved).
    pub fn apply(g: &mut Game, i: &Input) -> Result<(), String> {
        match i {
            Input::Act { p, a } => g.dispatch(*p, a.clone()),
            Input::Ans { p, a } => g.answer(*p, a.clone()),
        }
    }
    /// Every position: [0] is the start, [i] is after input i. If an input stops applying, the
    /// positions end there and the error says where.
    pub fn states(&self) -> Result<(Vec<Game>, Option<String>), String> {
        let mut g = self.start()?;
        let mut out = Vec::with_capacity(self.inputs.len() + 1);
        out.push(g.clone());
        for (k, i) in self.inputs.iter().enumerate() {
            // an answer whose action then failed leaves an error too, but the game moved on: keep going
            let before = g.rec.inputs().len();
            if let Err(e) = Replay::apply(&mut g, i) {
                if g.rec.inputs().len() == before {
                    return Ok((out, Some(format!("Input {} of {} no longer applies: {e}", k + 1, self.inputs.len()))));
                }
            }
            out.push(g.clone());
        }
        Ok((out, None))
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
    pub fn from_json(s: &str) -> Result<Replay, String> {
        serde_json::from_str(s).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::{self, Level, Policy};
    use crate::cards::DeckId;

    fn play(seed: u64, level: Level) -> (Replay, Game) {
        let decks = [DeckId::Jinx.list(), DeckId::Viktor.list()];
        let mut r = Replay::new(&decks, ["You", "Opponent"], seed, None, 0);
        let mut g = r.start().unwrap();
        let pol = Policy::new(level);
        let mut steps = 0;
        while g.winner.is_none() && steps < 4000 && g.turn_num < 60 {
            if !ai::ai_step_with(&mut g, [&pol, &pol]) {
                break;
            }
            steps += 1;
        }
        r.finish(&g);
        (r, g)
    }

    #[test]
    fn a_saved_game_replays_to_the_same_end() {
        for (seed, level) in [(11, Level::Easy), (12, Level::Normal), (13, Level::Hard)] {
            let (r, g) = play(seed, level);
            assert!(!r.inputs.is_empty());
            let back = Replay::from_json(&r.to_json()).unwrap();
            assert_eq!(back.decks, r.decks);
            let (states, err) = back.states().unwrap();
            assert!(err.is_none(), "{err:?}");
            assert_eq!(states.len(), r.inputs.len() + 1);
            let end = states.last().unwrap();
            let texts = |g: &Game| g.log.iter().map(|l| l.text.clone()).collect::<Vec<_>>();
            assert_eq!(texts(end), texts(&g), "seed {seed}");
            assert_eq!(end.winner, g.winner);
            assert_eq!(end.log_n, g.log_n);
            assert_eq!([end.players[0].points, end.players[1].points], [g.players[0].points, g.players[1].points]);
            assert_eq!(end.state_hash(), g.state_hash(), "the digest agrees too");
        }
    }

    #[test]
    fn the_digest_ignores_names_but_not_play() {
        // the two multiplayer apps name the players differently ("You" is whoever sits at that screen)
        let decks = [DeckId::Jinx.list(), DeckId::Viktor.list()];
        let mut a = Game::with_decks(decks.clone(), ["You", "Caleb's friend"], 77, Some(0));
        let mut b = Game::with_decks(decks, ["Caleb", "You"], 77, Some(0));
        for g in [&mut a, &mut b] {
            g.players[0].human = true;
            g.players[1].human = true;
        }
        assert_eq!(a.state_hash(), b.state_hash());
        let start = a.state_hash();
        a.rec.start();
        let pol = Policy::new(Level::Normal);
        for _ in 0..60 {
            if a.winner.is_some() || !ai::ai_step_with(&mut a, [&pol, &pol]) {
                break;
            }
        }
        assert_ne!(a.state_hash(), start, "moves change it");
        for i in a.rec.inputs() {
            Replay::apply(&mut b, i).unwrap();
        }
        assert_eq!(a.state_hash(), b.state_hash(), "the same moves, the same digest");
        assert_ne!(a.log.last().map(|l| &l.text), None);
    }

    #[test]
    fn copies_do_not_record() {
        let (r, g) = play(5, Level::Normal);
        let c = g.clone();
        assert!(!c.rec.on() && c.rec.inputs().is_empty());
        assert_eq!(g.rec.inputs().len(), r.inputs.len());
        // the start alone: just the two mulligans' worth of positions are missing
        let (states, _) = r.states().unwrap();
        assert_eq!(states[0].turn_num, 0);
    }
}
