//! Game-state invariants for QA: things that must hold whenever the game is at rest
//! (no pending prompt). Used by the fuzzer and the tests.

use crate::cards::def;
use crate::game::*;
use std::collections::HashMap;

/// Every card object in the game (zones, board, chain, facedown, held), as (uid, id, where).
pub fn all_cards(g: &Game) -> Vec<(u32, crate::cards::Cid, String)> {
    let mut v = vec![];
    for (p, pl) in g.players.iter().enumerate() {
        for (z, cs) in [("deck", &pl.deck), ("hand", &pl.hand), ("trash", &pl.trash), ("banished", &pl.banished)] {
            for c in cs {
                v.push((c.uid, c.id, format!("P{p} {z}")));
            }
        }
        if let Some(c) = &pl.champion {
            v.push((c.uid, c.id, format!("P{p} champion zone")));
        }
        for e in &pl.gear {
            v.push((e.uid, e.id, format!("P{p} gear")));
        }
        for u in &pl.base {
            v.push((u.uid, u.orig_id.unwrap_or(u.id), format!("P{p} base")));
        }
    }
    for (i, b) in g.bfs.iter().enumerate() {
        for u in &b.units {
            v.push((u.uid, u.orig_id.unwrap_or(u.id), format!("bf{i}")));
        }
        for f in [&b.facedown, &b.facedown2].into_iter().flatten() {
            v.push((f.card.uid, f.card.id, format!("bf{i} facedown")));
        }
    }
    for it in &g.chain {
        if let ChainKind::Spell { card, .. } = &it.kind {
            v.push((card.uid, card.id, "chain".into()));
        }
    }
    for (k, cs) in &g.held {
        for c in cs {
            v.push((c.uid, c.id, format!("held by {k}")));
        }
    }
    v
}

fn is_token(g: &Game, uid: u32, id: crate::cards::Cid) -> bool {
    def(id).token || g.unit(uid).is_some_and(|u| u.copy)
}

/// Non-token cards in the game: stays the same for the whole game.
pub fn card_count(g: &Game) -> usize {
    all_cards(g).into_iter().filter(|(u, id, _)| !is_token(g, *u, *id)).count()
}

/// Problems with the current state (empty = fine). `cards0` is `card_count` at the start of the game.
pub fn check(g: &Game, cards0: usize) -> Vec<String> {
    let mut bad = vec![];
    let cards = all_cards(g);
    let mut seen: HashMap<u32, String> = HashMap::new();
    for (u, id, w) in &cards {
        if let Some(prev) = seen.insert(*u, w.clone()) {
            bad.push(format!("uid {u} ({}) is in two places: {prev} and {w}", def(*id).name));
        }
    }
    let n = card_count(g);
    if n != cards0 {
        bad.push(format!("card count changed: {cards0} -> {n}"));
    }
    for (p, pl) in g.players.iter().enumerate() {
        if pl.pool_e < 0 || pl.pool_p < 0 {
            bad.push(format!("P{p} negative pool {}/{}", pl.pool_e, pl.pool_p));
        }
        if pl.runes.len() + pl.rune_deck.len() > 12 + 4 {
            bad.push(format!("P{p} has {} runes", pl.runes.len() + pl.rune_deck.len()));
        }
        if pl.points < 0 {
            bad.push(format!("P{p} negative points"));
        }
        if pl.points >= g.victory() && g.winner.is_none() {
            bad.push(format!("P{p} has {} points but no winner", pl.points));
        }
        for e in &pl.gear {
            if e.ctrl != p {
                bad.push(format!("gear {} in P{p}'s list but controlled by P{}", def(e.id).name, e.ctrl));
            }
            if let Some(a) = e.attached {
                if g.unit(a).is_none() {
                    bad.push(format!("{} attached to missing unit {a}", def(e.id).name));
                }
            }
            if let Some(b) = e.at {
                if b >= g.bfs.len() {
                    bad.push(format!("{} at bad battlefield {b}", def(e.id).name));
                }
            }
        }
        for u in &pl.base {
            if u.ctrl != p {
                bad.push(format!("{} in P{p}'s base but controlled by P{}", def(u.id).name, u.ctrl));
            }
        }
    }
    for u in g.units() {
        if u.damage < 0 {
            bad.push(format!("{} has negative damage", def(u.id).name));
        }
        if g.showdown.is_none()
            && g.chain.is_empty()
            && u.damage > 0
            && u.damage >= g.might(u)
            && g.might(u) > 0
            && g.winner.is_none()
        {
            bad.push(format!(
                "{} has lethal damage ({} on {} Might) but is alive",
                def(u.id).name,
                u.damage,
                g.might(u)
            ));
        }
    }
    for (i, b) in g.bfs.iter().enumerate() {
        if let Some(c) = b.ctrl {
            if c > 1 {
                bad.push(format!("bf{i} bad controller"));
            }
        }
        let sides: Vec<usize> = {
            let mut s: Vec<usize> = b.units.iter().map(|u| u.ctrl).collect();
            s.sort();
            s.dedup();
            s
        };
        if sides.len() == 2 && g.showdown.is_none() && g.chain.is_empty() && g.winner.is_none() {
            bad.push(format!("bf{i} ({}) has both players' units and no showdown", def(b.id).name));
        }
    }
    bad
}

/// Extra checks for the first moment of a player's Main Phase. (Damage, bonuses and exhaustion
/// aren't checked here: Beginning Phase effects legitimately add them.)
pub fn check_turn_start(g: &Game) -> Vec<String> {
    let mut bad = vec![];
    if g.showdown.is_some() {
        bad.push("a showdown is open at the start of the turn".into());
    }
    bad
}
