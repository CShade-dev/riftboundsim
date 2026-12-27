//! Theorycraft: build a deck for a legend around cards you lock in, then tune it with AI-vs-AI
//! games against the meta decks and report how it does in each matchup.
//!
//! - `build` starts from the closest existing list (the legend's meta list, else a riftdecks.com
//!   list for that legend passed in as `extra`, else a list sharing its domains), adapts it to the
//!   legend, locks the core cards in and trims or fills to a legal 40 / 12 runes / 3 battlefields.
//! - `run` tunes the non-core cards by trying single swaps and keeping those that win more games
//!   against the meta (common random seeds, then a confirmation on fresh seeds), then tests the
//!   starting list and the tuned list on new seeds and reports the better one.
//! - Hard games are dear, so a swap earns them: each round screens a few swaps with cheap Normal
//!   games (`SCREEN_K` swaps, `NORMAL_PER` games per meta deck, on the same seeds as the current
//!   list), and only the best of them is played out with the level in `Settings`. Those games stop
//!   early once the swap clearly can't reach the bar (`games` with a stop rule, on the same seeds as
//!   the current list's). The final test is untouched: every game, the chosen level, fresh seeds.
//! - Every game is played by the AI level in `Settings` on both sides: Hard by default (the app
//!   always uses Hard). Hard is deterministic for a seed, so paired comparisons still hold; a game
//!   takes a few seconds, so play stops mid-game when the run is stopped or cancelled.

use crate::ai::{ai_step_with, Level, Policy};
use crate::cards::{DeckList, Dom};
use crate::catalog::{catalog, CardData};
use crate::collection::Owned;
use crate::decks::Deck;
use crate::game::Game;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

pub(crate) fn cd(i: usize) -> &'static CardData {
    catalog().get(i)
}

// ============================================================================ card pool

/// Legends you can build around: scripted, not banned.
pub fn legends() -> Vec<usize> {
    let cat = catalog();
    let mut v: Vec<usize> = cat
        .deckable()
        .filter(|(i, c)| c.is_legend() && cat.cid(*i).is_some() && crate::bans::banned_since(&c.full).is_none())
        .map(|(i, _)| i)
        .collect();
    v.sort_by(|a, b| cd(*a).full.cmp(&cd(*b).full));
    v
}

/// The legend's champion tag ("Jinx").
pub fn tag_of(legend: usize) -> String {
    cd(legend).champion_tag().unwrap_or("").to_string()
}

/// Can `card` go in the Main Deck of a `legend` deck? (CR 103.2-103.3, Standard bans, scripted)
pub fn fits(legend: usize, card: usize) -> Result<(), String> {
    let c = cd(card);
    if c.is_legend() || c.is_rune() || c.is_battlefield() || c.is_token() {
        return Err(format!("{} isn't a Main Deck card", c.full));
    }
    if catalog().cid(card).is_none() {
        return Err(format!("{} isn't scripted yet", c.full));
    }
    let ident = cd(legend).doms();
    if !c.doms().iter().all(|d| ident.contains(d)) {
        return Err(format!("{} is outside {}'s domains", c.full, cd(legend).full));
    }
    if c.is_signature() && !c.tags.iter().any(|t| *t == tag_of(legend)) {
        return Err(format!("{} is another champion's Signature card", c.full));
    }
    if let Some(d) = crate::bans::banned_since(&c.full) {
        return Err(format!("{} is banned in Standard (since {d})", c.full));
    }
    Ok(())
}

/// Every card a `legend` deck may run.
pub fn pool(legend: usize) -> Vec<usize> {
    catalog().deckable().map(|(i, _)| i).filter(|&i| fits(legend, i).is_ok()).collect()
}

fn champ_ok(legend: usize, c: usize) -> bool {
    let t = tag_of(legend);
    cd(c).is_champion_unit() && !t.is_empty() && cd(c).tags.contains(&t)
}

/// A list to start from or learn from.
#[derive(Clone)]
pub struct Source {
    pub name: String,
    pub deck: Deck,
    pub meta_rank: Option<u32>,
    pub starter: bool,
}

/// The meta decks, any extra lists (riftdecks.com) and the starter decks, as sources.
pub fn sources(extra: &[(String, Deck)]) -> Vec<Source> {
    let mut v: Vec<Source> = crate::meta::entries()
        .iter()
        .map(|e| Source {
            name: format!("Meta #{} {} ({})", e.rank, e.legend, e.title),
            deck: e.deck(),
            meta_rank: Some(e.rank),
            starter: false,
        })
        .collect();
    v.extend(extra.iter().map(|(n, d)| Source { name: n.clone(), deck: d.clone(), meta_rank: None, starter: false }));
    for id in [crate::cards::DeckId::Jinx, crate::cards::DeckId::Viktor] {
        let l = id.list();
        v.push(Source {
            name: format!("{} (starter deck)", l.name),
            deck: Deck::from_list(&l),
            meta_rank: None,
            starter: true,
        });
    }
    v
}

/// How much each card is played in lists like this legend's: same legend counts most, then the
/// same domains, then a shared domain. Copies count.
pub fn prior(legend: usize, src: &[Source]) -> HashMap<usize, f32> {
    let ident = cd(legend).doms();
    let mut m: HashMap<usize, f32> = HashMap::new();
    for s in src {
        let Some(l) = s.deck.legend else { continue };
        let li = cd(l).doms();
        let w = if l == legend {
            4.0
        } else if li.len() == ident.len() && li.iter().all(|d| ident.contains(d)) {
            2.0
        } else if li.iter().any(|d| ident.contains(d)) {
            0.6
        } else {
            0.0
        };
        if w == 0.0 {
            continue;
        }
        let w = w * if s.meta_rank.is_some() {
            1.5
        } else if s.starter {
            0.6
        } else {
            1.0
        };
        for (i, n) in s.deck.main_with_champion() {
            *m.entry(i).or_default() += w * n as f32;
        }
    }
    m
}

/// A rough stand-alone value for cards no list plays: cheap, efficient units and cheap
/// interaction first.
pub(crate) fn generic(i: usize) -> f32 {
    let c = cd(i);
    let e = c.energy.unwrap_or(0) as f32;
    if c.is_unit() {
        c.might.unwrap_or(0) as f32 - 0.8 * e + if c.text.is_empty() { 0.0 } else { 0.6 }
    } else {
        0.5 - 0.3 * e
    }
}

// ============================================================================ building

#[derive(Clone, Debug)]
pub struct Built {
    pub deck: Deck,
    pub template: String,
    pub notes: Vec<String>,
}

fn count_of(m: &HashMap<usize, u32>) -> u32 {
    m.values().sum()
}
pub(crate) fn sig_count(m: &HashMap<usize, u32>) -> u32 {
    m.iter().filter(|(i, _)| cd(**i).is_signature()).map(|x| *x.1).sum()
}

/// Build a legal deck for `legend` with the `core` cards (card, copies) locked in.
pub fn build(legend: usize, core: &[(usize, u32)], extra: &[(String, Deck)]) -> Result<Built, String> {
    build_owned(legend, core, extra, None)
}

/// `build`, using only cards you own when `owned` is given: no more copies of a card than you
/// have. Core cards stay as asked (you chose them). Runes are never limited, battlefields you
/// own come first, and a champion you don't own is used only when you own none.
pub fn build_owned(
    legend: usize,
    core: &[(usize, u32)],
    extra: &[(String, Deck)],
    owned: Option<&Owned>,
) -> Result<Built, String> {
    build_from(legend, core, extra, owned, None)
}

