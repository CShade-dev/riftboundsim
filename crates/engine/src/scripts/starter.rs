//! The two starter decks (Jinx, Viktor) and the basic tokens.

use super::Reg;
use crate::cards::{def, CType, Dom};
use crate::game::*;
use crate::script::*;
use When::*;

fn get_excited(g: &mut Game, c: &mut Ctx) -> R<()> {
    let cs = g.discard_n(c.pi, 1, "Get Excited!: discard 1. Its Energy cost is dealt as damage")?;
    let n = cs.first().map(|x| def(x.id).energy).unwrap_or(0);
    if let (Some(&t), true) = (c.targets.first(), n > 0) {
        if g.unit(t).is_some() {
            g.log(Some(c.pi), format!("Get Excited! deals {n} to {}", g.name_of(t)));
            g.deal_damage(t, n);
        }
    }
    Ok(())
}
fn chompers(g: &mut Game, c: &mut Ctx) -> R<()> {
    let (pi, cuid) = (c.pi, c.src);
    let cost = Cost { power: 1, dom: Some(Dom::Fury), ..Default::default() };
    if !g.players[pi].trash.iter().any(|x| x.uid == cuid) || g.pay_plan(pi, &cost).is_none() {
        return Ok(());
    }
    let yes = matches!(
        g.ask(Req::YesNo {
            p: pi,
            prompt: "Flame Chompers: pay 1 Fury power (recycle a Fury rune) to play it from your trash?".into(),
            card: Some(c.id),
            ai: true
        })?,
        Ans::Bool(true)
    );
    if !yes {
        return Ok(());
    }
    let o = g.loc_options(pi);
    let dest = g.pick_loc(pi, o, "Play Flame Chompers where?")?;
    let plan = g.pay_plan(pi, &cost).unwrap();
    g.apply_pay(pi, &plan);
    let i = g.players[pi].trash.iter().position(|x| x.uid == cuid).unwrap();
    let card = g.players[pi].trash.remove(i);
    let s = g.sv(pi, "play");
    g.log(Some(pi), format!("{s} Flame Chompers from the trash"));
    g.play_unit_from_effect(pi, &card, dest);
    Ok(())
}
fn cull(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mut picks = vec![];
    let n = g.players.len();
    let seats: Vec<usize> = (0..n).map(|k| (c.pi + k) % n).filter(|&p| !g.out[p]).collect();
    for pj in seats {
        let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == pj).map(|u| u.uid).collect();
        if opts.is_empty() {
            continue;
        }
        if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p: pj,
            options: opts,
            optional: false,
            prompt: "Cull the Weak: choose one of your units to kill".into(),
            ai: PickAi::Worst,
        })? {
            picks.push(x);
        }
    }
    for x in picks {
        g.kill_unit(x);
    }
    Ok(())
}
fn hidden_blade(g: &mut Game, c: &mut Ctx) -> R<()> {
    if let Some(&t) = c.targets.first() {
        if let Some(ctrl) = g.unit(t).map(|u| u.ctrl) {
            g.kill_unit(t);
            g.draw(ctrl, 2);
        }
    }
    Ok(())
}
fn sprite_call(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts = match c.bf {
        Some(bi) => {
            if g.bfs[bi].ctrl == Some(c.pi) {
                vec![Dest::Bf(bi)]
            } else {
                vec![Dest::Base]
            }
        }
        None => g.loc_options(c.pi),
    }; // 811
    let d = g.pick_loc(c.pi, opts, "Play the Sprite where?")?;
    g.token(c.pi, crate::cards::Cid::named("Sprite"), d, true, true);
    Ok(())
}
fn plaza(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(bi) = c.bf else { return Ok(()) };
    if g.bfs[bi].units.iter().filter(|u| u.ctrl == c.pi).count() >= 7 {
        return g.set_win(c.pi, "The Grand Plaza".into());
    }
    Ok(())
}
fn targon(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.end_ready[c.pi] += 2;
    Ok(())
}

