//! Proving Grounds (OGS).

use super::h::t;
use super::Reg;
use crate::cards::{def, CType};
use crate::game::*;
use crate::script::*;
use When::*;

/// The spell just played (YouPlaySpell's `it`) costs 5 or more.
fn big_spell(g: &Game, c: &Ctx) -> bool {
    let Some(x) = c.it else { return false };
    g.chain
        .iter()
        .any(|i| matches!(&i.kind, ChainKind::Spell { card, .. } if card.uid == x && def(card.id).energy >= 5))
}
fn duel(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(a) = t(c, 0) else { return Ok(()) };
    if let Some(u) = g.unit_mut(a) {
        u.temp += 3;
    }
    let opts: Vec<u32> =
        g.units().iter().filter(|u| g.foe(c.pi, u.ctrl)).map(|u| u.uid).filter(|&u| g.can_choose(c.pi, u)).collect();
    if let Ans::Uid(Some(b)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Gentlemen's Duel: choose an enemy unit".into(),
        ai: PickAi::Theirs,
    })? {
        super::h::fight(g, a, b);
    }
    Ok(())
}
fn firestorm(g: &mut Game, c: &mut Ctx) -> R<()> {
    let bi = super::h::pick_bf(g, c.pi, "Firestorm: choose a battlefield")?;
    let mut cc = c.clone();
    cc.prev = g.bfs[bi].units.iter().filter(|u| g.foe(c.pi, u.ctrl)).map(|u| u.uid).collect();
    g.run_eff(&Eff::Dmg(O::Prev, N::C(3)), &mut cc)
}
fn garen_legend(g: &Game, c: &Ctx) -> bool {
    c.bf.is_some_and(|b| g.bfs[b].units.iter().filter(|u| u.ctrl == c.pi).count() >= 4)
}

pub fn add(r: &mut Reg) {
    r.add("Annie, Fiery", sc());
    r.add("Firestorm", sc().spell(custom(firestorm)).ai(AiKind::Dmg(3)));
    r.add(
        "Incinerate",
        sc().target(tg(unit().at_bf(), "Deal 2 to a unit at a battlefield", true))
            .spell(dmg(O::T(0), 2))
            .ai(AiKind::Dmg(2)),
    );
    r.add("Master Yi, Meditative", sc().stat(Stat::Might(4, Cond::Custom(|g, c| g.players[c.pi].runes.len() >= 8))));
    r.add("Zephyr Sage", sc());
    r.add("Lux, Illuminated", sc().on_if(YouPlaySpell, Cond::Custom(big_spell), might(O::Me, 3)));
    r.add("Garen, Rugged", sc());
    r.add(
        "Gentlemen's Duel",
        sc().target(tg(unit().friendly(), "Give a friendly unit +3 Might", false))
            .spell(custom(duel))
            .ai(AiKind::Dmg(4)),
    );
    r.add("Master Yi, Honed", sc().stat(Stat::EnterReadySelf));
    r.add(
        "Annie, Stubborn",
        sc().on(Play, Eff::TrashToHand(|d| d.ctype == CType::Spell, "return a spell to your hand")),
    );
    r.add(
        "Blast of Power",
        sc().target(tg(unit().at_bf(), "Kill a unit at a battlefield", true))
            .spell(Eff::Kill(O::T(0)))
            .ai(AiKind::Kill),
    );
    r.add("Garen, Commander", sc().stat(Stat::Aura(unit().friendly().other().here(), 1)));
    r.add("Recruit the Vanguard", sc().spell(token(Tok::Recruit, 4, To::Base)).ai(AiKind::Token));
    r.add("Vanguard Attendant", sc().stat(Stat::EnterReadySelf));
    r.add("Annie, Dark Child", sc().on(EndTurn, Eff::ReadyRunes(N::C(2))));
    r.add("Tibbers", sc().on(Play, Eff::Dmg(O::Each(unit().at_bf()), N::C(3))));
    r.add(
        "Highlander, Yi",
        sc().target(tg(unit().friendly(), "Choose a friendly unit", false)).spell(custom(|g, c| {
            if let Some(x) = t(c, 0) {
                g.players[c.pi].retreat.push(x);
            }
            Ok(())
        })),
    );
    r.add("Lux, Lady of Luminosity", sc().on_if(YouPlaySpell, Cond::Custom(big_spell), draw(1)));
    r.add("Final Spark", sc().target(tg(unit(), "Deal 8 to a unit", true)).spell(dmg(O::T(0), 8)).ai(AiKind::Dmg(8)));
    r.add("Garen, Might of Demacia", sc().on_if(YouConquer, Cond::Custom(garen_legend), draw(2)));
    r.add(
        "Decisive Strike",
        sc().spell(Eff::Might(O::Each(unit().friendly()), N::C(2), Dur::Turn)).ai(AiKind::PumpAll),
    );
}