/// `build_owned` from a list you chose (`start`: its label and the deck) instead of the closest
/// list it knows. Its cards, Chosen Champion, runes and battlefields stay wherever they're legal, so
/// a legal 40-card list comes out as it went in (minus its sideboard, which `run_from` puts back);
/// core cards are still set to exactly the copies asked for.
pub fn build_from(
    legend: usize,
    core: &[(usize, u32)],
    extra: &[(String, Deck)],
    owned: Option<&Owned>,
    start: Option<&(String, Deck)>,
) -> Result<Built, String> {
    if !cd(legend).is_legend() {
        return Err("Choose a legend".into());
    }
    if let Some((n, d)) = start {
        if d.legend.is_none() {
            return Err(format!("{n} has no legend to start from."));
        }
    }
    let mut notes = vec![];
    let have = |c: usize| owned.map_or(u32::MAX, |o| o.get(&c).copied().unwrap_or(0));
    // core cards: legal, within copy limits, at most 3 Signature cards
    let mut core_m: HashMap<usize, u32> = HashMap::new();
    for &(c, n) in core {
        fits(legend, c)?;
        // the same card listed twice adds up
        let e = core_m.entry(c).or_default();
        *e = (*e + n).clamp(1, cd(c).copy_limit().min(40));
    }
    if count_of(&core_m) > 40 {
        return Err("The core is more than 40 cards".into());
    }
    if sig_count(&core_m) > 3 {
        return Err("At most 3 Signature cards in a deck (CR 103.3.d)".into());
    }
    let ident = cd(legend).doms();
    let src = sources(extra);
    let pr = prior(legend, &src);
    let score = |i: usize| pr.get(&i).copied().unwrap_or(0.0) * 10.0 + generic(i);

    // ---- the starting list
    let shared =
        |d: &Deck| -> u32 { d.main_with_champion().iter().filter(|x| core_m.contains_key(&x.0)).map(|x| x.1).sum() };
    let rank_of = |s: &Source| -> f32 {
        let Some(l) = s.deck.legend else { return -1.0 };
        let li = cd(l).doms();
        let same_ident = li.len() == ident.len() && li.iter().all(|d| ident.contains(d));
        let base = if l == legend {
            1000.0
        } else if same_ident {
            500.0
        } else {
            100.0 * li.iter().filter(|d| ident.contains(d)).count() as f32
        };
        if base == 0.0 {
            return -1.0;
        }
        base + 20.0 * shared(&s.deck) as f32
            + if s.meta_rank.is_some() {
                10.0
            } else if s.starter {
                0.0
            } else {
                5.0
            }
            - s.meta_rank.unwrap_or(30) as f32 * 0.1
    };
    // the list you chose, or the best-ranked one
    let forced = start.map(|(n, d)| Source { name: n.clone(), deck: d.clone(), meta_rank: None, starter: false });
    let tpl = match &forced {
        Some(f) => Some(f),
        None => src.iter().filter(|s| rank_of(s) > 0.0).max_by(|a, b| rank_of(a).partial_cmp(&rank_of(b)).unwrap()),
    };
    let template = tpl.map(|s| s.name.clone()).unwrap_or_else(|| "built from scratch".into());
    if let Some(s) = tpl {
        let l = s.deck.legend.unwrap();
        if l != legend && forced.is_some() {
            notes.push(format!("{} is a {} list, so this keeps what fits {}.", s.name, cd(l).full, cd(legend).full));
        } else if l != legend {
            notes.push(format!(
                "No list for {} yet, so this starts from {} and keeps what fits.",
                cd(legend).full,
                s.name
            ));
        }
    } else {
        notes.push("No list shares these domains, so this is built from scratch.".into());
    }

    // ---- main deck counts, everything illegal for this legend dropped
    let mut m: HashMap<usize, u32> = HashMap::new();
    // dropped cards, grouped by why
    let mut why: Vec<(String, Vec<String>)> = vec![];
    let mut short: Vec<String> = vec![];
    if let Some(s) = tpl {
        for (i, n) in s.deck.main_with_champion() {
            match fits(legend, i) {
                Ok(()) if have(i) < n => {
                    if have(i) > 0 {
                        *m.entry(i).or_default() += have(i);
                    }
                    short.push(format!("{} ×{}", cd(i).full, n - have(i)));
                }
                Ok(()) => *m.entry(i).or_default() += n,
                Err(e) => {
                    let c = cd(i);
                    let r = if crate::bans::banned_since(&c.full).is_some() {
                        "banned in Standard".to_string()
                    } else if catalog().cid(i).is_none() {
                        "not scripted yet".into()
                    } else if c.is_signature() && !c.doms().iter().any(|d| !ident.contains(d)) {
                        "another champion's Signature cards".into()
                    } else if e.contains("domains") {
                        format!("outside {}'s domains", cd(legend).name)
                    } else {
                        e
                    };
                    let item = format!("{} ×{n}", c.full);
                    match why.iter_mut().find(|w| w.0 == r) {
                        Some(w) => w.1.push(item),
                        None => why.push((r, vec![item])),
                    }
                }
            }
        }
    }
    for (r, items) in &why {
        notes.push(format!("Replaced ({r}): {}.", items.join(", ")));
    }
    if !short.is_empty() {
        notes.push(format!("Replaced (not in your collection): {}.", short.join(", ")));
    }
    if owned.is_some() {
        for (&c, &n) in &core_m {
            if have(c) < n {
                notes.push(format!("You asked for {} ×{n} but own {}.", cd(c).full, have(c)));
            }
        }
    }
    for (&c, &n) in &core_m {
        m.insert(c, n);
    }

    // ---- Chosen Champion: a core champion first, then the list's, then the most-played one
    let own = |c: usize| have(c) > 0;
    let champion = core_m
        .keys()
        .copied()
        .filter(|&c| champ_ok(legend, c))
        .max_by(|a, b| score(*a).partial_cmp(&score(*b)).unwrap())
        .or_else(|| {
            tpl.and_then(|s| s.deck.champion).filter(|&c| champ_ok(legend, c) && fits(legend, c).is_ok() && own(c))
        })
        .or_else(|| {
            m.keys()
                .copied()
                .filter(|&c| champ_ok(legend, c) && own(c))
                .max_by(|a, b| score(*a).partial_cmp(&score(*b)).unwrap())
        })
        .or_else(|| {
            pool(legend)
                .into_iter()
                .filter(|&c| champ_ok(legend, c) && own(c))
                .max_by(|a, b| score(*a).partial_cmp(&score(*b)).unwrap())
        })
        .or_else(|| {
            // you own no champion unit for this legend: use the best one anyway, and say so
            let c = tpl
                .and_then(|s| s.deck.champion)
                .filter(|&c| champ_ok(legend, c) && fits(legend, c).is_ok())
                .or_else(|| {
                    pool(legend)
                        .into_iter()
                        .filter(|&c| champ_ok(legend, c))
                        .max_by(|a, b| score(*a).partial_cmp(&score(*b)).unwrap())
                });
            if let Some(c) = c {
                notes.push(format!("You don't own a {} champion unit, so this uses {}.", tag_of(legend), cd(c).full));
            }
            c
        })
        .ok_or_else(|| format!("No playable champion unit for {}", tag_of(legend)))?;
    if !core_m.contains_key(&champion) && count_of(&core_m) >= 40 {
        return Err(format!("The core fills all 40 slots, so there's no room for a Chosen Champion: lock in a {} champion unit or leave a slot free.", tag_of(legend)));
    }
    if m.get(&champion).copied().unwrap_or(0) == 0 {
        m.insert(champion, 1);
    }
    let locked = |c: usize, m: &HashMap<usize, u32>| -> u32 {
        core_m.get(&c).copied().unwrap_or(0).max(if c == champion { 1 } else { 0 }).min(m.get(&c).copied().unwrap_or(0))
    };

    // ---- Signature limit, then trim to 40 (least-played first) or fill (most-played first)
    while sig_count(&m) > 3 {
        let Some(c) = m
            .iter()
            .filter(|(c, n)| cd(**c).is_signature() && **n > locked(**c, &m))
            .map(|x| *x.0)
            .min_by(|a, b| score(*a).partial_cmp(&score(*b)).unwrap())
        else {
            break;
        };
        dec(&mut m, c);
    }
    while count_of(&m) > 40 {
        let Some(c) = m
            .iter()
            .filter(|(c, n)| **n > locked(**c, &m))
            .map(|x| *x.0)
            .min_by(|a, b| score(*a).partial_cmp(&score(*b)).unwrap())
        else {
            break;
        };
        dec(&mut m, c);
    }
    if count_of(&m) < 40 {
        let mut cands = pool(legend);
        cands.sort_by(|a, b| score(*b).partial_cmp(&score(*a)).unwrap());
        'fill: while count_of(&m) < 40 {
            for &c in &cands {
                let have = m.get(&c).copied().unwrap_or(0);
                // core cards stay at exactly the copies asked for
                if core_m.contains_key(&c) || have >= cap(c, 0, owned) || (cd(c).is_signature() && sig_count(&m) >= 3) {
                    continue;
                }
                *m.entry(c).or_default() += 1;
                continue 'fill;
            }
            break;
        }
    }
    if count_of(&m) != 40 {
        if owned.is_some() {
            return Err(format!("Your collection has only {} cards that fit a {} deck (40 needed). Turn off \"Only cards I own\" or add cards to your collection.", count_of(&m), cd(legend).full));
        }
        return Err(format!("Couldn't reach 40 cards for {} ({} found)", cd(legend).full, count_of(&m)));
    }

    // ---- assemble
    let mut d = Deck {
        name: format!("{} theorycraft", cd(legend).name),
        legend: Some(legend),
        champion: Some(champion),
        ..Default::default()
    };
    let mut main: Vec<(usize, u32)> =
        m.into_iter().map(|(c, n)| (c, if c == champion { n - 1 } else { n })).filter(|x| x.1 > 0).collect();
    main.sort_by_key(|x| (type_order(x.0), cd(x.0).energy.unwrap_or(0), cd(x.0).full.clone()));
    d.main = main;
    d.runes = runes_for(&d, tpl.map(|s| &s.deck));
    d.bfs = bfs_for(&ident, tpl.map(|s| &s.deck), &src, owned);
    if owned.is_some() {
        let not: Vec<String> = d.bfs.iter().filter(|&&b| !own(b)).map(|&b| cd(b).full.clone()).collect();
        if !not.is_empty() {
            notes.push(format!("You own fewer than 3 battlefields that fit, so this adds {}.", not.join(", ")));
        }
    }
    let errs: Vec<String> = d.validate().into_iter().filter(|i| i.error).map(|i| i.msg).collect();
    if !errs.is_empty() {
        return Err(errs.join(" "));
    }
    Ok(Built { deck: d, template, notes })
}

