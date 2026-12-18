//! Sealed (Core Rules 602) and the Sealed League: booster packs, the Sealed deck rules, an AI
//! that builds a deck from a pool, and a league run (start with 2 packs of each set, a pack for
//! every match and one more for a win, Best of 3 against Normal AI, over at 3 losses).
//!
//! Sealed deckbuilding, as implemented here:
//! - Main Deck of at least 25 cards, no maximum (602.4.a.2); as many copies as the pool holds (602.4.a.6).
//! - Up to three domains; a Legend's two domains count toward them (602.4.a.3).
//! - Legend and Chosen Champion are optional, and needn't match: any champion unit inside the
//!   domains can be the Chosen Champion (602.4.a.3.a). With neither, draw 1 more on your first
//!   Beginning Phase (602.4.a.5.b). Signature cards only need their domains to fit (602.4.a.3.b).
//! - Runes are free (602.1.a.2): 12, any mix of the deck's domains.
//! - Battlefields come from the pool or are blanks (602.3.d); in a Best of 3 each player picks one
//!   per game, and each copy is played at most once per match (602.3.e.4.a).
//! - The Standard ban list doesn't apply (602.1.b).
//!
//! Packs follow the printed booster: 7 commons, 3 uncommons, 2 rare-or-better slots (an Epic
//! replaces a Rare about one time in nine), 1 foil of any rarity. The token/rune slot is left out
//! because runes are free in Sealed.

use crate::cards::{Cid, DeckList, Dom};
use crate::catalog::{catalog, CardData};
use crate::decks::{Deck, Issue};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

pub const NO_LEGEND: &str = "No Legend";
pub const BLANK_BF: &str = "Blank Battlefield";
/// The booster sets, oldest first: (code, name).
pub const SETS: [(&str, &str); 5] =
    [("OGN", "Origins"), ("SFD", "Spiritforged"), ("UNL", "Unleashed"), ("VEN", "Vendetta"), ("RAD", "Radiance")];
pub const MIN_MAIN: u32 = 25;
pub const LIVES: u32 = 3;
/// Chance a rare-or-better slot holds an Epic (about 6 Epics a 24-pack box, as advertised).
const EPIC_RATE: f64 = 0.11;

fn cd(i: usize) -> &'static CardData {
    catalog().get(i)
}
pub fn no_legend() -> usize {
    static I: OnceLock<usize> = OnceLock::new();
    *I.get_or_init(|| catalog().by_name(NO_LEGEND).expect("No Legend card"))
}
pub fn blank_bf() -> usize {
    static I: OnceLock<usize> = OnceLock::new();
    *I.get_or_init(|| catalog().by_name(BLANK_BF).expect("Blank Battlefield card"))
}
/// A deck playing neither a Legend nor a Chosen Champion (602.4.a.5.b).
pub fn bare(legend: Cid, champion: Cid) -> bool {
    legend.idx() == no_legend() && champion.idx() == no_legend()
}
pub fn set_name(code: &str) -> &'static str {
    SETS.iter().find(|s| s.0 == code).map_or("?", |s| s.1)
}

// ============================================================================ randomness

/// splitmix64; saved with the league so a run continues the same way after a restart.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Rng(pub u64);
impl Rng {
    #[allow(clippy::should_implement_trait)] // an endless generator, not an Iterator
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }
}

// ============================================================================ packs

/// A card is in a set when it has a regular printing there (alt arts and promos don't count).
pub fn in_set(c: &CardData, set: &str) -> bool {
    c.printings.iter().any(|p| {
        p.len() > 4 && &p[..3] == set && p.as_bytes()[3] == b'-' && p[4..].chars().all(|ch| ch.is_ascii_digit())
    })
}

/// Cards that can come out of a pack slot of `set` at `rarity`.
fn slot_cards(set: &str, rarity: &str) -> &'static [usize] {
    static C: OnceLock<HashMap<(String, String), Vec<usize>>> = OnceLock::new();
    let m = C.get_or_init(|| {
        let mut m: HashMap<(String, String), Vec<usize>> = HashMap::new();
        let cat = catalog();
        for (i, c) in cat.deckable() {
            if c.is_rune() || cat.cid(i).is_none() {
                continue;
            }
            for (s, _) in SETS {
                if in_set(c, s) {
                    m.entry((s.to_string(), c.rarity.clone())).or_default().push(i);
                }
            }
        }
        m
    });
    m.get(&(set.to_string(), rarity.to_string())).map_or(&[], |v| v.as_slice())
}

fn pick(set: &str, rarity: &str, r: &mut Rng, avoid: &[usize]) -> Option<usize> {
    let v = slot_cards(set, rarity);
    if v.is_empty() {
        return None;
    }
    for _ in 0..12 {
        let i = v[r.below(v.len())];
        if !avoid.contains(&i) {
            return Some(i);
        }
    }
    Some(v[r.below(v.len())])
}

