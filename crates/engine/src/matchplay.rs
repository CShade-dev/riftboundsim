//! Match play: choosing battlefields before each game and Best-of-3 matches.
//!
//! The AI makes its own match decisions (which battlefield, which sideboard swaps) by playing quick
//! Normal-vs-Normal games. It never looks at your decklist or your battlefield pick: it only knows
//! your legend (public), the battlefields you played earlier in the match and the cards you showed
//! in earlier games. From those it guesses your deck with the theorycraft builder and tests
//! against that guess.

use crate::cards::{Cid, DeckList};
use crate::catalog::catalog;
use crate::decks::Deck;
use crate::game::Game;
use crate::theory::{self, Shared};
use std::collections::HashMap;

fn cd(i: usize) -> &'static crate::catalog::CardData {
    catalog().get(i)
}

/// The same list with one battlefield: that's the one it plays (the setup picks among a deck's
/// battlefields, and with one there's nothing to pick).
pub fn with_bf(d: &DeckList, bf: Cid) -> DeckList {
    DeckList { bfs: vec![bf], ..d.clone() }
}

/// Cards `pi` showed during a finished game: everything that ended up public (trash, banishment,
/// the board, and a Chosen Champion that left the Champion Zone). Tokens aren't cards in a deck.
pub fn shown_cards(g: &Game, pi: usize) -> Vec<(usize, u32)> {
    let mut m: HashMap<usize, u32> = HashMap::new();
    let p = &g.players[pi];
    let mut add = |id: Cid| {
        let d = crate::cards::def(id);
        if !d.token {
            *m.entry(id.idx()).or_default() += 1;
        }
    };
    for c in p.trash.iter().chain(p.banished.iter()) {
        add(c.id);
    }
    for u in g.units() {
        if u.owner == pi && !u.copy {
            add(u.orig_id.unwrap_or(u.id));
        }
    }
    for x in &p.gear {
        if x.owner == pi {
            add(x.id);
        }
    }
    if p.champion.is_none() {
        add(p.champion_id);
    } // it was played from the Champion Zone at some point
    let mut v: Vec<(usize, u32)> = m.into_iter().map(|(i, n)| (i, n.min(cd(i).copy_limit().min(3)))).collect();
    v.sort();
    v
}

/// Merge what was seen this game into what was seen before: the most copies seen in any one game.
pub fn merge_seen(seen: &mut Vec<(usize, u32)>, game: &[(usize, u32)]) {
    for &(i, n) in game {
        match seen.iter_mut().find(|x| x.0 == i) {
            Some(x) => x.1 = x.1.max(n),
            None => seen.push((i, n)),
        }
    }
}

/// The AI's guess at your deck: a legal list for your legend that runs every card it has seen
/// (as many copies as it saw), filled the way the theorycraft builder fills lists. Battlefields
/// it has seen you play replace the guessed ones.
pub fn opponent_model(legend: usize, seen: &[(usize, u32)], seen_bfs: &[usize]) -> Option<DeckList> {
    // only what fits a legal deck for that legend, and leave room for the rest of the list
    let mut core: Vec<(usize, u32)> = seen.iter().copied().filter(|&(i, _)| theory::fits(legend, i).is_ok()).collect();
    core.sort_by_key(|x| std::cmp::Reverse(x.1));
    let mut total = 0;
    let mut sigs = 0;
    core.retain(|&(i, n)| {
        let s = if cd(i).is_signature() { n } else { 0 };
        if total + n > 30 || sigs + s > 3 {
            return false;
        }
        total += n;
        sigs += s;
        true
    });
    let b = theory::build(legend, &core, &[]).or_else(|_| theory::build(legend, &[], &[])).ok()?;
    let mut list = b.deck.playable().ok()?;
    let bfs: Vec<Cid> = seen_bfs.iter().filter_map(|&i| catalog().cid(i)).collect();
    if !bfs.is_empty() {
        list.bfs = bfs;
    }
    Some(list)
}

