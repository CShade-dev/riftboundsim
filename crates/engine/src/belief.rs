//! What one player can fairly believe about another's hidden cards.
//!
//! The AI used to reshuffle an opponent's *real* hand and deck, so it knew their exact list. Now it
//! guesses, the way a player would:
//! - **The list.** Every known list for the opponent's legend (meta decks, Riot's Best-ofs,
//!   community lists, the starter decks) is weighed by how well it explains the cards seen so far
//!   (board, trash, banished, the chain, the Chosen Champion). A seen card a list doesn't run counts
//!   against it. A home brew is always possible: some guesses draw the unseen cards from every card
//!   the legend may run, weighted by how much lists like it play them.
//! - **The hand.** A turn that ended with runes up and nothing played says something: a player
//!   with a unit to play usually plays it, so they were more likely holding a reaction, a hidden
//!   card or an Ambush unit. Hands that fit what they did are favoured.
//! - **Facedown cards** are Hidden cards from the guess.
//!
//! The guesses never look at the opponent's real hand, deck or facedown cards, only at how many
//! there are.

use crate::cards::*;
use crate::catalog::catalog;
use crate::game::*;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// What a player did with a turn, for reading their hand later (recorded when they end it).
#[derive(Clone, Debug, Default)]
pub struct Tell {
    pub player: usize,
    pub turn: u32,
    /// Runes still ready when they ended the turn.
    pub ready: u8,
    /// Cards they played that turn.
    pub played: u8,
    pub hand: u8,
}

/// A small, deterministic RNG (the same one the AI's futures use).
pub struct Rng(pub u64);
impl Rng {
    #[allow(clippy::should_implement_trait)] // an endless generator, not an Iterator
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.below(i + 1);
            v.swap(i, j);
        }
    }
    /// An index picked in proportion to `w` (all zero: uniform).
    pub fn weighted(&mut self, w: &[f64]) -> usize {
        let t: f64 = w.iter().sum();
        if t <= 0.0 {
            return self.below(w.len());
        }
        let mut x = self.unit() * t;
        for (i, &v) in w.iter().enumerate() {
            if x < v {
                return i;
            }
            x -= v;
        }
        w.len() - 1
    }
}

/// Everything known about lists for one legend.
struct LegendLists {
    /// (main deck with the champion's copies, prior weight)
    lists: Vec<(Vec<(Cid, usize)>, f64)>,
    /// every card the legend may run, weighted by how much similar lists play it
    pool: Vec<(Cid, f64)>,
}

/// The known lists and pool for a legend (cached; rebuilt when the installed meta or top decks change).
fn legend_lists(legend: Cid) -> std::sync::Arc<LegendLists> {
    static CACHE: OnceLock<Mutex<(usize, HashMap<Cid, std::sync::Arc<LegendLists>>)>> = OnceLock::new();
    let key = crate::meta::entries().as_ptr() as usize
        ^ (crate::top::entries().as_ptr() as usize).rotate_left(17)
        ^ crate::meta::entries().len()
        ^ (crate::top::entries().len() << 8);
    let m = CACHE.get_or_init(|| Mutex::new((0, HashMap::new())));
    {
        let mut c = m.lock().unwrap();
        if c.0 != key {
            c.0 = key;
            c.1.clear();
        }
        if let Some(v) = c.1.get(&legend) {
            return v.clone();
        }
    }
    let built = std::sync::Arc::new(build(legend));
    m.lock().unwrap().1.insert(legend, built.clone());
    built
}