/// Copies the builder and tuner may go up to: the copy limit, but past 3 only for a card the list
/// already runs more of ("any number of cards named" Spiderling); never more than you own.
pub(crate) fn cap(c: usize, have: u32, owned: Option<&Owned>) -> u32 {
    let n = cd(c).copy_limit().min(3.max(have));
    owned.map_or(n, |o| n.min(o.get(&c).copied().unwrap_or(0)))
}
fn dec(m: &mut HashMap<usize, u32>, c: usize) {
    if let Some(n) = m.get_mut(&c) {
        *n -= 1;
        if *n == 0 {
            m.remove(&c);
        }
    }
}
fn type_order(i: usize) -> u8 {
    let c = cd(i);
    if c.is_unit() {
        0
    } else if c.ctype == "Spell" {
        1
    } else {
        2
    }
}

/// 12 runes: the starting list's if it has the same domains, else split by how much Power of
/// each domain the deck asks for.
fn runes_for(d: &Deck, tpl: Option<&Deck>) -> Vec<(usize, u32)> {
    let ident = d.identity();
    if let Some(t) = tpl {
        if t.rune_count() == 12
            && t.identity().len() == ident.len()
            && t.runes.iter().all(|(r, _)| cd(*r).doms().iter().all(|x| ident.contains(x)))
        {
            return t.runes.clone();
        }
    }
    let rune = |dm: Dom| catalog().by_name(&format!("{} Rune", dm.name()));
    if ident.len() == 1 {
        return rune(ident[0]).map(|r| vec![(r, 12)]).unwrap_or_default();
    }
    let mut need = vec![1.0f32; ident.len()];
    for (i, n) in d.main_with_champion() {
        let c = cd(i);
        let ds: Vec<usize> = c.doms().iter().filter_map(|x| ident.iter().position(|y| y == x)).collect();
        for &k in &ds {
            need[k] += n as f32 * (1.0 + c.power.unwrap_or(0) as f32) / ds.len() as f32;
        }
    }
    let tot: f32 = need.iter().sum();
    let mut alloc: Vec<u32> = need.iter().map(|x| ((x / tot) * 12.0).round().clamp(3.0, 9.0) as u32).collect();
    while alloc.iter().sum::<u32>() > 12 {
        let k = (0..alloc.len()).max_by_key(|&k| alloc[k]).unwrap();
        alloc[k] -= 1;
    }
    while alloc.iter().sum::<u32>() < 12 {
        let k = (0..alloc.len()).max_by(|a, b| need[*a].partial_cmp(&need[*b]).unwrap()).unwrap();
        alloc[k] += 1;
    }
    ident.iter().zip(alloc).filter_map(|(dm, n)| rune(*dm).map(|r| (r, n))).collect()
}

/// 3 battlefields: the starting list's legal ones, then the most-played in the meta.
fn bfs_for(ident: &[Dom], tpl: Option<&Deck>, src: &[Source], owned: Option<&Owned>) -> Vec<usize> {
    let legal = |b: usize| {
        crate::bans::banned_since(&cd(b).full).is_none()
            && catalog().cid(b).is_some()
            && cd(b).doms().iter().all(|d| ident.contains(d))
    };
    let mut v: Vec<usize> = vec![];
    // with a collection: the ones you own first (same order of preference), then the rest
    if let Some(o) = owned {
        let mine: Vec<usize> = bfs_for(ident, tpl, src, None)
            .into_iter()
            .chain(catalog().deckable().filter(|(_, c)| c.is_battlefield()).map(|(b, _)| b))
            .collect();
        let mut order: Vec<usize> = vec![];
        if let Some(t) = tpl {
            order.extend(t.bfs.iter().copied());
        }
        let mut freq: HashMap<usize, u32> = HashMap::new();
        for s in src {
            for &b in &s.deck.bfs {
                *freq.entry(b).or_default() += 1;
            }
        }
        let mut by: Vec<(usize, u32)> = freq.into_iter().collect();
        by.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        order.extend(by.into_iter().map(|x| x.0));
        order.extend(catalog().deckable().filter(|(_, c)| c.is_battlefield()).map(|(b, _)| b));
        for b in order {
            if v.len() >= 3 {
                break;
            }
            if legal(b) && o.get(&b).copied().unwrap_or(0) > 0 && !v.contains(&b) {
                v.push(b);
            }
        }
        for b in mine {
            if v.len() >= 3 {
                break;
            }
            if !v.contains(&b) && legal(b) {
                v.push(b);
            }
        }
        return v;
    }
    let ok = legal;
    if let Some(t) = tpl {
        for &b in &t.bfs {
            if ok(b) && !v.contains(&b) {
                v.push(b);
            }
        }
    }
    let mut freq: HashMap<usize, u32> = HashMap::new();
    for s in src {
        for &b in &s.deck.bfs {
            *freq.entry(b).or_default() += 1;
        }
    }
    let mut by: Vec<(usize, u32)> = freq.into_iter().collect();
    by.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    for (b, _) in by {
        if v.len() >= 3 {
            break;
        }
        if ok(b) && !v.contains(&b) {
            v.push(b);
        }
    }
    // nothing played enough? any legal battlefield
    for (b, c) in catalog().deckable() {
        if v.len() >= 3 {
            break;
        }
        if c.is_battlefield() && ok(b) && !v.contains(&b) {
            v.push(b);
        }
    }
    v.truncate(3);
    v
}

// ============================================================================ testing

/// Wins (draws count half) out of games.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Record {
    pub wins: f32,
    pub games: u32,
    /** games that hit the step cap (counted as half a win) */
    pub stalls: u32,
}
impl Record {
    pub fn rate(&self) -> f32 {
        if self.games == 0 {
            0.0
        } else {
            self.wins / self.games as f32
        }
    }
    /// 95% range for the true win rate (Wilson score interval: honest at 0% / 100% and small samples).
    pub fn range(&self) -> (f32, f32) {
        if self.games == 0 {
            return (0.0, 1.0);
        }
        let (n, p, z) = (self.games as f32, self.rate(), 1.96f32);
        let d = 1.0 + z * z / n;
        let c = (p + z * z / (2.0 * n)) / d;
        let h = z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt() / d;
        ((c - h).max(0.0), (c + h).min(1.0))
    }
    /// Half the width of `range`.
    pub fn margin(&self) -> f32 {
        let (a, b) = self.range();
        (b - a) / 2.0
    }
    pub fn add(&mut self, o: Record) {
        self.wins += o.wins;
        self.games += o.games;
        self.stalls += o.stalls;
    }
}