pub fn add(r: &mut Reg) {
    // ------------------------------------------------------------------ Jinx (Fury / Chaos)
    r.add("Jinx, Loose Cannon", sc().on_if(Begin, Cond::Custom(|g, c| g.players[c.pi].hand.len() <= 1), draw(1)));
    r.add("Jinx, Demolitionist", sc().on(Play, discard(2)));
    r.add("Vi, Destructive", sc().act("+1 Might (recycle 1 from trash)", cost().recycle(1), might(O::Me, 1)));
    r.add("Chemtech Enforcer", sc().on(Play, discard(1)));
    r.add("Traveling Merchant", sc().on(Move, seq(vec![discard(1), draw(1)])));
    r.add("Flame Chompers", sc().on(Discarded, custom(chompers)));
    r.add(
        "Cemetery Attendant",
        sc().on(Play, Eff::TrashToHand(|d| d.ctype == CType::Unit, "return a unit from your trash to your hand")),
    );
    r.add(
        "Raging Soul",
        sc().stat(Stat::Grant(K::Assault(1), Cond::Discarded)).stat(Stat::Grant(K::Ganking, Cond::Discarded)),
    );
    r.add("Blazing Scorcher", sc());
    r.add("Undercover Agent", sc().on(Die, seq(vec![discard(2), draw(2)])));
    r.add("Brazen Buccaneer", sc().mods(PlayMods { discard_extra: 1, paid_discount: 2, ..Default::default() }));
    r.add("Magma Wurm", sc().stat(Stat::EnterReady(unit().friendly().other())));
    r.add("Rhasa the Sunderer", sc().stat(Stat::CostLess(N::Trash(P::You))));
    r.add(
        "Gust",
        sc().target(tg(unit().at_bf().max(3), "Choose a unit at a battlefield with 3 Might or less", true))
            .spell(Eff::Bounce(O::T(0)))
            .ai(AiKind::Bounce),
    );
    r.add(
        "Fight or Flight",
        sc().target(tg(unit().at_bf(), "Choose a unit at a battlefield", true))
            .spell(Eff::Move(O::T(0), To::Base))
            .ai(AiKind::Flee),
    );
    r.add(
        "Get Excited!",
        sc().target(tg(unit().at_bf(), "Choose a unit at a battlefield", true))
            .spell(custom(get_excited))
            .ai(AiKind::Dmg(3)),
    );
    r.add(
        "Void Seeker",
        sc().target(tg(unit().at_bf(), "Choose a unit at a battlefield", true))
            .spell(seq(vec![dmg(O::T(0), 4), draw(1)]))
            .ai(AiKind::Dmg(4)),
    );
    r.add(
        "Fading Memories",
        sc().target(tg(
            unit_or_gear().when(|g, _, id| g.gear(id).is_some() || g.at_bf(id)),
            "Choose a unit at a battlefield or a gear",
            true,
        ))
        .spell(Eff::Temporary(O::T(0)))
        .ai(AiKind::Kill),
    );
    r.add("Scrapheap", sc().on(Play, draw(1)).on(Discarded, draw(1)).on(Killed, draw(1)));
    r.add("Targon's Peak", sc().on(ConquerHere, custom(targon)));
    r.add("Zaun Warrens", sc().on(ConquerHere, seq(vec![discard(1), draw(1)])));
    r.add("Reaver's Row", sc().on(DefendHere, Eff::Move(O::MayPick(unit().friendly().at_its_bf()), To::Base)));
    // ------------------------------------------------------------------ Viktor (Mind / Order)
    r.add(
        "Viktor, Herald of the Arcane",
        sc().act("Play a Recruit", cost().e(1).t(), token(Tok::Recruit, 1, To::ChooseLoc)),
    );
    r.add("Viktor, Innovator", sc().on(YouPlayOnOppTurn, token(Tok::Recruit, 1, To::Base)));
    r.add("Heimerdinger, Inventor", sc());
    r.add("Soaring Scout", sc().on(Die, Eff::Channel(N::C(1), true)));
    r.add("Ravenbloom Student", sc().on(YouPlaySpell, might(O::Me, 1)));
    r.add("Eager Apprentice", sc().stat(Stat::SpellsCostLess(1, Cond::AtBf)));
    r.add("Noxian Drummer", sc().on(MoveToBf, token(Tok::Recruit, 1, To::Here)));
    r.add("Cruel Patron", sc().mods(PlayMods { kill_friendly: true, ..Default::default() }));
    r.add("Jeweled Colossus", sc());
    r.add("Wraith of Echoes", sc().once(FriendlyDies, draw(1)));
    r.add(
        "Stupefy",
        sc().target(tg(unit(), "Choose a unit", true))
            .spell(seq(vec![minus(O::T(0), 1), draw(1)]))
            .ai(AiKind::Debuff(1)),
    );
    r.add("Cull the Weak", sc().spell(custom(cull)).ai(AiKind::Kill));
    r.add(
        "Hidden Blade",
        sc().target(tg(unit().at_bf(), "Choose a unit at a battlefield", true))
            .spell(custom(hidden_blade))
            .ai(AiKind::Kill),
    );
    r.add(
        "Smoke Screen",
        sc().target(tg(unit(), "Choose a unit", true)).spell(minus(O::T(0), 4)).ai(AiKind::Debuff(4)),
    );
    r.add(
        "Back to Back",
        sc().target(tg(unit().friendly(), "Choose two friendly units", false))
            .target(tg(unit().friendly(), "Choose two friendly units", false))
            .spell(seq(vec![might(O::T(0), 2), might(O::T(1), 2)]))
            .ai(AiKind::Pump(2)),
    );
    r.add("Sprite Call", sc().spell(custom(sprite_call)).ai(AiKind::Token));
    r.add("Consult the Past", sc().spell(draw(2)).ai(AiKind::Draw));
    r.add("Grand Strategem", sc().spell(might(O::Each(unit().friendly()), 5)).ai(AiKind::PumpAll));
    r.add(
        "Orb of Regret",
        sc().act_full(act("-1 Might to a unit", cost().t(), minus(O::T(0), 1)).target(tg(
            unit(),
            "Choose a unit",
            true,
        ))),
    );
    r.add(
        "Mushroom Pouch",
        sc().on_if(
            Begin,
            Cond::Custom(|g, c| g.bfs.iter().any(|b| b.facedown.as_ref().is_some_and(|f| f.owner == c.pi))),
            draw(1),
        ),
    );
    r.add("Trifarian War Camp", sc().stat(Stat::Here(1)));
    r.add("The Grand Plaza", sc().on(HoldHere, custom(plaza)));
    r.add("Altar to Unity", sc().on(HoldHere, token(Tok::Recruit, 1, To::Base)));
    // ------------------------------------------------------------------ tokens
    for t in ["Recruit", "Sprite", "Mech", "Sand Soldier", "Tentacle", "Bird"] {
        r.add(t, sc());
    }
    // Sealed stand-ins: a legend and a battlefield with no text (CR 602.3.d, 602.4.a.5)
    for t in [crate::sealed::NO_LEGEND, crate::sealed::BLANK_BF] {
        r.add(t, sc());
    }
}
