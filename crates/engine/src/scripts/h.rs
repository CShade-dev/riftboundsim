//! Helpers for custom script hooks.

use crate::cards::{def, Cid};
use crate::game::*;

/// "You may pay <cost> to ...": asks, pays, returns whether it was paid.
pub fn pay_opt(g: &mut Game, c: &Ctx, energy: i32, power: i32, any: i32, prompt: &str) -> R<bool> {
    let d = def(c.id);
    let cost = Cost { energy, power, dom: d.domain, dom2: d.domains[1], rainbow: any };
    if g.pay_plan(c.pi, &cost).is_none() {
        return Ok(false);
    }
    let yes = matches!(
        g.ask(Req::YesNo { p: c.pi, prompt: format!("{}: {prompt}?", d.name), card: Some(c.id), ai: true })?,
        Ans::Bool(true)
    );
    if !yes {
        return Ok(false);
    }
    let plan = g.pay_plan(c.pi, &cost).unwrap();
    g.apply_pay(c.pi, &plan);
    Ok(true)
}
/// Two units deal damage equal to their Mights to each other.
pub fn fight(g: &mut Game, a: u32, b: u32) {
    let (Some(ua), Some(ub)) = (g.unit(a), g.unit(b)) else { return };
    let (ma, mb) = (g.might(ua).max(0), g.might(ub).max(0));
    let (na, nb) = (g.name_of(a), g.name_of(b));
    let c = ua.ctrl;
    g.log(Some(c), format!("{na} and {nb} deal damage to each other ({ma} / {mb})"));
    g.deal_damage(b, ma);
    g.deal_damage(a, mb);
}
/// The first live target in a slot.
pub fn t(c: &Ctx, k: usize) -> Option<u32> {
    c.targets.get(k).copied().filter(|&x| x != 0)
}
/// Units at a battlefield.
pub fn units_at(g: &Game, bi: usize) -> Vec<u32> {
    g.bfs[bi].units.iter().map(|u| u.uid).collect()
}
/// Pick a battlefield.
pub fn pick_bf(g: &mut Game, pi: usize, prompt: &str) -> R<usize> {
    let opts: Vec<Dest> = (0..g.bfs.len()).map(Dest::Bf).collect();
    Ok(match g.pick_loc(pi, opts, prompt)? {
        Dest::Bf(i) => i,
        _ => 0,
    })
}
/// The battlefield a unit is at.
pub fn bf_of(g: &Game, uid: u32) -> Option<usize> {
    match g.loc_of(uid) {
        Some(Loc::Bf(i)) => Some(i),
        _ => None,
    }
}
/// Swap the locations of two units (both are Moves).
pub fn swap_places(g: &mut Game, a: u32, b: u32) {
    let (Some(la), Some(lb)) = (g.loc_of(a), g.loc_of(b)) else { return };
    let to = |l: Loc| match l {
        Loc::Bf(i) => Dest::Bf(i),
        Loc::Base(_) => Dest::Base,
    };
    g.move_unit(a, to(lb));
    g.move_unit(b, to(la));
}
/// Play a card from a zone ignoring its cost (unit to base or a battlefield you control; spells resolve at once).
pub fn play_free(g: &mut Game, pi: usize, card: Card) -> R<()> {
    let d = def(card.id);
    let from = match g.trash_taken.iter().position(|&u| u == card.uid) {
        Some(i) => {
            g.trash_taken.remove(i);
            " from the trash"
        }
        None => "",
    };
    let s = g.sv(pi, "play");
    g.log(Some(pi), format!("{s} {}{from} (ignoring its cost)", d.name));
    match d.ctype {
        crate::cards::CType::Unit => {
            let o = g.loc_options(pi);
            let dest = g.pick_loc(pi, o, &format!("Play {} where?", d.name))?;
            g.play_unit_from_effect(pi, &card, dest);
        }
        crate::cards::CType::Gear => {
            g.players[pi].gear.push(Gear {
                uid: card.uid,
                id: card.id,
                owner: pi,
                ctrl: pi,
                exhausted: false,
                temporary: false,
                attached: None,
                at: None,
                empowered: false,
            });
            g.players[pi].played += 1;
            g.queue_play_triggers(pi, &card, Dest::Base, false);
        }
        _ => {
            if let Some(e) = d.script.spell.clone() {
                let mut c = Ctx { pi, src: card.uid, id: card.id, ..Default::default() };
                for t in d.script.targets.clone() {
                    let opts = g.options_for(&t, &c);
                    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
                        p: pi,
                        options: opts,
                        optional: t.optional,
                        prompt: format!("{}: {}", d.name, t.prompt),
                        ai: if t.harm { PickAi::Theirs } else { PickAi::Mine },
                    })? {
                        c.targets.push(x);
                    } else {
                        c.targets.push(0);
                    }
                }
                g.players[pi].played += 1;
                g.run_eff(&e, &mut c)?;
            }
            g.players[pi].trash.push(card);
        }
    }
    Ok(())
}
/// Remove a card from any player's trash (returns it).
pub fn take_from_trash(g: &mut Game, uid: u32) -> Option<(usize, Card)> {
    for p in 0..g.players.len() {
        if let Some(i) = g.players[p].trash.iter().position(|c| c.uid == uid) {
            g.trash_taken.push(uid);
            return Some((p, g.players[p].trash.remove(i)));
        }
    }
    None
}
pub fn cid(n: &str) -> Cid {
    Cid::named(n)
}
/// Loop guard for optional "when I move, move something" chains: the AI uses one at most 3 times a turn per source.
pub fn ai_repeat_ok(g: &mut Game, pi: usize, src: u32) -> bool {
    if g.is_you(pi) {
        return true;
    }
    let n = g.players[pi].once.iter().filter(|x| x.0 == src && (7900..7903).contains(&x.1)).count() as u32;
    if n >= 3 {
        return false;
    }
    g.players[pi].once.push((src, 7900 + n));
    true
}