/// The meta decks as opponents: (label, legend card, list).
pub fn opponents() -> Vec<(String, usize, DeckList)> {
    crate::meta::entries()
        .iter()
        .filter_map(|e| {
            let d = e.deck();
            let l = d.legend?;
            d.playable().ok().map(|x| (format!("#{} {}", e.rank, e.legend), l, x))
        })
        .collect()
}

pub(crate) fn mix(a: u64, b: u64, c: u64) -> u64 {
    let mut x = a ^ b.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ c.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    x ^= x >> 31;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^ (x >> 29)
}

/// One game of `me` against `opp`, `level` AI on both sides; 1.0 win, 0.0 loss, 0.5 if it stalls.
/// None if `quit` says to stop before the game ends (checked every step: a Hard step can take a second).
/// `search` is how many threads Hard's look-ahead may use (None: its own choice); Hard's pick doesn't
/// depend on it, only how fast it comes.
pub fn play_one(
    me: &DeckList,
    opp: &DeckList,
    seed: u64,
    me_first: bool,
    level: Level,
    search: Option<usize>,
    quit: &dyn Fn() -> bool,
) -> Option<f32> {
    let pol = Policy { threads: search, ..Policy::quick(level) };
    let mut g =
        Game::with_decks([me.clone(), opp.clone()], ["Theory", "Meta"], seed, Some(if me_first { 0 } else { 1 }));
    // nobody reads these games' logs
    g.quiet = true;
    let mut steps = 0;
    while g.winner.is_none() && steps < 8000 {
        if quit() {
            return None;
        }
        if !ai_step_with(&mut g, [&pol, &pol]) {
            break;
        }
        steps += 1;
    }
    Some(match g.winner {
        Some(0) => 1.0,
        Some(_) => 0.0,
        None => 0.5,
    })
}

/// `per` games against each opponent (half on the play), spread over `threads`. Same `seed`, same
/// games: that's what makes two decks comparable on a small sample. Stops (with what's done) when
/// `quit` says so; a game cut short doesn't count.
#[allow(clippy::too_many_arguments)]
pub fn matchups(
    me: &DeckList,
    opps: &[DeckList],
    per: u32,
    seed: u64,
    threads: usize,
    level: Level,
    quit: &(dyn Fn() -> bool + Sync),
    sh: &Shared,
) -> Vec<Record> {
    records(&games(me, opps, per, seed, threads, level, quit, sh, &|_| false), opps.len())
}

/// The games behind `matchups`, one result each (None: not played), in a fixed order: game `k`
/// against every opponent, then game `k + 1`, so a part of them covers the whole meta. Game
/// `(opponent j, k)` is the same whichever order the games run in. After every game `stop` sees the
/// results so far; once it says so, no new game starts and the ones being played are abandoned.
#[allow(clippy::too_many_arguments)]
pub fn games(
    me: &DeckList,
    opps: &[DeckList],
    per: u32,
    seed: u64,
    threads: usize,
    level: Level,
    quit: &(dyn Fn() -> bool + Sync),
    sh: &Shared,
    stop: &(dyn Fn(&[Option<f32>]) -> bool + Sync),
) -> Vec<Option<f32>> {
    let n = opps.len();
    let total = n * per as usize;
    // games side by side already fill the cores: each game's search then stays on its own thread
    let search = if threads > 1 { Some(1) } else { None };
    let next = AtomicUsize::new(0);
    let halt = AtomicBool::new(false);
    let out = Mutex::new(vec![None; total]);
    let quit2 = || quit() || halt.load(Ordering::Relaxed);
    std::thread::scope(|s| {
        for _ in 0..threads.max(1) {
            s.spawn(|| loop {
                if quit2() {
                    return;
                }
                let q = next.fetch_add(1, Ordering::Relaxed);
                if q >= total {
                    return;
                }
                let (j, k) = (q % n, (q / n) as u32);
                let Some(r) = play_one(me, &opps[j], mix(seed, j as u64, k as u64), k % 2 == 0, level, search, &quit2)
                else {
                    return;
                };
                {
                    let mut o = out.lock().unwrap();
                    o[q] = Some(r);
                    if stop(&o) {
                        halt.store(true, Ordering::Relaxed);
                    }
                }
                sh.games.fetch_add(1, Ordering::Relaxed);
            });
        }
    });
    out.into_inner().unwrap()
}

/// Per-opponent records from `games` results (the order `games` uses).
pub fn records(res: &[Option<f32>], n_opp: usize) -> Vec<Record> {
    let mut v = vec![Record::default(); n_opp];
    for (q, r) in res.iter().enumerate() {
        if let Some(r) = *r {
            let o = &mut v[q % n_opp.max(1)];
            o.wins += r;
            o.games += 1;
            if r == 0.5 {
                o.stalls += 1;
            }
        }
    }
    v
}
fn rate_of(res: &[Option<f32>]) -> f32 {
    let (w, n) = res.iter().flatten().fold((0.0f32, 0u32), |a, r| (a.0 + r, a.1 + 1));
    if n == 0 {
        0.0
    } else {
        w / n as f32
    }
}

/// Swaps screened with Normal games before one of them gets games at the run's level.
pub const SCREEN_K: usize = 6;
/// Normal games per meta deck when screening a swap.
pub const NORMAL_PER: u32 = 12;

/// The early stop for a swap's games against a bar: `base` is the current list's result in each
/// game (complete), `bar` the rate the swap must reach over all of them. Once at least a quarter of
/// the games are in, the rest are guessed from the current list's results in them plus the swap's
/// average gain so far, with two standard errors of slack (the gain's spread is taken as at least a
/// quarter of a game, so a run of identical games can't make it sure of itself). Stop when even
/// that can't reach the bar.
fn hopeless(res: &[Option<f32>], base: &[f32], bar: f32) -> bool {
    let n = base.len();
    let done: Vec<(f32, f32)> = res.iter().zip(base).filter_map(|(r, b)| r.map(|r| (r, *b))).collect();
    let k = done.len();
    if k * 4 < n || k == n {
        return false;
    }
    let got: f32 = done.iter().map(|x| x.0).sum();
    let rest: f32 = res.iter().zip(base).filter(|(r, _)| r.is_none()).map(|(_, b)| *b).sum();
    let d: Vec<f32> = done.iter().map(|x| x.0 - x.1).collect();
    let mean = d.iter().sum::<f32>() / k as f32;
    let sd = (d.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / (k as f32 - 1.0).max(1.0)).sqrt().max(0.25);
    let left = (n - k) as f32;
    let best = got + rest + left * (mean + 2.0 * sd / (k as f32).sqrt());
    best < bar * n as f32
}
fn total(v: &[Record]) -> Record {
    let mut t = Record::default();
    for r in v {
        t.add(*r);
    }
    t
}

// ============================================================================ the whole run

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// Seconds to spend trying swaps (0 = don't tune).
    pub tune_secs: u32,
    /// Games per meta deck when comparing two versions while tuning.
    pub tune_games: u32,
    /// Games per meta deck for the final test.
    pub final_games: u32,
    pub threads: usize,
    pub seed: u64,
    /// The AI on both sides of every game, tuning and final test.
    pub level: Level,
    /// Screen swaps with Normal games before playing one out at `level` (see the module notes);
    /// off: every swap is played out at `level` (still stopping early when it can't reach the bar).
    pub screen: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            tune_secs: 300,
            tune_games: 4,
            final_games: 20,
            threads: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).saturating_sub(1).max(1),
            seed: 1,
            level: Level::Hard,
            screen: true,
        }
    }
}

/// What the UI reads while a run is going.
#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub phase: String,
    /// 0..1 through the whole run.
    pub frac: f32,
    pub start_rate: Option<f32>,
    pub best_rate: Option<f32>,
    pub tried: u32,
    /// swaps kept, newest last ("−1 Gust, +1 Stupefy")
    pub kept: Vec<String>,
    /// final test: games done of the total, and when it started (for a time-left estimate)
    pub final_games: (u32, u32),
    pub final_from: Option<Instant>,
}