/// Open one booster of `set`: 13 cards (7 commons, 3 uncommons, 2 rare or better, 1 foil).
pub fn open_pack(set: &str, r: &mut Rng) -> Vec<usize> {
    let mut v: Vec<usize> = vec![];
    for (rarity, n) in [("Common", 7), ("Uncommon", 3)] {
        for _ in 0..n {
            if let Some(i) = pick(set, rarity, r, &v) {
                v.push(i);
            }
        }
    }
    for _ in 0..2 {
        let rar = if r.unit() < EPIC_RATE { "Epic" } else { "Rare" };
        if let Some(i) = pick(set, rar, r, &v) {
            v.push(i);
        }
    }
    let x = r.unit();
    let foil = if x < 0.55 {
        "Common"
    } else if x < 0.85 {
        "Uncommon"
    } else if x < 0.96 {
        "Rare"
    } else {
        "Epic"
    };
    if let Some(i) = pick(set, foil, r, &[]) {
        v.push(i);
    }
    v
}

// ============================================================================ pools

/// The cards opened so far, by catalog index (sorted).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pool {
    pub cards: Vec<(usize, u32)>,
}
impl Pool {
    pub fn from_cards(cs: &[usize]) -> Pool {
        let mut p = Pool::default();
        for &i in cs {
            p.add(i, 1);
        }
        p
    }
    pub fn add(&mut self, i: usize, n: u32) {
        match self.cards.binary_search_by_key(&i, |x| x.0) {
            Ok(k) => self.cards[k].1 += n,
            Err(k) => self.cards.insert(k, (i, n)),
        }
    }
    pub fn count(&self, i: usize) -> u32 {
        self.cards.binary_search_by_key(&i, |x| x.0).map_or(0, |k| self.cards[k].1)
    }
    pub fn size(&self) -> u32 {
        self.cards.iter().map(|x| x.1).sum()
    }
    pub fn legends(&self) -> Vec<usize> {
        self.cards.iter().map(|x| x.0).filter(|&i| cd(i).is_legend()).collect()
    }
    /// Every battlefield copy (a card twice if opened twice).
    pub fn battlefields(&self) -> Vec<usize> {
        self.cards
            .iter()
            .filter(|x| cd(x.0).is_battlefield())
            .flat_map(|&(i, n)| std::iter::repeat_n(i, n as usize))
            .collect()
    }
}

/// A pool of `packs` boosters: two of each set first (the league's start), then random sets.
pub fn random_pool(packs: usize, r: &mut Rng) -> Pool {
    let mut p = Pool::default();
    for k in 0..packs {
        let set = if k < SETS.len() * 2 { SETS[k / 2].0 } else { SETS[r.below(SETS.len())].0 };
        for i in open_pack(set, r) {
            p.add(i, 1);
        }
    }
    p
}

// ============================================================================ the Sealed rules

pub fn fits(c: &CardData, doms: &[Dom]) -> bool {
    c.doms().iter().all(|d| doms.contains(d))
}
pub fn is_main_card(c: &CardData) -> bool {
    !c.is_legend() && !c.is_rune() && !c.is_battlefield() && !c.is_token()
}
fn rune_of(d: Dom) -> Option<usize> {
    catalog().by_name(&format!("{} Rune", d.name()))
}
fn dom_names(d: &[Dom]) -> String {
    if d.is_empty() {
        "none".into()
    } else {
        d.iter().map(|x| x.name()).collect::<Vec<_>>().join("/")
    }
}

/// The Sealed checks for a deck built from `pool` with domain identity `doms` (CR 602.4).
/// Battlefields aren't part of it: they're picked before each game.
pub fn validate(d: &Deck, doms: &[Dom], pool: &Pool) -> Vec<Issue> {
    let mut v = vec![];
    let err = |v: &mut Vec<Issue>, m: String| v.push(Issue { error: true, msg: m });
    let warn = |v: &mut Vec<Issue>, m: String| v.push(Issue { error: false, msg: m });
    if doms.len() > 3 {
        err(&mut v, format!("{} domains; Sealed decks use up to three (CR 602.4.a.3).", doms.len()));
    }
    if let Some(l) = d.legend {
        let lg = cd(l);
        if !lg.is_legend() {
            err(&mut v, format!("{} isn't a Legend.", lg.full));
        } else if pool.count(l) == 0 {
            err(&mut v, format!("{} isn't in your pool.", lg.full));
        } else if !fits(lg, doms) {
            err(
                &mut v,
                format!(
                    "{}'s domains ({}) must be among the deck's ({}) (CR 602.4.a.3).",
                    lg.full,
                    lg.domains.join("/"),
                    dom_names(doms)
                ),
            );
        }
    }
    if let Some(c) = d.champion {
        let ch = cd(c);
        if !ch.is_champion_unit() {
            err(&mut v, format!("{} isn't a champion unit, so it can't be the Chosen Champion.", ch.full));
        }
    }
    let n = d.main_count();
    if n < MIN_MAIN {
        err(&mut v, format!("Main Deck has {n} cards; Sealed needs at least {MIN_MAIN} (CR 602.4.a.2)."));
    }
    for (i, k) in d.main_with_champion() {
        let c = cd(i);
        if !is_main_card(c) {
            err(&mut v, format!("{} can't be in the Main Deck.", c.full));
            continue;
        }
        if !fits(c, doms) {
            err(
                &mut v,
                format!("{} ({}) is outside the deck's domains ({}).", c.full, c.domains.join("/"), dom_names(doms)),
            );
        }
        let have = pool.count(i);
        if k > have {
            err(&mut v, format!("{k} copies of {}; your pool has {have}.", c.full));
        }
        if catalog().cid(i).is_none() {
            warn(&mut v, format!("{} isn't scripted yet, so the deck can't be played.", c.full));
        }
    }
    let r = d.rune_count();
    if r != 12 {
        err(&mut v, format!("Rune Deck has {r} runes; it needs exactly 12."));
    }
    for &(i, _) in &d.runes {
        if !fits(cd(i), doms) {
            err(&mut v, format!("{} isn't one of the deck's domains ({}).", cd(i).full, dom_names(doms)));
        }
    }
    v
}
pub fn is_legal(d: &Deck, doms: &[Dom], pool: &Pool) -> bool {
    !validate(d, doms, pool).iter().any(|x| x.error)
}