/// Quick games between Bo3 games (sideboarding, battlefield picks): the Normal AI, so the wait stays short.
fn rate(me: &DeckList, opp: &DeckList, per: u32, seed: u64, threads: usize) -> f32 {
    theory::matchups(
        me,
        std::slice::from_ref(opp),
        per,
        seed,
        threads,
        crate::ai::Level::Normal,
        &|| false,
        &Shared::default(),
    )[0]
    .rate()
}

/// Which of `options` the AI plays this game: the one its deck wins the most quick games with
/// against `opp` (your guessed deck, playing one of its battlefields at random), on the same seeds.
pub fn pick_battlefield(
    me: &DeckList,
    options: &[Cid],
    opp: &DeckList,
    per: u32,
    seed: u64,
    threads: usize,
) -> (Cid, Vec<(Cid, f32)>) {
    if options.len() <= 1 {
        return (options.first().copied().unwrap_or(me.bfs[0]), vec![]);
    }
    let scores: Vec<(Cid, f32)> =
        options.iter().map(|&b| (b, rate(&with_bf(me, b), opp, per, seed, threads))).collect();
    let best = scores.iter().copied().fold(scores[0], |a, b| if b.1 > a.1 { b } else { a });
    (best.0, scores)
}

/// One sideboard change: `k` copies of `out` (main deck) for `inn` (sideboard).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swap {
    pub out: usize,
    pub inn: usize,
    pub k: u32,
}

/// Apply a 1-for-1 swap (Tournament Rules 403.4); None if the cards aren't there.
pub fn apply_swap(d: &Deck, s: Swap) -> Option<Deck> {
    let mut e = d.clone();
    let mo = e.main.iter_mut().find(|x| x.0 == s.out)?;
    if mo.1 < s.k {
        return None;
    }
    mo.1 -= s.k;
    let si = e.side.iter_mut().find(|x| x.0 == s.inn)?;
    if si.1 < s.k {
        return None;
    }
    si.1 -= s.k;
    match e.main.iter_mut().find(|x| x.0 == s.inn) {
        Some(x) => x.1 += s.k,
        None => e.main.push((s.inn, s.k)),
    }
    match e.side.iter_mut().find(|x| x.0 == s.out) {
        Some(x) => x.1 += s.k,
        None => e.side.push((s.out, s.k)),
    }
    e.main.retain(|x| x.1 > 0);
    e.side.retain(|x| x.1 > 0);
    Some(e)
}

