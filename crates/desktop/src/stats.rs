//! Your results, kept for good: one line per finished game in `results.jsonl` (the data folder).
//! Replays only keep the newest 50, so the log is what the stats page reads. Each game is added
//! when its replay is saved; the first time, the log is filled in from the replays already there.
//! Goldfish games aren't results (there's no opponent) and aren't logged.

use rb_engine::catalog::catalog;
use rb_engine::replay::Replay;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Rec {
    /// when the game started (Unix seconds), its seed and your seat: together, the game's identity
    pub when: u64,
    pub seed: u64,
    pub seat: usize,
    /// your deck's name and legend (card key)
    pub deck: String,
    pub legend: String,
    pub opp_deck: String,
    pub opp_legend: String,
    /// "Easy" / "Normal" / "Hard" against the AI, "friend" against a person
    pub vs: String,
    /// the friend's name ("" against the AI)
    #[serde(default)]
    pub friend: String,
    pub bo3: bool,
    /// game number within a Best of 3 (1 for a single game)
    pub game: u32,
    #[serde(default)]
    pub match_id: u64,
    /// did you go first
    pub first: bool,
    pub won: bool,
    #[serde(default)]
    pub reason: String,
    pub turns: u32,
    /// (yours, theirs)
    pub points: [i32; 2],
    /// the battlefields played (card keys)
    #[serde(default)]
    pub bf: String,
    #[serde(default)]
    pub opp_bf: String,
}

impl Rec {
    /// A finished game's record, from its replay (None for an unfinished game or a goldfish).
    pub fn of(r: &Replay) -> Option<Rec> {
        let w = r.winner?;
        if r.label.starts_with("Goldfish") {
            return None;
        }
        // free-for-all and 2v2 games aren't 1v1 records
        if r.mode != rb_engine::Mode::Duel {
            return None;
        }
        let (you, foe) = (r.seat.min(1), 1 - r.seat.min(1));
        let first_seg = r.label.split(" · ").next().unwrap_or("").to_string();
        let (vs, friend) = match first_seg.strip_prefix("vs ") {
            Some(f) => ("friend".to_string(), f.to_string()),
            None => (if first_seg.is_empty() { "Normal".into() } else { first_seg }, String::new()),
        };
        let bo3 = r.label.contains("Best of 3");
        let game = r
            .label
            .split("game ")
            .nth(1)
            .and_then(|t| t.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().ok())
            .unwrap_or(1);
        Some(Rec {
            when: r.when,
            seed: r.seed,
            seat: you,
            deck: deck_name(&r.decks[you].name),
            legend: r.decks[you].legend.clone(),
            opp_deck: deck_name(&r.decks[foe].name),
            opp_legend: r.decks[foe].legend.clone(),
            vs,
            friend,
            bo3,
            game,
            match_id: r.match_id,
            first: r.first == Some(you),
            won: w == you,
            reason: r.reason.clone(),
            turns: r.turns,
            points: [r.points.get(you).copied().unwrap_or(0), r.points.get(foe).copied().unwrap_or(0)],
            bf: r.decks[you].bfs.first().cloned().unwrap_or_default(),
            opp_bf: r.decks[foe].bfs.first().cloned().unwrap_or_default(),
        })
    }
    fn key(&self) -> (u64, u64, usize) {
        (self.when, self.seed, self.seat)
    }
    pub fn vs_ai(&self) -> bool {
        self.vs != "friend"
    }
}

/// A deck's name for stats: meta decks drop their rank ("Meta #4 Kai'Sa" → "Meta Kai'Sa"), which
/// changes when the meta is updated, so their games stay together.
pub fn deck_name(n: &str) -> String {
    if let Some(rest) = n.strip_prefix("Meta #") {
        let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 && rest[digits..].starts_with(' ') {
            return format!("Meta {}", &rest[digits + 1..]);
        }
    }
    n.to_string()
}

pub fn path() -> PathBuf {
    if let Ok(p) = std::env::var("RB_STATS_FILE") {
        return PathBuf::from(p);
    }
    crate::library::data_dir().join("results.jsonl")
}

fn read() -> Vec<Rec> {
    let Ok(s) = std::fs::read_to_string(path()) else { return vec![] };
    s.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}