/// The engine deck for one game, with the battlefield picked for it (`blank_bf()` for a blank).
/// No Legend / no Chosen Champion use the blank "No Legend" card, which does nothing.
pub fn to_list(d: &Deck, bf: usize) -> Result<DeckList, String> {
    let cat = catalog();
    let cid = |i: usize| cat.cid(i).ok_or_else(|| format!("{} isn't scripted yet", cd(i).full));
    let none = cid(no_legend())?;
    let mut runes: Vec<(Dom, usize)> = vec![];
    for &(r, n) in &d.runes {
        let dm = cd(r).doms().first().copied().ok_or_else(|| format!("{} has no domain", cd(r).full))?;
        match runes.iter_mut().find(|x| x.0 == dm) {
            Some(x) => x.1 += n as usize,
            None => runes.push((dm, n as usize)),
        }
    }
    let mut main = vec![];
    for (i, n) in d.main_with_champion() {
        main.push((cid(i)?, n as usize));
    }
    Ok(DeckList {
        name: if d.name.is_empty() { "Sealed deck".into() } else { d.name.clone() },
        legend: match d.legend {
            Some(l) => cid(l)?,
            None => none,
        },
        champion: match d.champion {
            Some(c) => cid(c)?,
            None => none,
        },
        main,
        runes,
        bfs: vec![cid(bf)?],
    })
}

/// Split 12 runes over `doms` by how many cards (and Power symbols) each domain asks for.
pub fn runes_for(d: &Deck, doms: &[Dom]) -> Vec<(usize, u32)> {
    if doms.is_empty() {
        return vec![];
    }
    let mut w: Vec<f32> = doms.iter().map(|_| 0.2).collect();
    for (i, n) in d.main_with_champion() {
        let c = cd(i);
        let p = c.power.unwrap_or(0).max(0) as f32;
        for dm in c.doms() {
            if let Some(k) = doms.iter().position(|x| *x == dm) {
                w[k] += n as f32 * (1.0 + 0.6 * p);
            }
        }
    }
    if let Some(l) = d.legend {
        for dm in cd(l).doms() {
            if let Some(k) = doms.iter().position(|x| *x == dm) {
                w[k] += 2.0;
            }
        }
    }
    let tot: f32 = w.iter().sum();
    let mut n: Vec<u32> = w.iter().map(|x| ((x / tot) * 12.0).floor() as u32).collect();
    // every used domain gets at least 2 runes, then hand out the rest by the largest remainder
    for k in 0..n.len() {
        if w[k] > 0.5 && n[k] < 2 {
            n[k] = 2;
        }
    }
    while n.iter().sum::<u32>() > 12 {
        let k = (0..n.len()).max_by(|&a, &b| n[a].cmp(&n[b])).unwrap();
        n[k] -= 1;
    }
    while n.iter().sum::<u32>() < 12 {
        let k = (0..n.len())
            .max_by(|&a, &b| {
                ((w[a] / tot) * 12.0 - n[a] as f32).partial_cmp(&((w[b] / tot) * 12.0 - n[b] as f32)).unwrap()
            })
            .unwrap();
        n[k] += 1;
    }
    doms.iter().zip(n).filter(|x| x.1 > 0).filter_map(|(dm, k)| rune_of(*dm).map(|r| (r, k))).collect()
}

// ============================================================================ card values and the AI builder

/// How often each card shows up in the bundled meta and top lists (a hint at its power).
fn usage() -> &'static HashMap<usize, f32> {
    static U: OnceLock<HashMap<usize, f32>> = OnceLock::new();
    U.get_or_init(|| {
        let mut m: HashMap<usize, f32> = HashMap::new();
        for d in crate::meta::entries().iter().map(|e| e.deck()).chain(crate::top::entries().iter().map(|e| e.deck())) {
            for (i, n) in d.main_with_champion() {
                *m.entry(i).or_default() += n as f32;
            }
        }
        m
    })
}