fn build(legend: Cid) -> LegendLists {
    let cat = catalog();
    let mut lists: Vec<(Vec<(Cid, usize)>, f64)> = vec![];
    let add = |l: Result<DeckList, String>, w: f64, lists: &mut Vec<(Vec<(Cid, usize)>, f64)>| {
        let Ok(l) = l else { return };
        if l.legend != legend {
            return;
        }
        let mut main = l.main.clone();
        main.sort();
        if lists.iter().any(|(m, _)| *m == main) {
            return;
        }
        lists.push((main, w));
    };
    for e in crate::meta::entries() {
        add(e.deck().playable(), if e.kind == "event" { 1.0 } else { 0.7 }, &mut lists);
    }
    for t in crate::top::entries() {
        add(t.deck().playable(), if t.kind == crate::top::BEST_OF { 1.0 } else { 0.7 }, &mut lists);
    }
    for id in [DeckId::Jinx, DeckId::Viktor] {
        add(Ok(id.list()), 0.4, &mut lists);
    }
    // the pool: usage in similar lists, plus a little for every legal card
    let mut pool = vec![];
    if let Some(li) = cat.index_of_cid(legend) {
        let mut src = crate::theory::sources(&[]);
        for t in crate::top::entries() {
            src.push(crate::theory::Source { name: t.title.clone(), deck: t.deck(), meta_rank: None, starter: false });
        }
        let pr = crate::theory::prior(li, &src);
        for i in crate::theory::pool(li) {
            let Some(cid) = cat.cid(i) else { continue };
            let d = def(cid);
            if d.token || matches!(d.ctype, CType::Legend | CType::Battlefield) {
                continue;
            }
            pool.push((cid, 0.15 + pr.get(&i).copied().unwrap_or(0.0) as f64));
        }
    }
    LegendLists { lists, pool }
}

/// Main-deck cards of player `o` that everyone has seen, counted (tokens left out; the champion's
/// zone copy isn't counted, see `remaining`).
pub fn seen(g: &Game, o: usize) -> HashMap<Cid, usize> {
    let mut m: HashMap<Cid, usize> = HashMap::new();
    let mut add = |id: Cid| {
        if !def(id).token {
            *m.entry(id).or_default() += 1;
        }
    };
    let p = &g.players[o];
    for c in p.trash.iter().chain(p.banished.iter()) {
        add(c.id);
    }
    for u in g.units() {
        if u.owner == o {
            add(u.orig_id.unwrap_or(u.id));
        }
    }
    for pl in &g.players {
        for e in &pl.gear {
            if e.owner == o {
                add(e.id);
            }
        }
    }
    for c in &g.chain {
        if c.pi == o {
            if let ChainKind::Spell { card, .. } = &c.kind {
                add(card.id);
            }
        }
    }
    m
}

/// The cards of `list` that could still be unseen for `o`: minus what's been seen, minus the
/// champion's zone copy (it's in the zone, or it's one of the seen copies).
fn remaining(list: &[(Cid, usize)], seen: &HashMap<Cid, usize>, champ: Cid, zone_full: bool) -> (Vec<Cid>, usize) {
    let mut out = vec![];
    let mut missing = 0;
    let mut seen = seen.clone();
    if !zone_full {
        if let Some(n) = seen.get_mut(&champ) {
            if *n > 0 {
                *n -= 1;
            }
        }
    }
    for &(id, n) in list {
        let mut n = n;
        if id == champ {
            n = n.saturating_sub(1);
        }
        let s = seen.get(&id).copied().unwrap_or(0);
        out.extend(std::iter::repeat_n(id, n.saturating_sub(s)));
    }
    for (id, &s) in &seen {
        let have = list.iter().find(|x| x.0 == *id).map_or(0, |x| x.1)
            - if *id == champ { 1usize.min(list.iter().find(|x| x.0 == *id).map_or(0, |x| x.1)) } else { 0 };
        if s > have {
            missing += s - have;
        }
    }
    (out, missing)
}

/// How likely a hand is given how `o`'s last turn went (1 = no information).
pub fn hand_fit(g: &Game, o: usize, hand: &[Cid]) -> f64 {
    let Some(t) = g.tells.iter().rev().find(|t| t.player == o) else { return 1.0 };
    // only the latest of their turns, and only while the cards could still be the same ones
    if g.turn_num > t.turn + 2 || t.played > 0 || t.ready < 2 || t.hand == 0 {
        return 1.0;
    }
    let r = t.ready as i32;
    let reactive = hand.iter().any(|&id| {
        let d = def(id);
        d.energy <= r && (d.timing == Timing::Reaction || d.kw.reaction || d.kw.ambush || d.hidden)
    });
    let castable = hand.iter().any(|&id| {
        let d = def(id);
        d.energy <= r && matches!(d.ctype, CType::Unit | CType::Gear) && !d.kw.ambush
    });
    if reactive {
        1.0
    } else if castable {
        0.3
    } else {
        0.8
    }
}