fn append(rs: &[Rec]) -> Result<(), String> {
    if rs.is_empty() {
        return Ok(());
    }
    let p = path();
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&p).map_err(|e| e.to_string())?;
    for r in rs {
        writeln!(f, "{}", serde_json::to_string(r).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Add a finished game (no-op for unfinished games, goldfish games and ones already logged).
pub fn record(r: &Replay) {
    let Some(rec) = Rec::of(r) else { return };
    if read().iter().any(|x| x.key() == rec.key()) {
        return;
    }
    let _ = append(&[rec]);
}

/// Everything logged, after adding any saved replay that isn't in the log yet (the first time,
/// that's all of them), oldest first.
pub fn load() -> Vec<Rec> {
    let mut have = read();
    for r in &mut have {
        r.deck = deck_name(&r.deck);
        r.opp_deck = deck_name(&r.opp_deck);
    }
    let new: Vec<Rec> = crate::replays::list()
        .iter()
        .filter_map(|s| Rec::of(&s.r))
        .filter(|r| !have.iter().any(|x| x.key() == r.key()))
        .collect();
    let _ = append(&new);
    have.extend(new);
    have.sort_by_key(|r| r.key());
    have.dedup_by_key(|r| r.key());
    have
}

// ------------------------------------------------------------------ summaries
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Tally {
    pub w: u32,
    pub l: u32,
}
impl Tally {
    pub fn add(&mut self, won: bool) {
        if won {
            self.w += 1
        } else {
            self.l += 1
        }
    }
    pub fn n(&self) -> u32 {
        self.w + self.l
    }
    pub fn pct(&self) -> Option<f32> {
        (self.n() > 0).then(|| self.w as f32 * 100.0 / self.n() as f32)
    }
}

/// One row of a breakdown: a name, games won and lost, and the same split by who went first.
#[derive(Clone, Debug)]
pub struct Row {
    pub key: String,
    pub all: Tally,
    pub first: Tally,
    pub second: Tally,
}

/// Group the records by `key`, most played first.
pub fn by(recs: &[&Rec], key: impl Fn(&Rec) -> String) -> Vec<Row> {
    let mut rows: Vec<Row> = vec![];
    for r in recs {
        let k = key(r);
        let i = match rows.iter().position(|x| x.key == k) {
            Some(i) => i,
            None => {
                rows.push(Row { key: k, all: Tally::default(), first: Tally::default(), second: Tally::default() });
                rows.len() - 1
            }
        };
        rows[i].all.add(r.won);
        if r.first {
            rows[i].first.add(r.won)
        } else {
            rows[i].second.add(r.won)
        }
    }
    rows.sort_by(|a, b| b.all.n().cmp(&a.all.n()).then(a.key.cmp(&b.key)));
    rows
}

/// Best of 3 matches among the records: (won, lost), counting only matches that were decided.
pub fn matches(recs: &[&Rec]) -> Tally {
    // by match and seat: a friend match has one id on both sides (two apps on one machine share a log)
    let mut ids: Vec<(u64, usize)> =
        recs.iter().filter(|r| r.bo3 && r.match_id != 0).map(|r| (r.match_id, r.seat)).collect();
    ids.sort();
    ids.dedup();
    let mut t = Tally::default();
    for (id, seat) in ids {
        let (w, l) = recs.iter().filter(|r| r.match_id == id && r.seat == seat).fold((0, 0), |(w, l), r| {
            if r.won {
                (w + 1, l)
            } else {
                (w, l + 1)
            }
        });
        if w >= 2 {
            t.add(true)
        } else if l >= 2 {
            t.add(false)
        }
    }
    t
}

/// A card key's name for display ("Teemo" for a legend, the full name otherwise).
pub fn name_of(key: &str, short: bool) -> String {
    let cat = catalog();
    match cat.by_code(key) {
        Some(i) => {
            let c = cat.get(i);
            if short {
                c.full.split(',').next().unwrap_or(&c.full).to_string()
            } else {
                c.full.clone()
            }
        }
        None => {
            if key.is_empty() {
                "?".into()
            } else {
                key.to_string()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn meta_decks_keep_their_games_together_across_ranks() {
        assert_eq!(deck_name("Meta #4 Kai'Sa"), "Meta Kai'Sa");
        assert_eq!(deck_name("Meta #14 Kai'Sa"), "Meta Kai'Sa");
        for n in ["Meta #", "Meta #x Kai'Sa", "My Meta #1 list", "Jinx — Fury / Chaos", "Meta #12"] {
            assert_eq!(deck_name(n), n);
        }
    }
    fn rec(deck: &str, opp: &str, won: bool, first: bool, bo3: Option<(u64, u32)>) -> Rec {
        Rec {
            when: 1,
            seed: 2,
            seat: 0,
            deck: deck.into(),
            legend: "L".into(),
            opp_deck: opp.into(),
            opp_legend: opp.into(),
            vs: "Hard".into(),
            friend: String::new(),
            bo3: bo3.is_some(),
            game: bo3.map_or(1, |b| b.1),
            match_id: bo3.map_or(0, |b| b.0),
            first,
            won,
            reason: String::new(),
            turns: 10,
            points: [8, 3],
            bf: String::new(),
            opp_bf: String::new(),
        }
    }
    #[test]
    fn breakdowns_and_matches() {
        let rs = [
            rec("A", "X", true, true, Some((7, 1))),
            rec("A", "X", false, false, Some((7, 2))),
            rec("A", "Y", true, true, Some((7, 3))),
            rec("B", "X", false, true, None),
            rec("A", "X", false, true, Some((9, 1))),
        ];
        let refs: Vec<&Rec> = rs.iter().collect();
        let d = by(&refs, |r| r.deck.clone());
        assert_eq!(d[0].key, "A");
        assert_eq!((d[0].all.w, d[0].all.l), (2, 2));
        assert_eq!((d[0].first.w, d[0].first.l), (2, 1));
        assert_eq!((d[0].second.w, d[0].second.l), (0, 1));
        assert_eq!(matches(&refs), Tally { w: 1, l: 0 }, "match 7 won 2-1; match 9 undecided");
        assert_eq!(Tally { w: 1, l: 3 }.pct(), Some(25.0));
    }
}