/// The AI's sideboarding between games: for each sideboard card it tries the one or two main-deck
/// cards it most resembles (same type, closest cost), keeps the swaps that win clearly more quick
/// games against `opp` and still do on fresh games, at most `max` of them. Returns the new deck
/// and the swaps made.
pub fn sideboard(me: &Deck, opp: &DeckList, per: u32, max: usize, seed: u64, threads: usize) -> (Deck, Vec<Swap>) {
    let Ok(base_list) = me.playable() else { return (me.clone(), vec![]) };
    let Some(legend) = me.legend else { return (me.clone(), vec![]) };
    let ty = |i: usize| {
        let c = cd(i);
        if c.is_unit() {
            0
        } else if c.ctype == "Spell" {
            1
        } else {
            2
        }
    };
    let mut cands: Vec<Swap> = vec![];
    for &(s, ks) in &me.side {
        if theory::fits(legend, s).is_err() {
            continue;
        }
        // `main` never holds the Chosen Champion itself, so any of it can go out
        let mut outs: Vec<(usize, u32)> = me.main.clone();
        outs.sort_by_key(|&(m, n)| {
            ((ty(m) != ty(s)) as i32, (cd(m).energy.unwrap_or(0) - cd(s).energy.unwrap_or(0)).abs(), n)
        });
        for &(m, n) in outs.iter().take(2) {
            cands.push(Swap { out: m, inn: s, k: ks.min(n) });
        }
    }
    if cands.is_empty() {
        return (me.clone(), vec![]);
    }
    let base = rate(&base_list, opp, per, seed, threads);
    let mut scored: Vec<(Swap, f32)> = cands
        .into_iter()
        .filter_map(|s| {
            let d = apply_swap(me, s)?;
            if d.validate().iter().any(|i| i.error) {
                return None;
            }
            let l = d.playable().ok()?;
            Some((s, rate(&l, opp, per, seed, threads)))
        })
        .filter(|x| x.1 >= base + 0.08)
        .collect();
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    // keep the best ones that hold up on fresh games, one at a time, never reusing a card
    let mut deck = me.clone();
    let mut made: Vec<Swap> = vec![];
    for (k, (s, _)) in scored.into_iter().enumerate() {
        if made.len() >= max {
            break;
        }
        if made.iter().any(|m| m.out == s.out || m.inn == s.inn) {
            continue;
        }
        let Some(next) = apply_swap(&deck, s) else { continue };
        let (Ok(a), Ok(b)) = (deck.playable(), next.playable()) else { continue };
        let fresh = seed ^ (0x51_7C_C1_B7 * (k as u64 + 1));
        if rate(&b, opp, per, fresh, threads) >= rate(&a, opp, per, fresh, threads) {
            deck = next;
            made.push(s);
        }
    }
    (deck, made)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::DeckId;
    fn meta_deck(k: usize) -> Deck {
        crate::meta::entries()[k].deck()
    }

    #[test]
    fn the_model_keeps_what_it_saw_and_is_legal() {
        let jinx = catalog().by_name("Jinx, Loose Cannon").unwrap();
        let star = catalog().by_name("Falling Star").unwrap();
        let m = opponent_model(jinx, &[(star, 2)], &[]).unwrap();
        assert_eq!(m.main.iter().find(|x| x.0.idx() == star).map(|x| x.1), Some(2));
        assert!(!m.bfs.is_empty());
        let peak = catalog().by_name("Targon's Peak").unwrap();
        let m = opponent_model(jinx, &[], &[peak]).unwrap();
        assert_eq!(m.bfs, vec![catalog().cid(peak).unwrap()], "battlefields it saw you play");
    }
    #[test]
    fn swaps_are_one_for_one_and_stay_legal() {
        let d = meta_deck(0);
        let (s, _) = d.side[0];
        let out = d.main.iter().find(|x| x.1 >= 1 && Some(x.0) != d.champion).unwrap().0;
        let e = apply_swap(&d, Swap { out, inn: s, k: 1 }).unwrap();
        assert_eq!(e.main_count(), d.main_count());
        assert_eq!(e.side.iter().map(|x| x.1).sum::<u32>(), d.side.iter().map(|x| x.1).sum::<u32>());
        assert!(apply_swap(&d, Swap { out, inn: s, k: 99 }).is_none());
    }
    #[test]
    fn ai_picks_one_of_its_options_and_sideboards_legally() {
        let me = meta_deck(1).playable().unwrap();
        let opp = Deck::from_list(&DeckId::Jinx.list()).playable().unwrap();
        let opts: Vec<Cid> = me.bfs.iter().copied().take(2).collect();
        let (b, scores) = pick_battlefield(&me, &opts, &opp, 2, 7, 2);
        assert!(opts.contains(&b) && scores.len() == 2);
        assert_eq!(pick_battlefield(&me, &opts[..1], &opp, 2, 7, 2).0, opts[0], "one option left: no sims");
        let (d, made) = sideboard(&meta_deck(1), &opp, 2, 2, 9, 2);
        assert!(d.is_legal() && made.len() <= 2 && d.main_count() == 40);
    }
    #[test]
    fn shown_cards_come_from_a_real_game() {
        let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["A", "B"], 3, Some(0));
        let p = crate::ai::Policy::default();
        for _ in 0..3000 {
            if g.winner.is_some() {
                break;
            }
            crate::ai::ai_step_with(&mut g, [&p, &p]);
        }
        let s = shown_cards(&g, 0);
        assert!(!s.is_empty() && s.iter().all(|&(i, n)| (1..=3).contains(&n) && !cd(i).is_token()));
    }
}