/// Guess `o`'s unseen cards as `viewer` (`n` of them: hand + deck + facedown). Returns the cards
/// in a random order.
pub fn guess_unseen(g: &Game, o: usize, n: usize, r: &mut Rng) -> Vec<Cid> {
    let p = &g.players[o];
    let legend = p.legend.id;
    let ll = legend_lists(legend);
    let seen = seen(g, o);
    let champ = p.champion_id;
    let zone_full = p.champion.is_some();
    // weigh each known list by how well it explains the seen cards; a home brew is always possible
    let mut cands: Vec<(Vec<Cid>, f64)> = ll
        .lists
        .iter()
        .map(|(l, w)| {
            let (rem, miss) = remaining(l, &seen, champ, zone_full);
            (rem, w * (-1.6 * miss as f64).exp())
        })
        .collect();
    let brew_w = 0.12 + if cands.iter().all(|c| c.1 < 0.05) { 1.0 } else { 0.0 };
    let pick = {
        let mut w: Vec<f64> = cands.iter().map(|c| c.1).collect();
        w.push(brew_w);
        r.weighted(&w)
    };
    let mut out: Vec<Cid> = if pick < cands.len() { std::mem::take(&mut cands[pick].0) } else { vec![] };
    r.shuffle(&mut out);
    out.truncate(n);
    // fill up from the pool (a home brew, or a list that ran out), at most 3 copies of a card
    if out.len() < n && !ll.pool.is_empty() {
        let mut count: HashMap<Cid, usize> = HashMap::new();
        for (&id, &s) in &seen {
            *count.entry(id).or_default() += s;
        }
        for &id in &out {
            *count.entry(id).or_default() += 1;
        }
        *count.entry(champ).or_default() += 1;
        // each pool card's weight, 0 once it has 3 copies; kept up to date as cards are added (the
        // same weights as working them out again for every pick, without the lookups)
        let mut w: Vec<f64> =
            ll.pool.iter().map(|(id, w)| if count.get(id).copied().unwrap_or(0) >= 3 { 0.0 } else { *w }).collect();
        let mut tries = 0;
        while out.len() < n && tries < n * 20 {
            tries += 1;
            if w.iter().all(|x| *x <= 0.0) {
                break;
            }
            let k = r.weighted(&w);
            let id = ll.pool[k].0;
            let c = count.entry(id).or_default();
            *c += 1;
            if *c >= 3 {
                for (j, (pid, _)) in ll.pool.iter().enumerate() {
                    if *pid == id {
                        w[j] = 0.0;
                    }
                }
            }
            out.push(id);
        }
    }
    // last resort (no pool): keep the count right with the champion's card
    while out.len() < n {
        out.push(champ);
    }
    r.shuffle(&mut out);
    out
}