#[derive(Clone, Debug)]
pub struct Report {
    pub legend: usize,
    pub template: String,
    pub notes: Vec<String>,
    /// The built list before tuning, and the list being reported.
    pub start: Deck,
    pub deck: Deck,
    /// Labels of the meta decks, their legends, and results for `deck`.
    pub opps: Vec<(String, usize)>,
    pub matchups: Vec<Record>,
    pub overall: Record,
    /// The starting list on the same final games.
    pub start_overall: Record,
    /// Tuning ran and its list tested better than the starting list.
    pub tuned: bool,
    pub tried: u32,
    /// Card count changes from the starting list (card, +/- copies).
    pub changes: Vec<(usize, i32)>,
    pub stopped: bool,
    /// the AI that played every game
    pub level: Level,
    /// the label of the list you chose to start from, if you chose one
    pub from: Option<String>,
}

/// Shared between the run (on its own thread) and the UI.
#[derive(Default)]
pub struct Shared {
    /// Stop tuning and go straight to the final test.
    pub stop: AtomicBool,
    /// Abandon the run.
    pub cancel: AtomicBool,
    pub games: AtomicU32,
    pub progress: Mutex<Progress>,
    pub result: Mutex<Option<Result<Report, String>>>,
}

fn set(sh: &Shared, f: impl FnOnce(&mut Progress)) {
    f(&mut sh.progress.lock().unwrap());
}

pub(crate) fn main_map(d: &Deck) -> HashMap<usize, u32> {
    d.main_with_champion().into_iter().collect()
}
pub(crate) fn with_main(d: &Deck, m: &HashMap<usize, u32>) -> Deck {
    let mut e = d.clone();
    let ch = d.champion.unwrap();
    let mut main: Vec<(usize, u32)> =
        m.iter().map(|(&c, &n)| (c, if c == ch { n - 1 } else { n })).filter(|x| x.1 > 0).collect();
    main.sort_by_key(|x| (type_order(x.0), cd(x.0).energy.unwrap_or(0), cd(x.0).full.clone()));
    e.main = main;
    e
}
pub fn changes(a: &Deck, b: &Deck) -> Vec<(usize, i32)> {
    let (ma, mb) = (main_map(a), main_map(b));
    let mut keys: Vec<usize> = ma.keys().chain(mb.keys()).copied().collect();
    keys.sort();
    keys.dedup();
    let mut v: Vec<(usize, i32)> = keys
        .into_iter()
        .map(|k| (k, mb.get(&k).copied().unwrap_or(0) as i32 - ma.get(&k).copied().unwrap_or(0) as i32))
        .filter(|x| x.1 != 0)
        .collect();
    v.sort_by_key(|x| (-x.1, cd(x.0).full.clone()));
    v
}

/// Build, tune and test. Runs to the end (or until `sh.stop`), then puts the report in `sh.result`.
pub fn run(legend: usize, core: Vec<(usize, u32)>, extra: Vec<(String, Deck)>, st: Settings, sh: &Shared) {
    run_owned(legend, core, extra, st, None, sh)
}
/// `run` with only cards you own (see `build_owned`): the tuner never swaps in a card you lack.
pub fn run_owned(
    legend: usize,
    core: Vec<(usize, u32)>,
    extra: Vec<(String, Deck)>,
    st: Settings,
    owned: Option<Owned>,
    sh: &Shared,
) {
    run_from(legend, core, extra, None, st, owned, sh)
}
/// `run_owned` starting from a list you chose (see `build_from`): tuning may change any card but
/// the core and the Chosen Champion, and the final test compares the tuned list with yours.
pub fn run_from(
    legend: usize,
    core: Vec<(usize, u32)>,
    extra: Vec<(String, Deck)>,
    start: Option<(String, Deck)>,
    st: Settings,
    owned: Option<Owned>,
    sh: &Shared,
) {
    let r = run_inner(legend, &core, &extra, start.as_ref(), st, owned.as_ref(), sh);
    *sh.result.lock().unwrap() = Some(r);
}