/// A rough Limited value: stats for the cost, removal and card draw, keywords, a little for
/// rarity and for being played in constructed.
pub fn value(i: usize) -> f32 {
    let c = cd(i);
    let t = c.text.to_lowercase();
    let e = c.energy.unwrap_or(0).max(0) as f32;
    let pw = c.power.unwrap_or(0).max(0) as f32;
    let kw = catalog().cid(i).map(crate::cards::def);
    let mut v = if c.is_unit() {
        let m = c.might.unwrap_or(0) as f32;
        let mut v = m - 0.72 * e + 1.3;
        if let Some(d) = kw {
            if d.accelerate {
                v += 0.2;
            }
            v += 0.3 * d.assault.min(3) as f32;
            if d.shield > 0 {
                v += 0.3;
            }
            if d.ganking {
                v += 0.35;
            }
            if d.tank {
                v += 0.3;
            }
            if d.deathknell {
                v += 0.3;
            }
            if d.vision {
                v += 0.25;
            }
            if d.hidden {
                v += 0.2;
            }
        }
        if t.contains("when you play me") {
            v += 0.4;
        }
        if t.contains("draw") {
            v += 0.35;
        }
        if t.contains("kill") || t.contains("deal ") {
            v += 0.5;
        }
        if c.is_champion_unit() {
            v += 0.6;
        }
        v
    } else if c.ctype == "Spell" {
        let mut v = 0.55 - 0.12 * e;
        if t.contains("kill a unit") || t.contains("kill an enemy unit") || t.contains("kill a unit at a battlefield") {
            v += 2.4;
        } else if let Some(k) = t.find("deal ") {
            let n = t[k + 5..]
                .chars()
                .take_while(|ch| ch.is_ascii_digit())
                .collect::<String>()
                .parse::<f32>()
                .unwrap_or(1.0);
            v += 0.6 + 0.35 * n.min(6.0);
        }
        if t.contains("draw") {
            v += 0.6;
        }
        if t.contains("return a unit") || t.contains("to its owner's hand") {
            v += 0.8;
        }
        if t.contains("stun") {
            v += 0.5;
        }
        if t.contains("might this turn") {
            v += 0.5;
        }
        if t.contains("[reaction]") {
            v += 0.2;
        }
        v
    } else if c.ctype == "Gear" {
        let mut v = 0.5 - 0.08 * e;
        if c.tags.iter().any(|x| x == "Equipment") {
            v += 0.7;
        }
        if t.contains("draw") {
            v += 0.5;
        }
        if t.contains("kill") || t.contains("deal ") {
            v += 0.5;
        }
        v
    } else {
        0.0
    };
    v -= 0.25 * pw;
    v += 0.35 * (1.0 + usage().get(&i).copied().unwrap_or(0.0)).ln();
    v += match c.rarity.as_str() {
        "Rare" => 0.25,
        "Epic" => 0.5,
        _ => 0.0,
    };
    v
}

fn legend_value(l: usize) -> f32 {
    3.0 + 0.3 * (1.0 + usage().get(&l).copied().unwrap_or(0.0)).ln()
}

/// All three-domain combinations, plus the pairs.
fn identities() -> Vec<Vec<Dom>> {
    let a = Dom::ALL;
    let mut v = vec![];
    for i in 0..6 {
        for j in i + 1..6 {
            v.push(vec![a[i], a[j]]);
            for k in j + 1..6 {
                v.push(vec![a[i], a[j], a[k]]);
            }
        }
    }
    v
}

/// The deck an AI player builds from a pool: the identity (Legend and domains) whose best 25
/// cards rate highest, then those cards with a sane curve, a champion and a rune split.
pub fn auto_build(pool: &Pool) -> (Deck, Vec<Dom>) {
    let mut best: Option<(f32, Deck, Vec<Dom>)> = None;
    let legends: Vec<Option<usize>> = std::iter::once(None)
        .chain(pool.legends().into_iter().filter(|&l| catalog().cid(l).is_some()).map(Some))
        .collect();
    for ident in identities() {
        for &l in &legends {
            if let Some(l) = l {
                if !fits(cd(l), &ident) {
                    continue;
                }
            }
            let (d, score) = build_for(pool, &ident, l);
            // three domains cost consistency; a pair is steadier
            let score = score - if ident.len() == 3 { 1.2 } else { 0.0 };
            if best.as_ref().is_none_or(|b| score > b.0) {
                best = Some((score, d, ident.clone()));
            }
        }
    }
    let (_, mut d, ident) = best.unwrap_or_else(|| (0.0, Deck::default(), vec![]));
    // drop a domain nothing uses
    let used: Vec<Dom> = ident
        .iter()
        .copied()
        .filter(|dm| {
            d.main_with_champion().iter().any(|x| cd(x.0).doms().contains(dm))
                || d.legend.is_some_and(|l| cd(l).doms().contains(dm))
        })
        .collect();
    let ident = if used.is_empty() { ident } else { used };
    d.runes = runes_for(&d, &ident);
    (d, ident)
}

