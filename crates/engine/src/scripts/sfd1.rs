//! Spiritforged, part 1: Fury, Calm and Mind (SFD-001 – SFD-079 not already scripted).

use super::h::{self, t};
use super::Reg;
use crate::cards::{def, CType};
use crate::game::*;
use crate::script::*;
use When::*;

pub fn is_mech(g: &Game, x: u32) -> bool {
    g.unit(x).is_some_and(|u| def(u.id).name == "Mech" || def(u.id).has_tag("Mech"))
}
fn mech_f(g: &Game, c: &Ctx, x: u32) -> bool {
    is_mech(g, x) && g.unit(x).is_some_and(|u| u.ctrl == c.pi)
}
fn enemies_at_t0(g: &Game, c: &Ctx) -> i32 {
    let Some(&x) = c.targets.first() else { return 0 };
    let l = g.loc_of(x);
    2 * g.units().iter().filter(|u| g.foe(c.pi, u.ctrl) && g.loc_of(u.uid) == l).count() as i32
}
fn bushwhack(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.players[c.pi].units_ready = true;
    g.run_eff(&Eff::Token(Tok::Gold, N::C(1), To::Base, false), c)
}
fn detonate(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let Some(ctrl) = g.gear(x).map(|e| e.ctrl) else { return Ok(()) };
    g.kill_gear(x);
    g.draw(ctrl, 2);
    Ok(())
}
fn angle_shot(g: &mut Game, c: &mut Ctx) -> R<()> {
    if let Some(x) = t(c, 0) {
        let ctrl = g.unit(x).map(|u| u.ctrl).unwrap_or(c.pi);
        let opts: Vec<u32> =
            g.players[ctrl].gear.iter().filter(|e| e.ctrl == ctrl && def(e.id).equipment).map(|e| e.uid).collect();
        if let Ans::Uid(Some(e)) = g.ask(Req::PickUnit {
            p: c.pi,
            options: opts,
            optional: true,
            prompt: "Angle Shot: choose an Equipment to attach to it (or detach from it)".into(),
            ai: PickAi::Mine,
        })? {
            if g.gear(e).and_then(|z| z.attached) == Some(x) {
                if let Some(z) = g.gear_mut(e) {
                    z.attached = None;
                }
            } else {
                g.attach(e, x);
            }
        }
    }
    g.draw(c.pi, 1);
    Ok(())
}
fn sudden_storm(g: &Game, c: &Ctx) -> i32 {
    match c.targets.first().and_then(|&x| g.unit(x)) {
        Some(u) if g.role_of(u, None) == Some(Role::Att) => 4,
        _ => 2,
    }
}
fn draven_pump(g: &mut Game, c: &mut Ctx) -> R<()> {
    if h::pay_opt(g, c, 0, 1, 0, "pay 1 Power to give Draven +2 Might")? {
        if let Some(u) = g.unit_mut(c.src) {
            u.temp += 2;
        }
    }
    Ok(())
}
fn rell(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> = g.players[c.pi]
        .hand
        .iter()
        .filter(|x| {
            let d = def(x.id);
            d.equipment && d.energy <= 2
        })
        .map(|x| x.uid)
        .collect();
    let Ans::Uid(Some(x)) = g.ask_card(
        c.pi,
        opts,
        true,
        "Rell: you may play an Equipment (cost 2 or less) for free and attach it to her",
        &[],
    )?
    else {
        return Ok(());
    };
    let Some(i) = g.players[c.pi].hand.iter().position(|y| y.uid == x) else { return Ok(()) };
    let card = g.players[c.pi].hand.remove(i);
    h::play_free(g, c.pi, card)?;
    if g.gear(x).is_some() {
        g.attach(x, c.src);
    }
    Ok(())
}
fn assault_n(g: &Game, c: &Ctx) -> i32 {
    g.unit(c.src).map_or(0, |u| g.kw_n(u, K::Assault(0)))
}
fn royal(g: &mut Game, c: &mut Ctx) -> R<()> {
    let modes = vec![
        (
            "Ready your legend",
            custom(|g, c| {
                let l = g.players[c.pi].legend.uid;
                g.set_exhausted(l, false);
                Ok(())
            }),
        ),
        (
            "Exhaust an opponent's legend",
            custom(|g, c| {
                let o = g.pick_opp(c.pi, "whose legend to exhaust")?;
                let l = g.players[o].legend.uid;
                g.set_exhausted(l, true);
                Ok(())
            }),
        ),
    ];
    g.run_eff(&Eff::Choose(modes), c)
}
fn attacking(g: &Game, _: &Ctx, x: u32) -> bool {
    g.unit(x).is_some_and(|u| g.role_of(u, None) == Some(Role::Att))
}
fn smith(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.peek_hooks(c.pi)?;
    if g.players[c.pi].deck.is_empty() {
        return Ok(());
    }
    let card = g.players[c.pi].deck.remove(0);
    g.log(Some(c.pi), format!("Apprentice Smith reveals {}", def(card.id).name));
    g.revealed(c.pi, std::slice::from_ref(&card));
    if def(card.id).ctype == CType::Gear {
        g.players[c.pi].hand.push(card);
    } else {
        g.players[c.pi].deck.push(card);
    }
    Ok(())
}
fn quartermaster(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> = g.players[c.pi].gear.iter().filter(|x| x.ctrl == c.pi).map(|x| x.uid).collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Legion Quartermaster: return a friendly gear to its owner's hand".into(),
        ai: PickAi::Worst,
    })? {
        g.bounce(x);
    }
    Ok(())
}
fn azir_swap(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    h::swap_places(g, c.src, x);
    let eq: Vec<u32> = g.players[c.pi].gear.iter().filter(|e| e.attached == Some(x)).map(|e| e.uid).collect();
    if let Ans::Uid(Some(e)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: eq,
        optional: true,
        prompt: "Azir: you may move one of its Equipment to Azir".into(),
        ai: PickAi::Mine,
    })? {
        g.attach(e, c.src);
    }
    Ok(())
}
fn cask(g: &mut Game, c: &mut Ctx) -> R<()> {
    if g.gear(c.src).is_none_or(|x| x.exhausted) {
        return Ok(());
    }
    let yes = matches!(
        g.ask(Req::YesNo {
            p: c.pi,
            prompt: "Chemtech Cask: exhaust to play a Gold token?".into(),
            card: Some(c.id),
            ai: true
        })?,
        Ans::Bool(true)
    );
    if yes {
        g.set_exhausted(c.src, true);
        g.run_eff(&Eff::Token(Tok::Gold, N::C(1), To::Base, false), c)?;
    }
    Ok(())
}
fn gearhead(g: &Game, me: u32, _: u32) -> i32 {
    g.attached_to(me).iter().map(|x| def(x.id).might).sum()
}
fn other_mech(g: &Game, c: &Ctx) -> bool {
    g.units().iter().any(|u| u.ctrl == c.pi && u.uid != c.src && is_mech(g, u.uid))
}
fn pickpocket(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> =
        g.players.iter().flat_map(|p| p.gear.iter()).filter(|x| def(x.id).energy <= 1).map(|x| x.uid).collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Pickpocket: you may kill a gear (cost 1 or less) to play a Gold token".into(),
        ai: PickAi::Theirs,
    })? {
        g.kill_gear(x);
        g.run_eff(&Eff::Token(Tok::Gold, N::C(1), To::Base, false), c)?;
    }
    Ok(())
}
fn bard(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    if g.players[pi].legend.exhausted {
        return Ok(());
    }
    let open: Vec<Dest> =
        (0..g.bfs.len()).filter(|&i| g.bfs[i].ctrl.is_none() && g.bfs[i].units.is_empty()).map(Dest::Bf).collect();
    if open.is_empty() {
        return Ok(());
    }
    let yes = matches!(
        g.ask(Req::YesNo {
            p: pi,
            prompt: "Bard: exhaust your legend to move units to an open battlefield?".into(),
            card: Some(c.id),
            ai: true
        })?,
        Ans::Bool(true)
    );
    if !yes {
        return Ok(());
    }
    let l = g.players[pi].legend.uid;
    g.set_exhausted(l, true);
    let Dest::Bf(bi) = g.pick_loc(pi, open, "Bard: move units to which open battlefield?")? else { return Ok(()) };
    let mut done: Vec<u32> = vec![];
    loop {
        let opts: Vec<u32> = g
            .units()
            .iter()
            .filter(|u| u.ctrl == pi && !done.contains(&u.uid) && g.loc_of(u.uid) != Some(Loc::Bf(bi)) && !u.no_move)
            .map(|u| u.uid)
            .collect();
        if opts.is_empty() {
            break;
        }
        let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p: pi,
            options: opts,
            optional: true,
            prompt: "Bard: move a unit there (skip when done)".into(),
            ai: PickAi::Mine,
        })?
        else {
            break;
        };
        done.push(x);
        g.move_unit(x, Dest::Bf(bi));
    }
    Ok(())
}