/// Replace `o`'s hand, deck and facedown cards in `g` with a guess made by `viewer`: same counts,
/// same object ids, cards from [`guess_unseen`], the hand picked among a few deals by [`hand_fit`],
/// facedown cards Hidden ones.
pub fn redeal(g: &mut Game, o: usize, r: &mut Rng) {
    let fd: Vec<(usize, bool)> = (0..g.bfs.len())
        .flat_map(|i| [(i, false), (i, true)])
        .filter(|&(i, second)| {
            let f = if second { g.bfs[i].facedown2.as_ref() } else { g.bfs[i].facedown.as_ref() };
            f.is_some_and(|f| f.owner == o)
        })
        .collect();
    let (h, d) = (g.players[o].hand.len(), g.players[o].deck.len());
    let n = h + d + fd.len();
    let mut cards = guess_unseen(g, o, n, r);
    // facedown slots take Hidden cards
    let mut fd_ids = vec![];
    for _ in &fd {
        let k = cards.iter().position(|&c| def(c).hidden).unwrap_or(cards.len().saturating_sub(1));
        fd_ids.push(if cards.is_empty() { g.players[o].champion_id } else { cards.remove(k) });
    }
    // a few deals of the rest; keep one in proportion to how well its hand fits their last turn
    let deals: Vec<Vec<Cid>> = (0..5)
        .map(|k| {
            let mut c = cards.clone();
            if k > 0 {
                r.shuffle(&mut c);
            }
            c
        })
        .collect();
    let w: Vec<f64> = deals.iter().map(|c| hand_fit(g, o, &c[..h.min(c.len())])).collect();
    let chosen = deals[r.weighted(&w)].clone();
    let p = &mut g.players[o];
    for (k, c) in p.hand.iter_mut().enumerate() {
        if let Some(&id) = chosen.get(k) {
            c.id = id;
        }
    }
    for (k, c) in p.deck.iter_mut().enumerate() {
        if let Some(&id) = chosen.get(h + k) {
            c.id = id;
        }
    }
    for (&(i, second), id) in fd.iter().zip(fd_ids) {
        let f = if second { g.bfs[i].facedown2.as_mut() } else { g.bfs[i].facedown.as_mut() };
        if let Some(f) = f {
            f.card.id = id;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_meta_list_explains_its_own_cards_best() {
        let e = &crate::meta::bundled()[0];
        let l = e.deck().playable().unwrap();
        let seen: HashMap<Cid, usize> =
            l.main.iter().filter(|x| x.0 != l.champion).take(4).map(|&(id, _)| (id, 1)).collect();
        let (rem, miss) = remaining(
            &{
                let mut m = l.main.clone();
                m.sort();
                m
            },
            &seen,
            l.champion,
            true,
        );
        assert_eq!(miss, 0);
        assert_eq!(rem.len(), l.main.iter().map(|x| x.1).sum::<usize>() - 1 - 4);
        // a card it doesn't run counts against it
        let other = crate::meta::bundled()
            .iter()
            .flat_map(|e| e.deck().playable().ok())
            .flat_map(|d| d.main)
            .find(|(id, _)| !l.main.iter().any(|x| x.0 == *id))
            .unwrap()
            .0;
        let mut s2 = seen.clone();
        s2.insert(other, 2);
        assert_eq!(remaining(&l.main, &s2, l.champion, true).1, 2);
        // the champion on the board with the zone empty is the zone copy, not a missing card
        let mut s3 = seen.clone();
        s3.insert(l.champion, 1);
        assert_eq!(remaining(&l.main, &s3, l.champion, false).1, 0);
    }

    /// The guesses never use the real hidden cards: two games that differ only in the opponent's
    /// hidden cards give the same guesses.
    #[test]
    fn guesses_dont_peek() {
        let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 3, Some(0));
        let p = crate::ai::Policy::default();
        for _ in 0..30 {
            crate::ai::ai_step_with(&mut g, [&p, &p]);
        }
        let mut h = g.clone();
        // swap the opponent's hand for other cards from their deck
        let n = h.players[1].hand.len().min(h.players[1].deck.len());
        for k in 0..n {
            let a = h.players[1].hand[k].id;
            h.players[1].hand[k].id = h.players[1].deck[k].id;
            h.players[1].deck[k].id = a;
        }
        let (a, b) = (crate::ai::determinized(&g, 0, 7), crate::ai::determinized(&h, 0, 7));
        let ids = |x: &Game| x.players[1].hand.iter().chain(x.players[1].deck.iter()).map(|c| c.id).collect::<Vec<_>>();
        assert_eq!(ids(&a), ids(&b));
        assert_eq!(a.players[1].hand.len(), g.players[1].hand.len());
        assert_eq!(a.players[1].deck.len(), g.players[1].deck.len());
    }

    /// Ending a turn with runes up and nothing played makes held reactions likelier.
    #[test]
    fn a_quiet_turn_with_runes_up_suggests_a_reaction() {
        let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 3, Some(0));
        g.tells.push(Tell { player: 1, turn: g.turn_num, ready: 4, played: 0, hand: 4 });
        let unit = (0..catalog().cards.len())
            .filter_map(|i| catalog().cid(i))
            .find(|&c| {
                let d = def(c);
                d.ctype == CType::Unit && d.energy == 2 && !d.kw.ambush && !d.hidden && !d.token
            })
            .unwrap();
        let react = (0..catalog().cards.len())
            .filter_map(|i| catalog().cid(i))
            .find(|&c| {
                let d = def(c);
                d.timing == Timing::Reaction && d.energy == 2
            })
            .unwrap();
        assert!(hand_fit(&g, 1, &[unit, unit]) < hand_fit(&g, 1, &[unit, react]));
        g.tells.clear();
        assert_eq!(hand_fit(&g, 1, &[unit, unit]), 1.0);
    }
}