fn build_for(pool: &Pool, ident: &[Dom], legend: Option<usize>) -> (Deck, f32) {
    let cat = catalog();
    let mut cards: Vec<(usize, f32)> = vec![];
    for &(i, n) in &pool.cards {
        let c = cd(i);
        if !is_main_card(c) || cat.cid(i).is_none() || !fits(c, ident) {
            continue;
        }
        let v = value(i);
        for _ in 0..n {
            cards.push((i, v));
        }
    }
    cards.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap().then(a.0.cmp(&b.0)));
    // the Chosen Champion: the best champion unit, one matching the Legend preferred
    let tag = legend.and_then(|l| cd(l).champion_tag().map(|s| s.to_string()));
    let champ = cards
        .iter()
        .filter(|x| cd(x.0).is_champion_unit())
        .max_by(|a, b| {
            let s = |x: &(usize, f32)| {
                x.1 + if tag.as_ref().is_some_and(|t| cd(x.0).tags.iter().any(|y| y == t)) { 1.0 } else { 0.0 }
            };
            s(a).partial_cmp(&s(b)).unwrap()
        })
        .map(|x| x.0);
    if let Some(ch) = champ {
        if let Some(k) = cards.iter().position(|x| x.0 == ch) {
            cards.remove(k);
        }
    }
    let want = MIN_MAIN as usize - champ.is_some() as usize;
    let (mut main, mut score, mut big, mut units) = (vec![], 0.0f32, 0, 0);
    let unit_cards = cards.iter().filter(|x| cd(x.0).is_unit()).count();
    // curve: at most 5 cards costing 6+, and at least 12 units when the pool has them
    for pass in 0..2 {
        for &(i, v) in &cards {
            if main.len() >= want {
                break;
            }
            if main.iter().filter(|&&m| m == i).count() >= cards.iter().filter(|x| x.0 == i).count() {
                continue;
            }
            let c = cd(i);
            let e = c.energy.unwrap_or(0);
            if pass == 0 {
                if e >= 6 && big >= 5 {
                    continue;
                }
                let left = want - main.len();
                if !c.is_unit() && units < 12.min(unit_cards) && left <= 12usize.min(unit_cards) - units {
                    continue;
                }
            }
            main.push(i);
            score += v;
            if e >= 6 {
                big += 1;
            }
            if c.is_unit() {
                units += 1;
            }
        }
    }
    if let Some(ch) = champ {
        score += value(ch) + 0.5;
    }
    if let Some(l) = legend {
        score += legend_value(l);
    }
    if legend.is_none() && champ.is_none() {
        score += 0.8;
    } // the extra card
      // a short pool can't fill the deck: count the gap against it
    score -= 3.0 * (want - main.len().min(want)) as f32;
    let mut d = Deck { name: String::new(), legend, champion: champ, ..Default::default() };
    for i in main {
        match d.main.iter_mut().find(|x| x.0 == i) {
            Some(x) => x.1 += 1,
            None => d.main.push((i, 1)),
        }
    }
    d.main.sort_by_key(|x| (cd(x.0).energy.unwrap_or(0), x.0));
    (d, score)
}

/// Battlefields an AI brings, best first: the pool's own (one copy each) and blanks to fill three.
pub fn ai_battlefields(pool: &Pool, doms: &[Dom], r: &mut Rng) -> Vec<usize> {
    let mut v: Vec<usize> =
        pool.battlefields().into_iter().filter(|&b| fits(cd(b), doms) && catalog().cid(b).is_some()).collect();
    v.dedup();
    for k in (1..v.len()).rev() {
        let j = r.below(k + 1);
        v.swap(k, j);
    }
    v.truncate(3);
    while v.len() < 3 {
        v.push(blank_bf());
    }
    v
}

// ============================================================================ the league run