pub fn add(r: &mut Reg) {
    r.add(
        "Against the Odds",
        sc().target(tg(unit().friendly().at_bf(), "Choose a friendly unit at a battlefield", false))
            .spell(Eff::Might(O::T(0), N::Custom(enemies_at_t0), Dur::Turn))
            .ai(AiKind::Pump(2)),
    );
    r.add("Armed Assailant", sc());
    r.add(
        "Blood Rush",
        sc().target(tg(unit(), "Give a unit Assault 2", false))
            .spell(Eff::Give(O::T(0), K::Assault(2), Dur::Turn))
            .ai(AiKind::Pump(2)),
    );
    r.add("Bushwhack", sc().spell(custom(bushwhack)));
    r.add("Detonate", sc().target(tg(gear(), "Kill a gear", true)).spell(custom(detonate)));
    r.add("Eager Drakehound", sc().stat(Stat::EnterReadySelf));
    r.add("Gem Jammer", sc().on(Play, Eff::Give(O::Pick(unit().friendly()), K::Ganking, Dur::Turn)));
    r.add("Sentinel Adept", sc());
    r.add("Serrated Dirk", sc());
    r.add("Angle Shot", sc().target(tg(unit(), "Choose a unit", false)).spell(custom(angle_shot)).ai(AiKind::Draw));
    r.add("Battering Ram", sc().stat(Stat::CostLess(N::Custom(|g, c| g.players[c.pi].played.min(4) as i32))));
    r.add(
        "Blast Corps Cadet",
        sc().mods(PlayMods { extra_energy: 1, extra_power: 1, ..Default::default() }).on_if(
            Play,
            Cond::Paid,
            dmg(O::Pick(unit().at_bf().harm()), 2),
        ),
    );
    r.add("Minotaur Reckoner", sc());
    r.add("Recurve Bow", sc());
    r.add(
        "Sudden Storm",
        sc().target(tg(unit().at_bf(), "Deal 2 to a unit at a battlefield (4 if attacking)", true))
            .spell(Eff::Dmg(O::T(0), N::Custom(sudden_storm)))
            .ai(AiKind::Dmg(2)),
    );
    r.add("Void Hatchling", sc());
    r.add(
        "Draven, Vanquisher",
        sc().on(WinCombat, Eff::Token(Tok::Gold, N::C(1), To::Base, false))
            .on(Attack, custom(draven_pump))
            .on(Defend, custom(draven_pump)),
    );
    r.add(
        "Piercing Light",
        sc().target(tg(unit().at_bf(), "Deal 2 to a unit at a battlefield", true))
            .target(Tg {
                optional: true,
                ..tg(unit().when(|_, c, x| c.targets.first() != Some(&x)), "You may deal 2 to another unit", true)
            })
            .spell(seq(vec![dmg(O::T(0), 2), dmg(O::T(1), 2)]))
            .ai(AiKind::Dmg(2)),
    );
    r.add("Rell, Magnetic", sc().on(Attack, custom(rell)));
    r.add(
        "Dunebreaker",
        sc().on_if(Play, Cond::Custom(|g, c| g.players[c.pi].hand.len() <= 2), Eff::Ready(O::Me)).on(Hold, draw(2)),
    );
    r.add("Lucian, Gunslinger", sc().on(Attack, Eff::Dmg(O::Pick(unit().enemy().here()), N::Custom(assault_n))));
    r.add("Skyfall of Areion", sc());
    r.add("Desert's Call", sc().spell(token(Tok::SandSoldier, 1, To::Base)).ai(AiKind::Token));
    r.add(
        "Feral Strength",
        sc().target(tg(unit(), "Give a unit +2 Might", false)).spell(might(O::T(0), 2)).ai(AiKind::Pump(2)),
    );
    r.add(
        "Guardian of the Passage",
        sc().on(
            Hold,
            Eff::TrashToHand(|d| matches!(d.ctype, CType::Unit | CType::Gear), "return a unit or gear to your hand"),
        ),
    );
    r.add("Navori Scout", sc());
    r.add("Ribbon Dancer", sc().on(MoveToBf, might(O::Pick(unit().friendly().other()), 1)));
    r.add("Royal Entourage", sc().on(Play, custom(royal)));
    r.add(
        "Thwonk!",
        sc().target(tg(unit().when(attacking), "Stun an attacking unit", true))
            .spell(Eff::Stun(O::T(0)))
            .ai(AiKind::Stun),
    );
    r.add("Apprentice Smith", sc().on(Move, custom(smith)));
    r.add("Legion Quartermaster", sc().on(Play, custom(quartermaster)));
    r.add("Simian Ancestor", sc().on_if(YouBuff, Cond::Custom(|_, c| c.it == Some(c.src)), Eff::Ready(O::Me)));
    r.add("Stellacorn Herder", sc().on(Move, draw(1)));
    r.add(
        "Azir, Ascendant",
        sc().act_full(
            act("Swap places with a unit you control", cost().p(1), custom(azir_swap)).action().once().target(tg(
                unit().friendly().other(),
                "Swap with which unit?",
                false,
            )),
        ),
    );
    r.add(
        "Heart of Dark Ice",
        sc().act_full(act("Give a unit +3 Might", cost().t(), might(O::T(0), 3)).target(tg(
            unit(),
            "Give which unit +3?",
            false,
        ))),
    );
    r.add("Jax, Unmatched", sc());
    r.add("Svellsongur", sc());
    r.add("Tianna Crownguard", sc());
    r.add(
        "Aspiring Engineer",
        sc().on(Play, Eff::TrashToHand(|d| d.ctype == CType::Gear, "return a gear to your hand")),
    );
    r.add("Bubble Bot", sc().on(Play, Eff::Ready(O::Pick(unit().other().when(mech_f)))));
    r.add("Chemtech Cask", sc().on_if(YouPlaySpell, Cond::NotMyTurn, custom(cask)));
    r.add("Forecaster", sc());
    r.add(
        "Frigid Touch",
        sc().target(tg(unit(), "Give a unit -2 Might", true)).spell(might(O::T(0), -2)).ai(AiKind::Debuff(2)),
    );
    r.add(
        "Frostcoat Cub",
        sc().mods(PlayMods { extra_power: 1, ..Default::default() }).on_if(
            Play,
            Cond::Paid,
            Eff::Might(O::Pick(unit().harm()), N::C(-2), Dur::Turn),
        ),
    );
    r.add("Gearhead", sc().stat(Stat::MightFn(gearhead)));
    r.add(
        "Breakneck Mech",
        sc().stat(Stat::AuraKw(unit().when(mech_f), K::Deflect(1)))
            .stat(Stat::AuraKw(unit().when(mech_f), K::Ganking))
            .on_if(Play, Cond::Custom(other_mech), Eff::Ready(O::Me)),
    );
    r.add("Dropboarder", sc().on_if(Play, Cond::Custom(|g, c| g.players[c.pi].gear.len() >= 2), Eff::Ready(O::Me)));
    r.add("Experimental Hexplate", sc());
    r.add("Pickpocket", sc().on(Play, custom(pickpocket)));
    r.add(
        "Production Surge",
        sc().stat(Stat::CostLess(N::Custom(|g, c| {
            if g.units().iter().any(|u| u.ctrl == c.pi && is_mech(g, u.uid)) {
                2
            } else {
                0
            }
        })))
        .spell(seq(vec![token(Tok::Mech, 1, To::Base), draw(1)]))
        .ai(AiKind::Token),
    );
    r.add(
        "Rocket Barrage",
        sc().spell(Eff::Choose(vec![
            ("Deal 4 to a unit in a base", dmg(O::Pick(unit().in_base().harm()), 4)),
            ("Kill a gear", Eff::Kill(O::Pick(gear().enemy()))),
        ]))
        .ai(AiKind::Dmg(4)),
    );
    r.add("Bard, Mercurial", sc().on(Play, custom(bard)));
}