fn run_inner(
    legend: usize,
    core: &[(usize, u32)],
    extra: &[(String, Deck)],
    from: Option<&(String, Deck)>,
    st: Settings,
    owned: Option<&Owned>,
    sh: &Shared,
) -> Result<Report, String> {
    set(sh, |p| {
        p.phase = "Building the list".into();
        p.frac = 0.0;
    });
    let built = build_from(legend, core, extra, owned, from)?;
    let opps = opponents();
    if opps.is_empty() {
        return Err("No meta decks to test against".into());
    }
    let lists: Vec<DeckList> = opps.iter().map(|o| o.2.clone()).collect();
    let start = built.deck.clone();
    let play = |d: &Deck| d.playable();
    let t0 = Instant::now();
    let n_opp = lists.len() as u32;
    let lv = st.level;
    // tuning stops on Finish now, Cancel or when its time is up (mid-game: a Hard comparison can
    // take minutes); the final test only on Cancel
    let tune_quit = || {
        sh.stop.load(Ordering::Relaxed)
            || sh.cancel.load(Ordering::Relaxed)
            || t0.elapsed().as_secs_f32() >= st.tune_secs as f32
    };
    let final_quit = || sh.cancel.load(Ordering::Relaxed);
    // rough share of the progress bar: tuning by time, the final test by games
    let tune_share = if st.tune_secs > 0 { 0.65 } else { 0.0 };

    // ---- tuning
    let mut cur = start.clone();
    let mut tried = 0u32;
    if st.tune_secs > 0 {
        let src = sources(extra);
        let pr = prior(legend, &src);
        let core_m: HashMap<usize, u32> = core.iter().copied().collect();
        let ch = start.champion.unwrap();
        // candidates in: played in similar lists first, then the rest of the pool by stand-alone value
        let mut ins: Vec<usize> = pool(legend).into_iter().filter(|&c| cap(c, 0, owned) > 0).collect();
        ins.sort_by(|a, b| {
            (pr.get(b).copied().unwrap_or(0.0) * 10.0 + generic(*b))
                .partial_cmp(&(pr.get(a).copied().unwrap_or(0.0) * 10.0 + generic(*a)))
                .unwrap()
        });
        ins.truncate(60);
        let batch_a = mix(st.seed, 1, 0);
        // the Normal screen's games (its own seeds; Normal is much cheaper than the run's level)
        let batch_n = mix(st.seed, 5, 0);
        let never = |_: &[Option<f32>]| false;
        // the screen's Normal games aren't counted in `sh.games` (the pace on screen is the run's level's)
        let quiet_sh = Shared::default();
        set(sh, |p| {
            p.phase = "Testing the starting list".into();
        });
        // the current list's result in every screening game: a swap is judged game by game against it
        let mut cur_a: Vec<f32> =
            games(&play(&cur)?, &lists, st.tune_games, batch_a, st.threads, lv, &tune_quit, sh, &never)
                .into_iter()
                .map(|r| r.unwrap_or(0.5))
                .collect();
        let mut cur_rate = cur_a.iter().sum::<f32>() / cur_a.len().max(1) as f32;
        let screen = st.screen && lv != Level::Normal && lv != Level::Easy;
        let mut cur_n: Vec<f32> = if screen {
            games(&play(&cur)?, &lists, NORMAL_PER, batch_n, st.threads, Level::Normal, &tune_quit, &quiet_sh, &never)
                .into_iter()
                .map(|r| r.unwrap_or(0.5))
                .collect()
        } else {
            vec![]
        };
        set(sh, |p| {
            p.start_rate = Some(cur_rate);
            p.best_rate = Some(cur_rate);
        });
        let mut rng = mix(st.seed, 2, 0) | 1;
        let mut rnd = move |n: usize| {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            (rng % n.max(1) as u64) as usize
        };
        let mut seen: Vec<(usize, usize)> = vec![];
        // the next swap to try from `cur`: None when every pairing has been tried (twice over)
        let mut next_swap = |cur: &Deck, rnd: &mut dyn FnMut(usize) -> usize| -> Option<(Deck, String)> {
            for _ in 0..200 {
                let m = main_map(cur);
                // out: a non-locked copy, least-played cards more often
                let outs: Vec<usize> = m
                    .iter()
                    .filter(|(c, n)| **n > core_m.get(c).copied().unwrap_or(0).max(if **c == ch { 1 } else { 0 }))
                    .map(|x| *x.0)
                    .collect();
                if outs.is_empty() {
                    return None;
                }
                let mut outs_s = outs.clone();
                outs_s.sort_by(|a, b| {
                    pr.get(a).copied().unwrap_or(0.0).partial_cmp(&pr.get(b).copied().unwrap_or(0.0)).unwrap()
                });
                let out = outs_s[rnd(outs_s.len()).min(rnd(outs_s.len()))];
                let sigs = sig_count(&m) - if cd(out).is_signature() { 1 } else { 0 };
                let ok_in: Vec<usize> = ins
                    .iter()
                    .copied()
                    .filter(|&c| {
                        c != out
                            && !core_m.contains_key(&c)
                            && m.get(&c).copied().unwrap_or(0) < cap(c, 0, owned)
                            && !(cd(c).is_signature() && sigs >= 3)
                            && !seen.contains(&(out, c))
                    })
                    .collect();
                if ok_in.is_empty() {
                    // every pairing tried: start over once, and stop if there's still nothing to try
                    if seen.is_empty() {
                        return None;
                    }
                    seen.clear();
                    continue;
                }
                let inn = ok_in[rnd(ok_in.len()).min(rnd(ok_in.len()))];
                seen.push((out, inn));
                // move one copy, or as many as both sides allow (a playset swap) a third of the time
                let room = cap(inn, 0, owned).saturating_sub(m.get(&inn).copied().unwrap_or(0));
                let spare = m[&out] - core_m.get(&out).copied().unwrap_or(0).max(if out == ch { 1 } else { 0 });
                let k = if rnd(3) == 0 { room.min(spare).max(1) } else { 1 };
                let mut m2 = m.clone();
                for _ in 0..k {
                    dec(&mut m2, out);
                    *m2.entry(inn).or_default() += 1;
                }
                let cand = with_main(cur, &m2);
                if cand.validate().iter().any(|i| i.error) || cand.playable().is_err() {
                    continue;
                }
                return Some((cand, format!("−{k} {}, +{k} {}", cd(out).full, cd(inn).full)));
            }
            None
        };
        'tune: while t0.elapsed().as_secs_f32() < st.tune_secs as f32
            && !sh.stop.load(Ordering::Relaxed)
            && !sh.cancel.load(Ordering::Relaxed)
        {
            // a round: screen a few swaps with Normal games, play the best of them out at the run's level
            let mut pick: Option<(Deck, String, Vec<f32>)> = None;
            let mut best_gain = f32::MIN;
            for _ in 0..if screen { SCREEN_K } else { 1 } {
                let Some((cand, label)) = next_swap(&cur, &mut rnd) else {
                    if pick.is_some() {
                        break;
                    }
                    break 'tune;
                };
                tried += 1;
                set(sh, |p| {
                    p.phase = if screen { format!("Screening {label}") } else { format!("Trying {label}") };
                    p.tried = tried;
                    p.frac = tune_share * (t0.elapsed().as_secs_f32() / st.tune_secs as f32).min(1.0);
                });
                if !screen {
                    pick = Some((cand, label, vec![]));
                    break;
                }
                let r = games(
                    &play(&cand)?,
                    &lists,
                    NORMAL_PER,
                    batch_n,
                    st.threads,
                    Level::Normal,
                    &tune_quit,
                    &quiet_sh,
                    &never,
                );
                if tune_quit() {
                    break 'tune;
                }
                let rn: Vec<f32> = r.into_iter().map(|x| x.unwrap_or(0.5)).collect();
                let gain = rn.iter().zip(&cur_n).map(|(a, b)| a - b).sum::<f32>() / rn.len().max(1) as f32;
                // only a swap Normal doesn't call worse gets played out
                if gain >= 0.0 && gain > best_gain {
                    best_gain = gain;
                    pick = Some((cand, label, rn));
                }
            }
            let Some((cand, label, cand_n)) = pick else { continue };
            set(sh, |p| p.phase = format!("Trying {label}"));
            let cl = play(&cand)?;
            // the shared games, stopping once the swap clearly can't beat the current list by 2 points
            let bar = cur_rate + 0.02;
            let stop_a = |r: &[Option<f32>]| hopeless(r, &cur_a, bar);
            let res_a = games(&cl, &lists, st.tune_games, batch_a, st.threads, lv, &tune_quit, sh, &stop_a);
            // cut short: a rate on part of the games isn't comparable
            if tune_quit() {
                break;
            }
            if res_a.iter().any(|r| r.is_none()) || rate_of(&res_a) < bar {
                continue;
            }
            let r_c = rate_of(&res_a);
            // looks better on the shared games: confirm both on fresh ones
            let batch_b = mix(st.seed, 3, tried as u64);
            let old_b: Vec<f32> =
                games(&play(&cur)?, &lists, st.tune_games, batch_b, st.threads, lv, &tune_quit, sh, &never)
                    .into_iter()
                    .map(|r| r.unwrap_or(0.5))
                    .collect();
            if tune_quit() {
                break;
            }
            let r_old = old_b.iter().sum::<f32>() / old_b.len().max(1) as f32;
            let stop_b = |r: &[Option<f32>]| hopeless(r, &old_b, r_old);
            let res_b = games(&cl, &lists, st.tune_games, batch_b, st.threads, lv, &tune_quit, sh, &stop_b);
            // stopped part-way through the check: don't keep a swap on half the games
            if tune_quit() {
                break;
            }
            if res_b.iter().all(|r| r.is_some()) && rate_of(&res_b) >= r_old {
                cur = cand;
                cur_rate = r_c;
                cur_a = res_a.into_iter().map(|r| r.unwrap_or(0.5)).collect();
                if screen {
                    cur_n = cand_n;
                }
                set(sh, |p| {
                    p.best_rate = Some(cur_rate);
                    p.kept.push(label);
                });
            }
        }
    }
    if sh.cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    let stopped = sh.stop.load(Ordering::Relaxed);
    // ---- final test: starting list and tuned list on the same fresh games
    sh.stop.store(false, Ordering::Relaxed);
    let batch_f = mix(st.seed, 4, 0);
    let g0 = sh.games.load(Ordering::Relaxed);
    let is_tuned = !changes(&start, &cur).is_empty();
    let final_games = if is_tuned { 2 } else { 1 } * st.final_games * n_opp;
    set(sh, |p| {
        p.phase = if is_tuned { "Final test: tuned list vs the meta".into() } else { "Final test vs the meta".into() };
    });
    let watch_from = g0;
    set(sh, |p| {
        p.final_games = (0, final_games);
        p.final_from = Some(Instant::now());
    });
    let progress_final = |sh: &Shared| {
        let done = sh.games.load(Ordering::Relaxed) - watch_from;
        set(sh, |p| {
            p.frac = tune_share + (1.0 - tune_share) * (done as f32 / final_games.max(1) as f32).min(1.0);
            p.final_games = (done.min(final_games), final_games);
        });
    };
    let res_cur = std::thread::scope(|s| {
        let h = s
            .spawn(|| matchups(&play(&cur).unwrap(), &lists, st.final_games, batch_f, st.threads, lv, &final_quit, sh));
        while !h.is_finished() {
            progress_final(sh);
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        h.join().unwrap()
    });
    let res_start = if is_tuned {
        set(sh, |p| p.phase = "Final test: starting list on the same games".into());
        std::thread::scope(|s| {
            let h = s.spawn(|| {
                matchups(&play(&start).unwrap(), &lists, st.final_games, batch_f, st.threads, lv, &final_quit, sh)
            });
            while !h.is_finished() {
                progress_final(sh);
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            h.join().unwrap()
        })
    } else {
        res_cur.clone()
    };
    if sh.cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    let (t_cur, t_start) = (total(&res_cur), total(&res_start));
    // keep the tuned list only if it also tests better on games it was never tuned on
    let tuned = is_tuned && t_cur.rate() >= t_start.rate();
    let (deck, mu) = if tuned || !is_tuned { (cur, res_cur) } else { (start.clone(), res_start) };
    let mut notes = built.notes.clone();
    if is_tuned && !tuned {
        notes.push("The tuned list didn't hold up on fresh games, so this shows the starting list.".into());
    }
    if stopped {
        notes.push("Tuning was stopped early.".into());
    }
    set(sh, |p| {
        p.phase = "Done".into();
        p.frac = 1.0;
    });
    let mut deck = deck;
    deck.name = format!("{} theorycraft", cd(legend).name);
    // your list's sideboard and card printings come back (games don't use them), if still legal
    if let Some((_, f)) = from {
        deck.codes = f.codes.clone();
        if !f.side.is_empty() {
            let mut d2 = deck.clone();
            d2.side = f.side.clone();
            if d2.validate().iter().any(|i| i.error) {
                notes.push("Your sideboard no longer fits the tuned list (copy limits), so it was left off.".into());
            } else {
                deck = d2;
            }
        }
    }
    Ok(Report {
        legend,
        template: built.template,
        notes,
        changes: changes(&start, &deck),
        start,
        overall: total(&mu),
        matchups: mu,
        opps: opps.iter().map(|o| (o.0.clone(), o.1)).collect(),
        deck,
        start_overall: t_start,
        tuned,
        tried,
        stopped,
        level: st.level,
        from: from.map(|f| f.0.clone()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_legend_gets_a_legal_deck() {
        let mut fails = vec![];
        for l in legends() {
            if let Err(e) = build(l, &[], &[]) {
                fails.push(format!("{}: {e}", cd(l).full));
            }
        }
        assert!(fails.is_empty(), "{fails:?}");
    }
    #[test]
    fn core_cards_are_locked_in() {
        let jinx = catalog().by_name("Jinx, Loose Cannon").unwrap();
        let gust = catalog().by_name("Gust");
        let falling = catalog().by_name("Falling Star").unwrap();
        let mut core = vec![(falling, 3)];
        if let Some(g) = gust {
            if fits(jinx, g).is_ok() {
                core.push((g, 2));
            }
        }
        let b = build(jinx, &core, &[]).unwrap();
        let m = main_map(&b.deck);
        for (c, n) in core {
            assert_eq!(m.get(&c).copied(), Some(n), "{} locked at {n}", cd(c).full);
        }
        assert!(b.deck.is_legal());
        assert_eq!(b.deck.main_count(), 40);
    }
    #[test]
    fn off_identity_core_is_refused() {
        let jinx = catalog().by_name("Jinx, Loose Cannon").unwrap();
        let off = catalog()
            .deckable()
            .map(|(i, _)| i)
            .find(|&i| {
                let c = cd(i);
                (c.is_unit() || c.ctype == "Spell")
                    && !c.doms().is_empty()
                    && !c.doms().iter().all(|d| cd(jinx).doms().contains(d))
            })
            .unwrap();
        assert!(build(jinx, &[(off, 2)], &[]).is_err());
    }
    #[test]
    fn ranges_are_honest_at_the_edges() {
        let r = Record { wins: 4.0, games: 4, stalls: 0 };
        let (lo, hi) = r.range();
        assert!(hi == 1.0 && lo < 0.55 && lo > 0.4, "4 of 4 is not proof of 100%: {lo}");
        let r = Record { wins: 200.0, games: 400, stalls: 0 };
        assert!((r.margin() - 0.049).abs() < 0.003);
        assert_eq!(Record::default().range(), (0.0, 1.0));
    }
    #[test]
    fn any_number_cards_dont_overflow_or_flood() {
        // Spiderling: "any number of cards named". The builder caps new copies at 3, and the tuner's
        // room arithmetic can't underflow when the list already runs more.
        let Some(sp) = catalog().by_name("Spiderling") else { return };
        assert_eq!(cap(sp, 0, None), 3);
        assert_eq!(cap(sp, 6, None), 6);
        assert_eq!(cap(sp, 0, None).saturating_sub(6), 0);
    }
    #[test]
    fn owned_only_never_uses_more_than_you_have() {
        let jinx = catalog().by_name("Jinx, Loose Cannon").unwrap();
        let free = build(jinx, &[], &[]).unwrap().deck;
        // own every card in the free build but one copy short of each 3-of, plus a deep pool of other cards
        let mut own: Owned = Owned::new();
        for (i, n) in free.main_with_champion() {
            own.insert(i, n.saturating_sub(1).max(1));
        }
        for &b in free.bfs.iter().skip(1) {
            own.insert(b, 1);
        }
        for i in pool(jinx) {
            own.entry(i).or_insert(3);
        }
        let b = build_owned(jinx, &[], &[], Some(&own)).unwrap();
        for (i, n) in b.deck.main_with_champion() {
            assert!(n <= own.get(&i).copied().unwrap_or(0), "{} ×{n}, own {:?}", cd(i).full, own.get(&i));
        }
        assert!(b.notes.iter().any(|n| n.contains("not in your collection")), "{:?}", b.notes);
        assert!(b.deck.validate().iter().all(|i| !i.error));
        // the two owned battlefields come first, a third is added and named
        assert!(free.bfs.iter().skip(1).all(|x| b.deck.bfs.contains(x)));
        // too small a collection: a clear error
        let tiny: Owned = free.main_with_champion().into_iter().take(3).collect();
        let e = build_owned(jinx, &[], &[], Some(&tiny)).unwrap_err();
        assert!(e.contains("Your collection has only"), "{e}");
    }
    #[test]
    fn an_owned_only_run_keeps_the_tuned_list_inside_the_collection() {
        let jinx = catalog().by_name("Jinx, Loose Cannon").unwrap();
        let mut own: Owned = Owned::new();
        for (k, i) in pool(jinx).into_iter().enumerate() {
            own.insert(i, [1, 2, 3][k % 3]);
        }
        let sh = Shared::default();
        run_owned(
            jinx,
            vec![],
            vec![],
            Settings {
                tune_secs: 3,
                tune_games: 1,
                final_games: 1,
                threads: 2,
                seed: 9,
                level: Level::Normal,
                screen: true,
            },
            Some(own.clone()),
            &sh,
        );
        let r = sh.result.lock().unwrap().clone().unwrap().unwrap();
        for d in [&r.start, &r.deck] {
            for (i, n) in d.main_with_champion() {
                assert!(n <= own.get(&i).copied().unwrap_or(0), "{} ×{n}", cd(i).full);
            }
        }
    }
    #[test]
    fn games_match_matchups_and_stop_when_told() {
        let me = crate::meta::entries()[0].deck().playable().unwrap();
        let opps: Vec<DeckList> = opponents().into_iter().take(3).map(|o| o.2).collect();
        let sh = Shared::default();
        let never = || false;
        let all = games(&me, &opps, 2, 11, 2, Level::Normal, &never, &sh, &|_| false);
        assert!(all.iter().all(|r| r.is_some()) && all.len() == 6);
        // the same games, whatever the grouping
        assert_eq!(records(&all, 3), matchups(&me, &opps, 2, 11, 2, Level::Normal, &never, &sh));
        // the same game, played again on its own
        let again = games(&me, &opps, 2, 11, 1, Level::Normal, &never, &sh, &|_| false);
        assert_eq!(all, again);
        // told to stop after the first result: nothing new starts (one game per thread was under way)
        let cut = games(&me, &opps, 2, 11, 1, Level::Normal, &never, &sh, &|r| r.iter().flatten().count() >= 1);
        assert_eq!(cut.iter().flatten().count(), 1, "{cut:?}");
        assert_eq!(cut[0], all[0]);
    }
    #[test]
    fn hopeless_waits_for_a_quarter_then_stops_only_losers() {
        // the current list wins half of 40 games; the bar is 52%
        let base: Vec<f32> = (0..40).map(|i: usize| if i.is_multiple_of(2) { 1.0 } else { 0.0 }).collect();
        let bar = 0.52;
        let first = |k: usize, f: &dyn Fn(usize) -> f32| -> Vec<Option<f32>> {
            (0..40).map(|i| if i < k { Some(f(i)) } else { None }).collect()
        };
        // a swap that loses every game the current list won: not before a quarter, then stopped
        let worse = |_: usize| 0.0;
        assert!(!hopeless(&first(9, &worse), &base, bar), "too early to tell");
        assert!(hopeless(&first(12, &worse), &base, bar));
        // the same as the current list, game for game: kept going while the rest could still lift
        // it over the bar, stopped once they can't (one game left can't add 2 points)
        let same = |i: usize| base[i];
        for k in [10, 20, 30] {
            assert!(!hopeless(&first(k, &same), &base, bar), "even after {k}");
        }
        assert!(hopeless(&first(39, &same), &base, bar));
        // better: never stopped
        let better = |_: usize| 1.0;
        assert!(!hopeless(&first(20, &better), &base, bar));
        // all the games in: the caller decides on the full rate
        assert!(!hopeless(&first(40, &worse), &base, bar));
    }
    #[test]
    fn cancel_and_stop() {
        let l = catalog().by_name("Jinx, Loose Cannon").unwrap();
        let sh = Shared::default();
        sh.cancel.store(true, Ordering::Relaxed);
        run(
            l,
            vec![],
            vec![],
            Settings {
                tune_secs: 30,
                tune_games: 1,
                final_games: 2,
                threads: 2,
                seed: 3,
                level: Level::Normal,
                screen: true,
            },
            &sh,
        );
        assert!(matches!(sh.result.lock().unwrap().clone(), Some(Err(e)) if e == "Cancelled"));
        let sh = Shared::default();
        sh.stop.store(true, Ordering::Relaxed);
        run(
            l,
            vec![],
            vec![],
            Settings {
                tune_secs: 30,
                tune_games: 1,
                final_games: 2,
                threads: 2,
                seed: 3,
                level: Level::Normal,
                screen: true,
            },
            &sh,
        );
        let r = sh.result.lock().unwrap().clone().unwrap().unwrap();
        assert!(
            r.stopped && r.matchups.iter().all(|m| m.games == 2),
            "stop skips tuning but still runs the final test"
        );
    }
    #[test]
    fn hard_is_the_default_and_a_cancel_stops_mid_game() {
        assert_eq!(Settings::default().level, Level::Hard, "theorycraft plays the hardest AI unless told otherwise");
        let opps = opponents();
        let (me, opp) = (opps[0].2.clone(), opps[1].2.clone());
        // one full Hard game counts
        let sh = Shared::default();
        let never = || false;
        let r = matchups(&me, std::slice::from_ref(&opp), 1, 5, 1, Level::Hard, &never, &sh);
        assert_eq!(r[0].games, 1);
        // a cancel lands inside a slow Hard game: it stops within a step or two, and the game doesn't count
        let sh = Shared::default();
        let t = Instant::now();
        let r = std::thread::scope(|s| {
            let h = s.spawn(|| {
                matchups(
                    &me,
                    std::slice::from_ref(&opp),
                    4,
                    6,
                    1,
                    Level::Hard,
                    &|| sh.cancel.load(Ordering::Relaxed),
                    &sh,
                )
            });
            std::thread::sleep(std::time::Duration::from_millis(300));
            sh.cancel.store(true, Ordering::Relaxed);
            h.join().unwrap()
        });
        assert_eq!(r[0].games, 0, "a game cut short isn't counted");
        assert!(t.elapsed().as_secs_f32() < 3.0, "stopped quickly: {:?}", t.elapsed());
        // tuning keeps to its time even when one Hard comparison would take minutes
        let l = catalog().by_name("Jinx, Loose Cannon").unwrap();
        let sh = Shared::default();
        let t = Instant::now();
        run(
            l,
            vec![],
            vec![],
            Settings {
                tune_secs: 2,
                tune_games: 4,
                final_games: 0,
                threads: 2,
                seed: 3,
                level: Level::Hard,
                screen: true,
            },
            &sh,
        );
        let rep = sh.result.lock().unwrap().clone().unwrap().unwrap();
        assert!(t.elapsed().as_secs_f32() < 8.0, "tuning ran past its 2 s: {:?}", t.elapsed());
        assert_eq!((rep.tried, rep.level), (0, Level::Hard));
    }
    #[test]
    fn a_chosen_list_is_the_starting_list() {
        // every legal, playable bundled meta and top list comes out of the builder as it went in
        let mut lists: Vec<(String, Deck)> =
            crate::meta::bundled().iter().map(|e| (format!("meta {}", e.legend), e.deck())).collect();
        lists.extend(crate::top::bundled().iter().map(|e| (format!("top {}", e.short()), e.deck())));
        let srt = |v: &Vec<(usize, u32)>| {
            let mut v = v.clone();
            v.sort();
            v
        };
        let mut checked = 0;
        for (n, d) in &lists {
            if !d.is_legal() || d.playable().is_err() {
                continue;
            }
            let l = d.legend.unwrap();
            let b = build_from(l, &[], &[], None, Some(&(n.clone(), d.clone()))).unwrap_or_else(|e| panic!("{n}: {e}"));
            assert_eq!(b.template, *n);
            assert_eq!(main_map(&b.deck), main_map(d), "{n}: main deck kept");
            assert_eq!(
                (b.deck.champion, b.deck.bfs.clone(), srt(&b.deck.runes)),
                (d.champion, d.bfs.clone(), srt(&d.runes)),
                "{n}: champion, battlefields, runes kept"
            );
            assert!(b.notes.is_empty(), "{n}: {:?}", b.notes);
            checked += 1;
        }
        assert!(checked >= 40, "only {checked} lists checked");
        let ekko = crate::top::bundled().iter().find(|e| e.legend.starts_with("Ekko")).unwrap().deck();
        let l = ekko.legend.unwrap();
        // a short list is filled to 40 around what's there; locked core copies still win
        let mut short = ekko.clone();
        short.main.remove(0);
        let b = build_from(l, &[], &[], None, Some(&("short".into(), short.clone()))).unwrap();
        assert_eq!(b.deck.main_count(), 40);
        for (c, k) in short.main_with_champion() {
            assert!(main_map(&b.deck).get(&c).copied().unwrap_or(0) >= k, "{} kept", cd(c).full);
        }
        let (c0, k0) = (ekko.main[1].0, ekko.main[1].1);
        let want = if k0 > 1 { 1 } else { cd(c0).copy_limit().min(3) };
        let b = build_from(l, &[(c0, want)], &[], None, Some(&("core".into(), ekko.clone()))).unwrap();
        assert_eq!(main_map(&b.deck).get(&c0).copied(), Some(want), "core copies win over the list's");
        // no legend: refused
        let mut nol = ekko.clone();
        nol.legend = None;
        assert!(build_from(l, &[], &[], None, Some(&("nol".into(), nol))).is_err());
        // a run from your list: no tuning, its sideboard comes back, and the report names it
        let mut mine = ekko.clone();
        mine.name = "My Ekko".into();
        if mine.side.is_empty() {
            // one copy of a card the main deck doesn't run
            if let Some(c) = pool(l).into_iter().find(|&c| !main_map(&mine).contains_key(&c) && !cd(c).is_signature()) {
                mine.side = vec![(c, 1)];
            }
        }
        assert!(mine.is_legal(), "{:?}", mine.validate());
        let sh = Shared::default();
        run_from(
            l,
            vec![],
            vec![],
            Some(("My Ekko".into(), mine.clone())),
            Settings {
                tune_secs: 0,
                tune_games: 1,
                final_games: 0,
                threads: 1,
                seed: 2,
                level: Level::Normal,
                screen: true,
            },
            None,
            &sh,
        );
        let r = sh.result.lock().unwrap().clone().unwrap().unwrap();
        assert_eq!((r.template.as_str(), r.from.as_deref()), ("My Ekko", Some("My Ekko")));
        assert_eq!(main_map(&r.deck), main_map(&mine));
        assert_eq!(srt(&r.deck.side), srt(&mine.side), "sideboard put back");
        assert!(r.changes.is_empty());
    }
    #[test]
    fn a_full_core_needs_a_champion() {
        let l = catalog().by_name("Jinx, Loose Cannon").unwrap();
        let plain: Vec<usize> = pool(l)
            .into_iter()
            .filter(|&i| !cd(i).is_champion_unit() && !cd(i).is_signature() && cd(i).copy_limit() >= 3)
            .take(14)
            .collect();
        let mut core: Vec<(usize, u32)> = plain[..13].iter().map(|&i| (i, 3)).collect();
        core.push((plain[13], 1));
        assert_eq!(core.iter().map(|x| x.1).sum::<u32>(), 40);
        assert!(build(l, &core, &[]).unwrap_err().contains("no room for a Chosen Champion"));
    }
    #[test]
    fn a_short_run_reports_every_matchup() {
        let l = catalog().by_name("Jinx, Loose Cannon").unwrap();
        let sh = Shared::default();
        run(
            l,
            vec![],
            vec![],
            Settings {
                tune_secs: 2,
                tune_games: 1,
                final_games: 2,
                threads: 2,
                seed: 3,
                level: Level::Normal,
                screen: true,
            },
            &sh,
        );
        let r = sh.result.lock().unwrap().clone().unwrap().unwrap();
        assert_eq!(r.matchups.len(), opponents().len());
        assert!(r.matchups.iter().all(|m| m.games == 2));
        assert!(r.deck.is_legal());
    }
}