/// A deck saved by card keys, so a run survives catalog updates.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct DeckRec {
    pub legend: Option<String>,
    pub champion: Option<String>,
    pub main: Vec<(String, u32)>,
    pub runes: Vec<(String, u32)>,
    pub doms: Vec<String>,
}
fn key(i: usize) -> String {
    cd(i).key.clone()
}
fn idx(k: &str) -> Option<usize> {
    catalog().by_code(k).or_else(|| catalog().cards.iter().position(|c| c.key == k))
}
impl DeckRec {
    pub fn of(d: &Deck, doms: &[Dom]) -> DeckRec {
        DeckRec {
            legend: d.legend.map(key),
            champion: d.champion.map(key),
            main: d.main.iter().map(|&(i, n)| (key(i), n)).collect(),
            runes: d.runes.iter().map(|&(i, n)| (key(i), n)).collect(),
            doms: doms.iter().map(|x| x.name().to_string()).collect(),
        }
    }
    pub fn deck(&self) -> (Deck, Vec<Dom>) {
        let mut d = Deck {
            legend: self.legend.as_deref().and_then(idx),
            champion: self.champion.as_deref().and_then(idx),
            ..Default::default()
        };
        d.main = self.main.iter().filter_map(|(k, n)| idx(k).map(|i| (i, *n))).collect();
        d.runes = self.runes.iter().filter_map(|(k, n)| idx(k).map(|i| (i, *n))).collect();
        (d, self.doms.iter().filter_map(|s| Dom::parse(s)).collect())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PackRec {
    pub set: String,
    pub cards: Vec<String>,
    pub why: String,
}
impl PackRec {
    pub fn cards(&self) -> Vec<usize> {
        self.cards.iter().filter_map(|k| idx(k)).collect()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MatchRec {
    pub opp: String,
    pub legend: Option<String>,
    pub doms: Vec<String>,
    pub games: Vec<bool>,
    pub won: bool,
}

/// The match being played: the opponent's deck and battlefields, and the games so far.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Current {
    pub opp: String,
    pub deck: DeckRec,
    /// the opponent's battlefields, in the order it plays them
    pub opp_bfs: Vec<String>,
    /// per finished game: did you win
    pub games: Vec<bool>,
    /// battlefields played so far this match
    pub my_used: Vec<String>,
    pub opp_used: Vec<String>,
}
impl Current {
    pub fn wins(&self) -> u32 {
        self.games.iter().filter(|&&w| w).count() as u32
    }
    pub fn losses(&self) -> u32 {
        self.games.iter().filter(|&&w| !w).count() as u32
    }
    pub fn game_no(&self) -> u32 {
        self.games.len() as u32 + 1
    }
    pub fn opp_deck(&self) -> (Deck, Vec<Dom>) {
        self.deck.deck()
    }
    /// The opponent's battlefield for the next game: the first one it hasn't played.
    pub fn opp_bf(&self) -> usize {
        let mut used = self.opp_used.clone();
        for k in &self.opp_bfs {
            if let Some(p) = used.iter().position(|u| u == k) {
                used.remove(p);
                continue;
            }
            if let Some(i) = idx(k) {
                return i;
            }
        }
        blank_bf()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct League {
    pub version: u32,
    pub rng: Rng,
    /// when the run started (seconds since 1970)
    pub started: u64,
    pub opened: Vec<PackRec>,
    pub deck: DeckRec,
    pub wins: u32,
    pub losses: u32,
    pub history: Vec<MatchRec>,
    /// packs won and not yet opened
    pub prizes: u32,
    pub current: Option<Current>,
}

const NAMES: [&str; 16] = [
    "Rook", "Vela", "Juno", "Brax", "Mira", "Tobin", "Sage", "Orrin", "Kestrel", "Lumen", "Pax", "Ilsa", "Corvin",
    "Nyla", "Dax", "Wren",
];

impl League {
    /// A new run: 2 packs of each set.
    pub fn new(seed: u64, now: u64) -> League {
        let mut l = League {
            version: 1,
            rng: Rng(seed),
            started: now,
            opened: vec![],
            deck: DeckRec::default(),
            wins: 0,
            losses: 0,
            history: vec![],
            prizes: 0,
            current: None,
        };
        for (s, _) in SETS {
            for _ in 0..2 {
                l.open(s, "Starting pool");
            }
        }
        l
    }
    fn open(&mut self, set: &str, why: &str) -> Vec<usize> {
        let cards = open_pack(set, &mut self.rng);
        self.opened.push(PackRec {
            set: set.to_string(),
            cards: cards.iter().map(|&i| key(i)).collect(),
            why: why.to_string(),
        });
        cards
    }
    pub fn pool(&self) -> Pool {
        let mut p = Pool::default();
        for pk in &self.opened {
            for i in pk.cards() {
                p.add(i, 1);
            }
        }
        p
    }
    pub fn deck(&self) -> (Deck, Vec<Dom>) {
        self.deck.deck()
    }
    pub fn set_deck(&mut self, d: &Deck, doms: &[Dom]) {
        self.deck = DeckRec::of(d, doms);
    }
    pub fn deck_ok(&self) -> bool {
        let (d, doms) = self.deck();
        is_legal(&d, &doms, &self.pool())
    }
    pub fn over(&self) -> bool {
        self.losses >= LIVES && self.current.is_none()
    }
    pub fn packs(&self) -> usize {
        self.opened.len()
    }
    /// Open a prize pack from `set` (when one is waiting).
    pub fn open_prize(&mut self, set: &str) -> Option<Vec<usize>> {
        if self.prizes == 0 || !SETS.iter().any(|s| s.0 == set) {
            return None;
        }
        self.prizes -= 1;
        Some(self.open(set, "Prize"))
    }
    /// The opponent for the next match (made once, then kept until the match ends): a pool of as
    /// many packs as yours, its best deck, and its battlefields.
    pub fn opponent(&mut self) -> &Current {
        if self.current.is_none() {
            let n = self.history.len();
            let mut r = Rng(self.rng.next() ^ 0x5EA1ED);
            let pool = random_pool(self.packs(), &mut r);
            let (d, doms) = auto_build(&pool);
            let bfs = ai_battlefields(&pool, &doms, &mut r);
            let name = format!(
                "{} ({})",
                NAMES[(r.next() % NAMES.len() as u64) as usize],
                d.legend.map_or_else(|| dom_names(&doms), |l| cd(l).name.clone())
            );
            let _ = n;
            self.current = Some(Current {
                opp: name,
                deck: DeckRec::of(&d, &doms),
                opp_bfs: bfs.iter().map(|&b| key(b)).collect(),
                games: vec![],
                my_used: vec![],
                opp_used: vec![],
            });
        }
        self.current.as_ref().unwrap()
    }
    /// Your battlefield choices for the next game: pool copies not yet played this match, then a blank.
    pub fn my_bf_options(&self) -> Vec<usize> {
        let mut used = self.current.as_ref().map_or(vec![], |c| c.my_used.clone());
        let mut v = vec![];
        for b in self.pool().battlefields() {
            if catalog().cid(b).is_none() {
                continue;
            }
            if let Some(p) = used.iter().position(|u| *u == key(b)) {
                used.remove(p);
                continue;
            }
            if !v.contains(&b) {
                v.push(b);
            }
        }
        v.push(blank_bf());
        v
    }
    /// Record a finished game (with the battlefields played). Returns the match result once it's decided.
    pub fn record_game(&mut self, won: bool, my_bf: usize, opp_bf: usize) -> Option<bool> {
        let c = self.current.as_mut()?;
        c.games.push(won);
        c.my_used.push(key(my_bf));
        c.opp_used.push(key(opp_bf));
        if c.wins() < 2 && c.losses() < 2 {
            return None;
        }
        let won = c.wins() >= 2;
        let c = self.current.take().unwrap();
        let (d, doms) = c.deck.deck();
        self.history.push(MatchRec {
            opp: c.opp,
            legend: d.legend.map(key),
            doms: doms.iter().map(|x| x.name().to_string()).collect(),
            games: c.games,
            won,
        });
        if won {
            self.wins += 1;
        } else {
            self.losses += 1;
        }
        // a pack for playing, and one more for winning
        self.prizes += 1 + won as u32;
        Some(won)
    }
    /// Give up the match in progress: it counts as a loss (and still earns the pack for playing).
    pub fn concede(&mut self) {
        let Some(c) = self.current.as_mut() else { return };
        while c.losses() < 2 {
            c.games.push(false);
        }
        let c = self.current.take().unwrap();
        let (d, doms) = c.deck.deck();
        self.history.push(MatchRec {
            opp: c.opp,
            legend: d.legend.map(key),
            doms: doms.iter().map(|x| x.name().to_string()).collect(),
            games: c.games,
            won: false,
        });
        self.losses += 1;
        self.prizes += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::{self, Level, Policy};
    use crate::game::Game;

    #[test]
    fn packs_follow_the_booster_layout() {
        let mut r = Rng(11);
        for (s, _) in SETS {
            for _ in 0..30 {
                let p = open_pack(s, &mut r);
                assert_eq!(p.len(), 13, "{s}");
                let rar = |x: &str| p.iter().filter(|&&i| cd(i).rarity == x).count();
                assert!(rar("Common") >= 7 && rar("Uncommon") >= 3 && rar("Rare") + rar("Epic") >= 2, "{s}: {p:?}");
                assert!(p.iter().all(|&i| in_set(cd(i), s) && !cd(i).is_rune() && !cd(i).is_token()));
                // no repeats among the 12 regular slots
                let mut a = p[..12].to_vec();
                a.sort();
                a.dedup();
                assert_eq!(a.len(), 12);
            }
        }
    }

    #[test]
    fn epics_come_at_about_six_a_box() {
        let mut r = Rng(3);
        let n: usize =
            (0..2400).map(|_| open_pack("SFD", &mut r).iter().filter(|&&i| cd(i).rarity == "Epic").count()).sum();
        let per_box = n as f64 / 100.0;
        assert!((4.5..8.0).contains(&per_box), "{per_box} epics a box");
    }

    #[test]
    fn a_ten_pack_pool_builds_a_legal_deck() {
        for seed in 0..40 {
            let pool = random_pool(10, &mut Rng(seed));
            let (d, doms) = auto_build(&pool);
            let issues = validate(&d, &doms, &pool);
            assert!(!issues.iter().any(|x| x.error), "seed {seed}: {:?}", issues);
            assert!(doms.len() <= 3 && d.main_count() >= MIN_MAIN && d.rune_count() == 12);
            assert!(to_list(&d, blank_bf()).is_ok());
        }
    }

    #[test]
    fn sealed_rules() {
        let pool = random_pool(10, &mut Rng(5));
        let (d, doms) = auto_build(&pool);
        // a fourth domain is too many
        let mut four = doms.clone();
        for dm in Dom::ALL {
            if four.len() < 4 && !four.contains(&dm) {
                four.push(dm);
            }
        }
        assert!(validate(&d, &four, &pool).iter().any(|x| x.error && x.msg.contains("up to three")));
        // more copies than the pool has
        let mut d2 = d.clone();
        d2.main[0].1 = pool.count(d2.main[0].0) + 1;
        assert!(validate(&d2, &doms, &pool).iter().any(|x| x.error && x.msg.contains("your pool has")));
        // 24 cards is short
        let mut d3 = d.clone();
        while d3.main_count() > 24 {
            let k = d3.main.len() - 1;
            d3.main[k].1 -= 1;
            d3.main.retain(|x| x.1 > 0);
        }
        assert!(validate(&d3, &doms, &pool).iter().any(|x| x.error && x.msg.contains("at least 25")));
        // no legend and no champion is fine
        let mut d4 = d.clone();
        if let Some(c) = d4.champion.take() {
            d4.main.push((c, 1));
        }
        d4.legend = None;
        assert!(is_legal(&d4, &doms, &pool), "{:?}", validate(&d4, &doms, &pool));
    }

    #[test]
    fn no_legend_and_no_champion_draws_one_more() {
        let pool = random_pool(10, &mut Rng(9));
        let (mut d, doms) = auto_build(&pool);
        if let Some(c) = d.champion.take() {
            d.main.push((c, 1));
        }
        d.legend = None;
        let _ = doms;
        let a = to_list(&d, blank_bf()).unwrap();
        let (e, _) = auto_build(&random_pool(10, &mut Rng(10)));
        let b = to_list(&e, blank_bf()).unwrap();
        let mut g = Game::with_decks([a, b], ["You", "Opponent"], 1, Some(0));
        for p in 0..2 {
            let _ = g.dispatch(p, crate::game::Action::Mulligan(vec![]));
        }
        // turn 1: 4 cards, +1 extra, +1 draw step
        assert_eq!(g.players[0].hand.len(), 6, "{:?}", g.log.iter().map(|l| l.text.clone()).collect::<Vec<_>>());
        assert!(g.log.iter().any(|l| l.text.contains("1 extra")));
        assert_eq!(g.bfs.iter().filter(|b| b.id.idx() == blank_bf()).count(), 2);
    }

    #[test]
    fn sealed_games_play_out() {
        let pol = Policy::quick(Level::Normal);
        for seed in 0..12u64 {
            let mut r = Rng(seed);
            let (a, ad) = auto_build(&random_pool(10 + (seed % 4) as usize, &mut r));
            let (b, bd) = auto_build(&random_pool(10, &mut r));
            let ab = ai_battlefields(&Pool::default(), &ad, &mut r)[0];
            let bb = ai_battlefields(&random_pool(10, &mut r), &bd, &mut r)[0];
            let mut g = Game::with_decks([to_list(&a, ab).unwrap(), to_list(&b, bb).unwrap()], ["A", "B"], seed, None);
            for _ in 0..6000 {
                if g.winner.is_some() {
                    break;
                }
                ai::ai_step_with(&mut g, [&pol, &pol]);
            }
            assert!(g.winner.is_some() || g.turn_num > 30, "seed {seed} stalled at turn {}", g.turn_num);
        }
    }

    #[test]
    fn a_league_run_ends_after_three_losses() {
        let mut l = League::new(42, 0);
        assert_eq!(l.packs(), 10);
        assert_eq!(l.pool().size(), 130);
        let (d, doms) = auto_build(&l.pool());
        l.set_deck(&d, &doms);
        assert!(l.deck_ok());
        let mut k = 0;
        while !l.over() {
            l.opponent();
            let opp = l.current.as_ref().unwrap().opp_bf();
            let mine = l.my_bf_options()[0];
            // win every third game
            let res = l.record_game(k % 3 == 0, mine, opp);
            k += 1;
            if res.is_some() {
                let before = l.packs();
                while l.prizes > 0 {
                    l.open_prize(SETS[k % 5].0).unwrap();
                }
                assert!(l.packs() > before);
                let (d, doms) = auto_build(&l.pool());
                l.set_deck(&d, &doms);
            }
            assert!(k < 50);
        }
        assert_eq!(l.losses, 3);
        assert_eq!(l.packs() as u32, 10 + l.history.len() as u32 + l.wins);
        // it round-trips through JSON
        let s = serde_json::to_string(&l).unwrap();
        let back: League = serde_json::from_str(&s).unwrap();
        assert_eq!(back, l);
    }

    #[test]
    fn battlefield_copies_are_played_once_per_match() {
        let mut l = League::new(7, 0);
        l.opponent();
        let opts = l.my_bf_options();
        assert_eq!(*opts.last().unwrap(), blank_bf());
        let first = opts[0];
        l.record_game(true, first, blank_bf());
        let copies = l.pool().battlefields().iter().filter(|&&b| b == first).count();
        assert_eq!(l.my_bf_options().contains(&first), copies > 1 || first == blank_bf());
        assert!(l.my_bf_options().contains(&blank_bf()));
    }

    #[test]
    fn the_builder_beats_a_random_pile() {
        // the AI's build against the same pool's cards thrown together at random
        let pol = Policy::quick(Level::Normal);
        let (mut wins, mut games) = (0, 0);
        for seed in 0..24u64 {
            let mut r = Rng(seed * 7 + 1);
            let pool = random_pool(10, &mut r);
            let (good, gd) = auto_build(&pool);
            // a random pile: two random domains, the first 25 cards that fit
            let a = Dom::ALL[r.below(6)];
            let mut b = Dom::ALL[r.below(6)];
            while b == a {
                b = Dom::ALL[r.below(6)];
            }
            let doms = vec![a, b];
            let mut pile = Deck::default();
            let mut fit: Vec<usize> = pool
                .cards
                .iter()
                .filter(|x| is_main_card(cd(x.0)) && fits(cd(x.0), &doms))
                .flat_map(|&(i, n)| std::iter::repeat_n(i, n as usize))
                .collect();
            for k in (1..fit.len()).rev() {
                let j = r.below(k + 1);
                fit.swap(k, j);
            }
            for i in fit.into_iter().take(25) {
                match pile.main.iter_mut().find(|x| x.0 == i) {
                    Some(x) => x.1 += 1,
                    None => pile.main.push((i, 1)),
                }
            }
            if pile.main_count() < 25 {
                continue;
            }
            pile.runes = runes_for(&pile, &doms);
            let _ = gd;
            let seat = (seed % 2) as usize;
            let lists = if seat == 0 {
                [to_list(&good, blank_bf()).unwrap(), to_list(&pile, blank_bf()).unwrap()]
            } else {
                [to_list(&pile, blank_bf()).unwrap(), to_list(&good, blank_bf()).unwrap()]
            };
            let mut g = Game::with_decks(lists, ["A", "B"], seed, None);
            for _ in 0..6000 {
                if g.winner.is_some() {
                    break;
                }
                ai::ai_step_with(&mut g, [&pol, &pol]);
            }
            if let Some(w) = g.winner {
                games += 1;
                if w == seat {
                    wins += 1;
                }
            }
        }
        assert!(games >= 18 && wins * 100 >= games * 60, "built decks won {wins}/{games}");
    }
}
