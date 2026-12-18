//! Partial cards finished, batch 1: restricted resources, granted abilities, cost changes, additional
//! costs, play-from-trash, death information, new events and combat checks.

use super::h::{self, t};
use super::sfd1::is_mech;
use super::unl1::PETS;
use super::Reg;
use crate::cards::{def, CType, Cid, Timing};
use crate::game::*;
use crate::script::*;
use When::*;

const E: Cond = Cond::Empowered;
fn add_r(g: &mut Game, pi: usize, w: Spend, e: i32, p: i32, who: &str) {
    g.players[pi].pool_r.push((w, e, p));
    g.log(
        Some(pi),
        format!(
            "{who}: add {}{}",
            if e > 0 { format!("{e} Energy ") } else { String::new() },
            if p > 0 { format!("{p} Power") } else { String::new() }
        ),
    );
}
fn unit_here_of(g: &Game, src: u32, x: u32) -> bool {
    g.loc_of(src).is_some() && g.loc_of(src) == g.loc_of(x)
}
fn ctrl_of(g: &Game, src: u32) -> Option<usize> {
    g.obj(src).map(|o| o.1).or_else(|| g.bfs.iter().find(|b| b.uid == src).and_then(|b| b.ctrl))
}
fn at_bf(g: &Game, src: u32) -> bool {
    matches!(g.loc_of(src), Some(Loc::Bf(_)))
}
fn is_spell(id: Cid) -> bool {
    def(id).ctype == CType::Spell
}
fn bf_index(g: &Game, src: u32) -> Option<usize> {
    g.bfs.iter().position(|b| b.uid == src)
}

// ---------------------------------------------------------------- granted abilities
fn attach_any(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> =
        g.players[c.pi].gear.iter().filter(|e| e.ctrl == c.pi && def(e.id).equipment).map(|e| e.uid).collect();
    let Ans::Uid(Some(e)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Attach which Equipment?".into(),
        ai: PickAi::Best,
    })?
    else {
        return Ok(());
    };
    let us: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| u.ctrl == c.pi && g.gear(e).and_then(|z| z.attached) != Some(u.uid))
        .map(|u| u.uid)
        .collect();
    if let Ans::Uid(Some(u)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: us,
        optional: false,
        prompt: "Attach it to which unit?".into(),
        ai: PickAi::Best,
    })? {
        g.attach(e, u);
    }
    Ok(())
}
fn pack_of_wonders(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let mut opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == pi).map(|u| u.uid).collect();
    opts.extend(g.players[pi].gear.iter().filter(|x| x.ctrl == pi && x.uid != c.src).map(|x| x.uid));
    let fd: Vec<Card> =
        g.bfs.iter().filter_map(|b| b.facedown.as_ref()).filter(|f| f.owner == pi).map(|f| f.card.clone()).collect();
    opts.extend(fd.iter().map(|x| x.uid));
    let Ans::Uid(Some(x)) =
        g.ask_card(pi, opts, false, "Pack of Wonders: return a friendly unit, gear or facedown card to hand", &fd)?
    else {
        return Ok(());
    };
    if let Some(i) = g.bfs.iter().position(|b| b.facedown.as_ref().is_some_and(|f| f.card.uid == x)) {
        let f = g.bfs[i].facedown.take().unwrap();
        g.players[pi].hand.push(f.card);
        g.log(Some(pi), "Pack of Wonders returns a facedown card to hand");
    } else {
        g.bounce(x);
    }
    Ok(())
}

// ---------------------------------------------------------------- costs
fn vex_cost(g: &Game, src: u32, payer: usize, id: Cid, c: &mut Cost) {
    let Some(v) = g.unit(src) else { return };
    if g.role_of(v, None).is_none() || !is_spell(id) {
        return;
    }
    if payer == v.ctrl {
        if c.energy > 1 {
            c.energy -= 1;
        }
        c.power = (c.power - 1).max(0);
    } else {
        c.energy += 1;
        c.rainbow += 1;
    }
}
fn herald_cost(g: &Game, src: u32, payer: usize, id: Cid, c: &mut Cost) {
    if ctrl_of(g, src) == Some(payer) && def(id).has_tag("Dragon") && c.energy > 1 {
        c.energy = (c.energy - 2).max(1);
    }
}
fn helm_cost(g: &Game, src: u32, payer: usize, id: Cid, c: &mut Cost) {
    if ctrl_of(g, src) != Some(payer) && is_spell(id) {
        c.energy += 1;
        if g.is_empowered(src) {
            c.rainbow += 1;
        }
    }
}
fn researchers_cost(g: &Game, src: u32, payer: usize, id: Cid, c: &mut Cost) {
    if ctrl_of(g, src) == Some(payer) && is_spell(id) && g.is_empowered(src) {
        if c.energy > 1 {
            c.energy -= 1;
        }
        c.power = (c.power - 1).max(0);
    }
}
fn orianna_cost(g: &Game, src: u32, payer: usize, id: Cid, c: &mut Cost) {
    if ctrl_of(g, src) != Some(payer)
        || def(id).ctype != CType::Gear
        || !at_bf(g, src)
        || g.players[payer].once.contains(&(src, 6100))
    {
        return;
    }
    c.energy = (c.energy - 1).max(0);
    c.power = (c.power - 1).max(0);
}
fn vortex_cost(g: &Game, src: u32, _payer: usize, id: Cid, c: &mut Cost) {
    let Some(bi) = bf_index(g, src) else { return };
    if g.showdown.as_ref().is_some_and(|s| s.bf == bi) && def(id).timing == Timing::Reaction {
        c.rainbow += 1;
    }
}
fn stargazer_cost(g: &Game, src: u32, payer: usize, id: Cid, c: &mut Cost) {
    if ctrl_of(g, src) == Some(payer) && !g.paying_from_hand.get() && def(id).kw.flow.is_some() && c.energy > 1 {
        c.energy = (c.energy - 2).max(1);
    }
}
fn not_from_hand_2(g: &Game, _: usize, c: &mut Cost) {
    if !g.paying_from_hand.get() {
        c.energy -= 2;
    }
}
fn yi_power(g: &Game, pi: usize, c: &mut Cost) {
    let x = g.players[pi].xp;
    c.power -= if x >= 11 {
        3
    } else if x >= 6 {
        2
    } else if x >= 3 {
        1
    } else {
        0
    };
}
fn keeper_law(g: &Game, pi: usize, c: &mut Cost) {
    if g.bfs.iter().any(|b| b.ctrl == Some(pi) && b.units.len() == 2) {
        c.power -= 1;
    }
}
fn big_yordle(g: &Game, pi: usize, c: &mut Cost) {
    let n = g.players[pi].hold_points;
    c.energy -= 2 * n;
    c.power -= n;
}
fn jhin_cost(g: &Game, pi: usize, c: &mut Cost) {
    if g.players[pi].spent4 {
        c.energy = 0;
        c.power = 1;
    }
}
fn forge_ab(g: &Game, src: u32, payer: usize, ab_src: u32, _idx: usize, c: &mut Cost) {
    let Some(bi) = bf_index(g, src) else { return };
    if g.bfs[bi].ctrl != Some(payer) || g.gear(ab_src).is_none() || g.players[payer].once.contains(&(src, 6200)) {
        return;
    }
    c.energy = (c.energy - 1).max(0);
}
fn altar_ab(g: &Game, src: u32, payer: usize, ab_src: u32, idx: usize, c: &mut Cost) {
    let Some(bi) = bf_index(g, src) else { return };
    if idx != AB_EMPOWER || g.unit(ab_src).is_none_or(|u| u.ctrl != payer) || g.loc_of(ab_src) != Some(Loc::Bf(bi)) {
        return;
    }
    if c.energy > 0 {
        c.energy -= 1;
    } else if c.rainbow > 0 {
        c.rainbow -= 1;
    }
}
fn sandspinner_ab(g: &Game, src: u32, payer: usize, ab_src: u32, idx: usize, c: &mut Cost) {
    if src == ab_src && idx == AB_EMPOWER && g.players[payer].runes.len() <= 4 {
        c.energy -= 3;
    }
}
fn per_rune_ab(g: &Game, src: u32, payer: usize, ab_src: u32, idx: usize, c: &mut Cost) {
    if src == ab_src && idx == AB_EMPOWER {
        c.energy -= g.players[payer].runes.len() as i32;
    }
}
fn gauntlets_ab(g: &Game, src: u32, payer: usize, ab_src: u32, idx: usize, c: &mut Cost) {
    if src == ab_src && idx == AB_EQUIP {
        let best = g.units().iter().filter(|u| u.ctrl == payer).map(|u| g.might(u)).max().unwrap_or(0);
        c.energy -= best;
    }
}

// ---------------------------------------------------------------- optional additional costs
fn no_change(_: &Game, _: usize, _: Cid, _: &mut Cost) {}
fn kill_friendly_units(g: &mut Game, pi: usize, prompt: &str, many: bool) -> R<Vec<(i32, i32)>> {
    let mut out = vec![];
    loop {
        let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == pi).map(|u| u.uid).collect();
        if opts.is_empty() {
            break;
        }
        let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p: pi,
            options: opts,
            optional: !out.is_empty() || many,
            prompt: prompt.into(),
            ai: PickAi::Worst,
        })?
        else {
            break;
        };
        let d = g.unit(x).map(|u| def(u.id)).unwrap();
        out.push((d.energy, d.power));
        g.kill_unit(x);
        if !many {
            break;
        }
    }
    Ok(out)
}
const CRESCENT: ExtraCost = ExtraCost {
    label: "Pay 1 Power to enter ready",
    required: false,
    avail: |g, pi, _| g.players[pi].spells_played > 0,
    best: |_, _, _, c| c.power += 1,
    pay: |_, _, _| Ok((0, 1)),
};
const KRAKEN: ExtraCost = ExtraCost {
    label: "Spend buffs (1 less Power each)",
    required: false,
    avail: |g, pi, _| g.units().iter().any(|u| u.ctrl == pi && u.buff),
    best: |g, pi, _, c| c.power -= g.units().iter().filter(|u| u.ctrl == pi && u.buff).count() as i32,
    pay: |g, pi, _| {
        let mut n = 0;
        loop {
            let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == pi && u.buff).map(|u| u.uid).collect();
            if opts.is_empty() {
                break;
            }
            let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
                p: pi,
                options: opts,
                optional: n > 0,
                prompt: "Kraken Hunter: spend a buff (skip when done)".into(),
                ai: PickAi::Worst,
            })?
            else {
                break;
            };
            if let Some(u) = g.unit_mut(x) {
                u.buff = false;
            }
            n += 1;
        }
        Ok((0, -n))
    },
};
const LEDROS: ExtraCost = ExtraCost {
    label: "Kill friendly units (1 less Power each)",
    required: false,
    avail: |g, pi, _| g.units().iter().any(|u| u.ctrl == pi),
    best: |g, pi, _, c| c.power -= g.units().iter().filter(|u| u.ctrl == pi).count() as i32,
    pay: |g, pi, _| {
        Ok((
            0,
            -(kill_friendly_units(g, pi, "Commander Ledros: kill a friendly unit (skip when done)", true)?.len()
                as i32),
        ))
    },
};
const ATAKHAN: ExtraCost = ExtraCost {
    label: "Kill a friendly unit to pay less",
    required: false,
    avail: |g, pi, _| g.units().iter().any(|u| u.ctrl == pi),
    best: |g, pi, _, c| {
        let (e, p) = g
            .units()
            .iter()
            .filter(|u| u.ctrl == pi)
            .map(|u| (def(u.id).energy, def(u.id).power))
            .max()
            .unwrap_or((0, 0));
        c.energy -= e;
        c.power -= p;
    },
    pay: |g, pi, _| {
        let k = kill_friendly_units(g, pi, "Atakhan: kill a friendly unit", false)?;
        Ok(k.first().map_or((0, 0), |&(e, p)| (-e, -p)))
    },
};
const DEVOURER: ExtraCost = ExtraCost {
    label: "Kill a friendly unit (2 less)",
    required: false,
    avail: |g, pi, _| g.units().iter().any(|u| u.ctrl == pi),
    best: |_, _, _, c| c.energy -= 2,
    pay: |g, pi, _| {
        kill_friendly_units(g, pi, "Dune Devourer: kill a friendly unit", false)?;
        Ok((-2, 0))
    },
};
fn return_friendly(g: &mut Game, pi: usize, gear: bool, prompt: &str) -> R<i32> {
    let opts: Vec<u32> = if gear {
        g.players[pi].gear.iter().filter(|x| x.ctrl == pi).map(|x| x.uid).collect()
    } else {
        g.units().iter().filter(|u| u.ctrl == pi).map(|u| u.uid).collect()
    };
    let Ans::Uid(Some(x)) =
        g.ask(Req::PickUnit { p: pi, options: opts, optional: false, prompt: prompt.into(), ai: PickAi::Worst })?
    else {
        return Ok(0);
    };
    let e = g.gear(x).map(|z| def(z.id).energy).unwrap_or(0);
    g.bounce(x);
    Ok(e)
}
const SKYSTRIKE: ExtraCost = ExtraCost {
    label: "Return a friendly gear (2 less)",
    required: false,
    avail: |g, pi, _| g.players[pi].gear.iter().any(|x| x.ctrl == pi),
    best: |_, _, _, c| c.energy -= 2,
    pay: |g, pi, _| {
        return_friendly(g, pi, true, "Skystrike Squadron: return a friendly gear to hand")?;
        Ok((-2, 0))
    },
};
const EKKO_COST: ExtraCost = ExtraCost {
    label: "Return a friendly unit (required)",
    required: true,
    avail: |g, pi, _| g.units().iter().any(|u| u.ctrl == pi),
    best: no_change,
    pay: |g, pi, _| {
        return_friendly(g, pi, false, "Return a friendly unit to hand (additional cost)")?;
        Ok((0, 0))
    },
};
const FORGE_SPIRIT: ExtraCost = ExtraCost {
    label: "Return a friendly gear",
    required: false,
    avail: |g, pi, _| g.players[pi].gear.iter().any(|x| x.ctrl == pi),
    best: no_change,
    pay: |g, pi, _| {
        let e = return_friendly(g, pi, true, "Spirit of the Forge: return a friendly gear to hand")?;
        g.players[pi].forge_e = e;
        Ok((0, 0))
    },
};
fn is_pet(d: &crate::cards::CardDef) -> bool {
    PETS.iter().any(|t| d.has_tag(t) || d.name == *t)
}
const WOLF: ExtraCost = ExtraCost {
    label: "Kill a Bird, Cat, Dog or Poro (required)",
    required: true,
    avail: |g, pi, _| g.units().iter().any(|u| u.ctrl == pi && is_pet(def(u.id))),
    best: no_change,
    pay: |g, pi, _| {
        let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == pi && is_pet(def(u.id))).map(|u| u.uid).collect();
        if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p: pi,
            options: opts,
            optional: false,
            prompt: "Stalking Wolf: kill a Bird, Cat, Dog or Poro you control".into(),
            ai: PickAi::Worst,
        })? {
            g.kill_unit(x);
        }
        Ok((0, 0))
    },
};
const POPPY: ExtraCost = ExtraCost {
    label: "Spend 3 XP (3 less)",
    required: false,
    avail: |g, pi, _| g.players[pi].xp >= 3,
    best: |_, _, _, c| c.energy -= 3,
    pay: |g, pi, _| {
        g.spend_xp(pi, 3, "Poppy, Defender of the Meek");
        Ok((-3, 0))
    },
};
const CONSCRIPT: ExtraCost = ExtraCost {
    label: "Spend 5 XP (any enemy unit)",
    required: false,
    avail: |g, pi, _| g.players[pi].xp >= 5,
    best: no_change,
    pay: |g, pi, _| {
        g.spend_xp(pi, 5, "Conscription");
        Ok((0, 0))
    },
};
const SQUARE_UP: ExtraCost = ExtraCost {
    label: "Repeat (discard 1)",
    required: false,
    avail: |g, pi, _| g.players[pi].hand.len() >= 2,
    best: no_change,
    pay: |g, pi, id| {
        let opts: Vec<u32> = g.players[pi].hand.iter().filter(|x| x.id != id).map(|x| x.uid).collect();
        if let Ans::Uid(Some(x)) = g.ask_card(pi, opts, false, "Square Up: discard a card to repeat", &[])? {
            g.discard_specific(pi, &[x]);
        }
        Ok((0, 0))
    },
};
fn might_le3(g: &Game, x: u32) -> bool {
    g.unit(x).is_some_and(|u| g.might(u) <= 3)
}

// ---------------------------------------------------------------- spells and triggers
fn pursuit(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    g.run_eff(&Eff::Move(O::T(0), To::ChooseLoc), c)?;
    let ctrl = g.unit(x).map(|u| u.ctrl).unwrap_or(c.pi);
    let opts: Vec<u32> = g.players[ctrl]
        .gear
        .iter()
        .filter(|e| e.ctrl == ctrl && def(e.id).equipment && e.attached != Some(x))
        .map(|e| e.uid)
        .collect();
    if let Ans::Uid(Some(e)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Relentless Pursuit: you may attach an Equipment to it".into(),
        ai: PickAi::Mine,
    })? {
        g.attach(e, x);
    }
    g.granted_trigs.push((x, c.id, 0));
    Ok(())
}
fn rengar_locs(g: &Game, pi: usize, _: Cid) -> Vec<Dest> {
    match g.showdown.as_ref() {
        Some(sd) if sd.combat && sd.att == pi => vec![Dest::Bf(sd.bf)],
        _ => vec![],
    }
}
fn curtain_call(g: &mut Game, c: &mut Ctx) -> R<()> {
    let modes: Vec<(&'static str, Eff)> = vec![
        ("Draw 1", draw(1)),
        ("Deal 2 to a unit at a battlefield", dmg(O::Pick(unit().at_bf().harm()), 2)),
        ("Deal 3 to a unit at a base", dmg(O::Pick(unit().in_base().harm()), 3)),
        ("Give a unit at a battlefield -4", Eff::Might(O::Pick(unit().at_bf().harm()), N::C(-4), Dur::Turn)),
    ];
    let mut used: Vec<usize> = vec![];
    let repeats = [(0, 0, 0), (1, 0, 0), (0, 0, 1), (1, 0, 1)];
    for (k, &(e, p, a)) in repeats.iter().enumerate() {
        if k > 0
            && !h::pay_opt(
                g,
                c,
                e,
                p,
                a,
                &format!(
                    "pay the Repeat cost ({}{}) to choose another mode",
                    if e > 0 { "1" } else { "" },
                    if a > 0 { " + 1 Power" } else { "" }
                ),
            )?
        {
            break;
        }
        let open: Vec<usize> = (0..modes.len()).filter(|i| !used.contains(i)).collect();
        let Ans::Mode(i) = g.ask(Req::Mode {
            p: c.pi,
            options: open.iter().map(|&i| modes[i].0.to_string()).collect(),
            prompt: "Curtain Call: choose one you haven't chosen".into(),
        })?
        else {
            break;
        };
        let m = open[i.min(open.len() - 1)];
        used.push(m);
        g.run_eff(&modes[m].1, c)?;
    }
    Ok(())
}
fn grenade(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(mut x) = t(c, 0) else { return Ok(()) };
    let mut times = 0;
    for _ in 0..8 {
        let k = 2 + times + g.bonus_dmg(x);
        g.log(Some(c.pi), format!("Dancing Grenade deals {k} to {}", g.name_of(x)));
        g.deal_damage(x, k);
        times += 1;
        let Some(o) = g.unit(x).map(|u| u.ctrl) else { break };
        let cost = Cost { rainbow: 1, ..Default::default() };
        if g.pay_plan(o, &cost).is_none() {
            break;
        }
        let yes = matches!(
            g.ask(Req::YesNo {
                p: o,
                prompt: format!("Dancing Grenade: pay 1 Power to throw it again (it deals {})?", 3 + times),
                card: Some(c.id),
                ai: true
            })?,
            Ans::Bool(true)
        );
        if !yes {
            break;
        }
        let plan = g.pay_plan(o, &cost).unwrap();
        g.apply_pay(o, &plan);
        let opts: Vec<u32> = g.units().iter().map(|u| u.uid).filter(|&u| g.can_choose(o, u)).collect();
        let Ans::Uid(Some(y)) = g.ask(Req::PickUnit {
            p: o,
            options: opts,
            optional: false,
            prompt: "Dancing Grenade: throw it at which unit?".into(),
            ai: PickAi::Theirs,
        })?
        else {
            break;
        };
        x = y;
    }
    Ok(())
}
fn ok_cost(e: i32, p: i32, a: i32) -> Option<Cost> {
    Some(Cost { energy: e, power: p, rainbow: a, ..Default::default() })
}
fn in_trash_ok(g: &Game, pi: usize, uid: u32) -> bool {
    g.players[pi].trash_ok.contains(&uid)
}
fn allow_trash(g: &mut Game, c: &mut Ctx) -> R<()> {
    if !g.players[c.pi].trash_ok.contains(&c.src) {
        g.players[c.pi].trash_ok.push(c.src);
        g.log(Some(c.pi), format!("{} can be played from the trash this turn", def(c.id).name));
    }
    Ok(())
}
fn played_big(g: &Game, c: &Ctx) -> bool {
    let Some(x) = c.it else { return false };
    let id = g.find_card(x).or_else(|| {
        g.chain.iter().find_map(|i| match &i.kind {
            ChainKind::Spell { card, .. } if card.uid == x => Some(card.id),
            _ => None,
        })
    });
    id.is_some_and(|i| def(i).energy >= 7)
}
fn death_from_below(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let small = might_le3(g, x);
    g.run_eff(&Eff::Kill(O::T(0)), c)?;
    if small && g.unit(x).is_none() {
        g.players[c.pi].trash_ok.push(c.src);
        g.log(Some(c.pi), "Death from Below can be played again from the trash for 1 Power");
    }
    Ok(())
}
fn rocket_back(g: &mut Game, c: &mut Ctx) -> R<()> {
    if g.players[c.pi].hand.is_empty() || !g.players[c.pi].trash.iter().any(|x| x.uid == c.src) {
        return Ok(());
    }
    let yes = matches!(
        g.ask(Req::YesNo {
            p: c.pi,
            prompt: "Super Mega Death Rocket!: discard 1 to return it to your hand?".into(),
            card: Some(c.id),
            ai: true
        })?,
        Ans::Bool(true)
    );
    if !yes {
        return Ok(());
    }
    g.run_eff(&discard(1), c)?;
    if let Some(i) = g.players[c.pi].trash.iter().position(|x| x.uid == c.src) {
        let card = g.players[c.pi].trash.remove(i);
        g.players[c.pi].hand.push(card);
    }
    Ok(())
}

// ---------------------------------------------------------------- death information
fn dead(g: &Game, c: &Ctx) -> Option<Dead> {
    c.it.and_then(|x| g.dead.get(&x).copied())
}
fn shrine(g: &mut Game, c: &mut Ctx) -> R<()> {
    if g.gear(c.src).is_none_or(|x| x.exhausted) {
        return Ok(());
    }
    let yes = matches!(
        g.ask(Req::YesNo { p: c.pi, prompt: "Solari Shrine: exhaust to draw 1?".into(), card: Some(c.id), ai: true })?,
        Ans::Bool(true)
    );
    if yes {
        g.set_exhausted(c.src, true);
        g.draw(c.pi, 1);
    }
    Ok(())
}
fn sanctum(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(d) = dead(g, c) else { return Ok(()) };
    let key = (c.src, 6300 + d.ctrl as u32);
    if d.token || g.players[d.ctrl].once.contains(&key) {
        return Ok(());
    }
    g.players[d.ctrl].once.push(key);
    g.token(d.ctrl, Cid::named("Recruit"), Dest::Base, false, false);
    Ok(())
}
fn shard(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(d) = dead(g, c) else { return Ok(()) };
    if !d.beginning || g.players[c.pi].once.contains(&(c.src, 6400)) {
        return Ok(());
    }
    g.players[c.pi].once.push((c.src, 6400));
    // each opponent kills one of their units
    for o in g.opps(c.pi) {
        let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == o).map(|u| u.uid).collect();
        if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p: o,
            options: opts,
            optional: false,
            prompt: "Shard of Undoing: kill one of your units".into(),
            ai: PickAi::Worst,
        })? {
            let mut cc = c.clone();
            cc.prev = vec![x];
            g.run_eff(&Eff::Kill(O::Prev), &mut cc)?;
        }
    }
    Ok(())
}
fn armorer(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = c.it else { return Ok(()) };
    if c.bf.is_none() {
        return Ok(());
    }
    let Some(i) = g.players[c.pi].trash.iter().position(|y| y.uid == x) else { return Ok(()) };
    let nm = def(g.players[c.pi].trash[i].id).name;
    if h::pay_opt(g, c, 1, 0, 0, &format!("pay 1 to return {nm} to hand"))? {
        if let Some(i) = g.players[c.pi].trash.iter().position(|y| y.uid == x) {
            let card = g.players[c.pi].trash.remove(i);
            g.players[c.pi].hand.push(card);
        }
    }
    Ok(())
}
fn helm(g: &mut Game, c: &mut Ctx) -> R<()> {
    if !dead(g, c).is_some_and(|d| d.buff) {
        return Ok(());
    }
    g.run_eff(&Eff::Buff(O::Pick(unit().friendly())), c)
}

// ---------------------------------------------------------------- misc
fn mighty_ready(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = c.it else { return Ok(()) };
    if g.unit(x).is_none_or(|u| !u.exhausted) {
        return Ok(());
    }
    if h::pay_opt(g, c, 0, 1, 0, &format!("pay 1 Power to ready {}", g.name_of(x)))? {
        g.set_exhausted(x, false);
    }
    Ok(())
}
fn fiora_legend(g: &mut Game, c: &mut Ctx) -> R<()> {
    if g.players[c.pi].legend.exhausted {
        return Ok(());
    }
    let yes = matches!(
        g.ask(Req::YesNo {
            p: c.pi,
            prompt: "Fiora: exhaust to channel 1 rune exhausted?".into(),
            card: Some(c.id),
            ai: true
        })?,
        Ans::Bool(true)
    );
    if yes {
        g.set_exhausted(c.src, true);
        g.channel(c.pi, 1, true);
    }
    Ok(())
}
fn delay(g: &mut Game, c: &mut Ctx, tag: i32) -> R<()> {
    let b =
        c.bf.or_else(|| match g.loc_of(c.src) {
            Some(Loc::Bf(i)) => Some(i),
            _ => None,
        })
        .unwrap_or(0);
    g.players[c.pi].next_main.push((c.src, tag, b));
    Ok(())
}
fn run_delayed(g: &mut Game, c: &mut Ctx, tag: i32) -> R<()> {
    let mine: Vec<(u32, i32, usize)> =
        g.players[c.pi].next_main.iter().copied().filter(|x| x.0 == c.src && x.1 == tag).collect();
    g.players[c.pi].next_main.retain(|x| !(x.0 == c.src && x.1 == tag));
    for (_, _, bi) in mine {
        match tag {
            1 => {
                // Iascylla
                let opts: Vec<u32> = g
                    .units()
                    .iter()
                    .filter(|u| g.foe(c.pi, u.ctrl) && g.loc_of(u.uid) != Some(Loc::Bf(bi)))
                    .map(|u| u.uid)
                    .filter(|&u| g.can_choose(c.pi, u))
                    .collect();
                if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
                    p: c.pi,
                    options: opts,
                    optional: true,
                    prompt: "Iascylla: you may move an enemy unit to her battlefield".into(),
                    ai: PickAi::Theirs,
                })? {
                    g.move_unit(x, Dest::Bf(bi));
                }
            }
            _ => {
                g.players[c.pi].pool_p += 1;
                g.log(Some(c.pi), "Blue Sentinel: add 1 Power");
            }
        }
    }
    Ok(())
}
fn kato(g: &mut Game, c: &mut Ctx) -> R<()> {
    let m = g.unit(c.src).map(|u| g.might(u).max(0)).unwrap_or(0);
    let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi && u.uid != c.src).map(|u| u.uid).collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Kato the Arm: give another friendly unit my Might and keywords".into(),
        ai: PickAi::Best,
    })? {
        let mut cc = c.clone();
        cc.prev = vec![x];
        g.run_eff(
            &seq(vec![Eff::Might(O::Prev, N::C(m), Dur::Turn), Eff::Give(O::Prev, K::Deflect(1), Dur::Turn)]),
            &mut cc,
        )?;
    }
    Ok(())
}
fn excess(n: i32) -> Cond {
    Cond::Custom(match n {
        5 => |g: &Game, c: &Ctx| g.excess[c.pi] >= 5,
        _ => |g: &Game, c: &Ctx| g.excess[c.pi] >= 3,
    })
}
fn after_attack(g: &Game, c: &Ctx) -> bool {
    g.excess[c.pi] > 0 || g.combat_hurt.iter().any(|_| true)
}
fn sivir(g: &mut Game, c: &mut Ctx) -> R<()> {
    let n = g.excess[c.pi];
    g.run_eff(&Eff::Dmg(O::MayPick(unit().enemy()), N::C(n)), c)
}
fn vi_legend(g: &mut Game, c: &mut Ctx) -> R<()> {
    if g.players[c.pi].legend.exhausted || g.excess[c.pi] < 3 {
        return Ok(());
    }
    let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi && u.exhausted).map(|u| u.uid).collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Vi: you may exhaust her to ready a unit".into(),
        ai: PickAi::Best,
    })? {
        g.set_exhausted(c.src, true);
        g.set_exhausted(x, false);
    }
    Ok(())
}
fn pursuer(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = c.it else { return Ok(()) };
    let from = if c.x > 0 { Some(Loc::Bf((c.x - 1) as usize)) } else { Some(Loc::Base(c.pi)) };
    if g.loc_of(c.src) != from || g.unit(c.src).is_none_or(|u| u.no_move) {
        return Ok(());
    }
    let to = match g.loc_of(x) {
        Some(Loc::Bf(i)) => Dest::Bf(i),
        _ => Dest::Base,
    };
    let yes = matches!(
        g.ask(Req::YesNo {
            p: c.pi,
            prompt: format!("Stealthy Pursuer: follow {}?", g.name_of(x)),
            card: Some(c.id),
            ai: true
        })?,
        Ans::Bool(true)
    );
    if yes {
        g.move_unit(c.src, to);
    }
    Ok(())
}
fn voli_imposing(g: &Game, c: &Ctx) -> bool {
    c.bf.is_some() && g.loc_of(c.src) != c.bf.map(Loc::Bf)
}
fn deadbloom_locs(g: &Game, pi: usize, _: Cid) -> Vec<Dest> {
    (0..g.bfs.len())
        .filter(|&i| {
            g.bfs[i].ctrl.is_some_and(|o| g.foe(pi, o))
                && g.bfs[i].units.iter().any(|u| g.foe(pi, u.ctrl))
                && g.bf_open(pi, i)
        })
        .map(Dest::Bf)
        .collect()
}
fn arachnoid_locs(g: &Game, _src: u32, pi: usize, _: Cid) -> Vec<Dest> {
    (0..g.bfs.len())
        .filter(|&i| {
            g.bfs[i].units.iter().filter(|u| g.foe(pi, u.ctrl)).count() == 1
                && !g.bfs[i].units.iter().any(|u| u.ctrl == pi)
        })
        .map(Dest::Bf)
        .collect()
}
fn mf_locs(g: &Game, _src: u32, pi: usize, _: Cid) -> Vec<Dest> {
    (0..g.bfs.len())
        .filter(|&i| g.bfs[i].units.is_empty() && !g.bfs[i].ctrl.is_some_and(|o| g.foe(pi, o)) && g.bf_open(pi, i))
        .map(Dest::Bf)
        .collect()
}
fn conquered_only(g: &Game, pi: usize, d: Dest) -> bool {
    matches!(d, Dest::Bf(i) if g.scored[pi].contains(&i) && g.bfs[i].ctrl == Some(pi))
}
fn wolf_locs(g: &Game, pi: usize, _: Cid) -> Vec<Dest> {
    (0..g.bfs.len())
        .filter(|&i| g.bfs[i].units.iter().any(|u| u.ctrl == pi && is_pet(def(u.id))))
        .map(Dest::Bf)
        .collect()
}
fn conscription(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    if !c.paid && !might_le3(g, x) {
        g.log(Some(c.pi), "Conscription: the unit is too big without the XP cost");
        return Ok(());
    }
    g.run_eff(&Eff::Control(O::T(0)), c)?;
    g.set_exhausted(x, true);
    g.recall(x);
    Ok(())
}

pub fn add(r: &mut Reg) {
    // restricted resources
    r.add(
        "Kai'Sa, Daughter of the Void",
        sc().act_full(
            act(
                "Add 1 Power (spells only)",
                cost().t(),
                custom(|g, c| {
                    add_r(g, c.pi, Spend::Spells, 0, 1, "Kai'Sa");
                    Ok(())
                }),
            )
            .mana(),
        ),
    );
    r.add(
        "Ornn, Fire Below the Mountain",
        sc().act_full(
            act(
                "Add 1 Power (gear only)",
                cost().t(),
                custom(|g, c| {
                    add_r(g, c.pi, Spend::GearAll, 0, 1, "Ornn");
                    Ok(())
                }),
            )
            .mana(),
        ),
    );
    r.add(
        "Lux, Crownguard",
        sc().act_full(
            act(
                "Add 2 Energy (spells only)",
                cost().t(),
                custom(|g, c| {
                    add_r(g, c.pi, Spend::Spells, 2, 0, "Lux");
                    Ok(())
                }),
            )
            .mana(),
        ),
    );
    r.add(
        "Renekton, Butcher of the Sands",
        sc().act_full(
            act(
                "Add 2 Energy (units only)",
                cost().a(2).t(),
                custom(|g, c| {
                    add_r(g, c.pi, Spend::UnitStuff, 2, 0, "Renekton");
                    Ok(())
                }),
            )
            .mana(),
        ),
    );
    r.add(
        "Diana, Scorn of the Moon",
        sc().act_full(
            act(
                "Add 1 Energy (showdowns only)",
                cost().t(),
                custom(|g, c| {
                    add_r(g, c.pi, Spend::Showdown, 1, 0, "Diana");
                    Ok(())
                }),
            )
            .mana(),
        ),
    );
    r.add(
        "Mordekaiser, Iron Revenant",
        sc().act_full(
            act(
                "Banish from trash: add 1 Power (units and gear)",
                cost().t(),
                custom(|g, c| {
                    let opts: Vec<u32> = g.players[c.pi]
                        .trash
                        .iter()
                        .filter(|x| matches!(def(x.id).ctype, CType::Unit | CType::Gear))
                        .map(|x| x.uid)
                        .collect();
                    let Ans::Uid(Some(x)) =
                        g.ask_card(c.pi, opts, false, "Mordekaiser: banish a unit or gear from your trash", &[])?
                    else {
                        return Ok(());
                    };
                    if let Some(i) = g.players[c.pi].trash.iter().position(|y| y.uid == x) {
                        let card = g.players[c.pi].trash.remove(i);
                        g.players[c.pi].banished.push(card);
                    }
                    add_r(g, c.pi, Spend::UnitsGear, 0, 1, "Mordekaiser");
                    Ok(())
                }),
            )
            .mana()
            .when(Cond::Custom(|g, c| {
                g.players[c.pi].trash.iter().any(|x| matches!(def(x.id).ctype, CType::Unit | CType::Gear))
            })),
        ),
    );
    // granted abilities
    r.add(
        "Forge of the Fluft",
        sc().stat(Stat::LegendGetsActs).act_full(
            act("Attach an Equipment you control", cost().t(), custom(attach_any))
                .when(Cond::Custom(|g, c| g.players[c.pi].gear.iter().any(|e| e.ctrl == c.pi && def(e.id).equipment))),
        ),
    );
    r.add(
        "Heartening Soul",
        sc().on(
            Play,
            custom(|g, c| {
                let l = g.players[c.pi].legend.uid;
                g.set_exhausted(l, false);
                Ok(())
            }),
        )
        .stat(Stat::LegendGetsActs)
        .act_full(act("Give a unit +3 Might", cost().t(), might(O::T(0), 3)).target(tg(
            unit(),
            "Give which unit +3?",
            false,
        ))),
    );
    r.add("Gardens of Becoming", sc().stat(Stat::UnitsHereGetActs).act("Gain 1 XP", cost().t(), Eff::Xp(N::C(1))));
    r.add(
        "Black Market",
        sc().stat(Stat::AllLegendsGetActs).act_full(act("Draw 1", cost().a(2), draw(1)).once().when(Cond::MyTurn)),
    );
    r.add(
        "Pack of Wonders",
        sc().act("Return another friendly unit, gear or facedown card", cost().t(), custom(pack_of_wonders)),
    );
    r.add(
        "Relentless Pursuit",
        sc().target(tg(unit().friendly(), "Choose a friendly unit to move", false))
            .spell(custom(pursuit))
            .on(Conquer, may("Move it to its base", Eff::Move(O::Me, To::Base))),
    );
    r.add("Rengar, Pouncing", sc().stat(Stat::ExtraPlayLocs(rengar_locs)));
    r.add(
        "Sacrifice",
        sc().mods(PlayMods {
            kill_friendly: true,
            sac_ok: Some(|g, x| g.unit(x).is_some_and(|u| g.mighty(u))),
            ..Default::default()
        })
        .spell(seq(vec![draw(2), Eff::Channel(N::C(1), true)])),
    );
    r.add("Vex, Cheerless", sc().stat(Stat::CostMod(vex_cost)));
    r.add("Rek'Sai, Breacher", sc());
    r.add("Mageseeker Warden", sc().stat(Stat::OppUnitsToBase(Cond::AtBf)));
    // cost changes
    r.add("Herald of Scales", sc().stat(Stat::CostMod(herald_cost)));
    r.add("Helm of Suppression", sc().stat(Stat::CostMod(helm_cost)));
    r.add("Applied Researchers", sc().stat(Stat::CostMod(researchers_cost)));
    r.add(
        "Keeper of Law",
        sc().stat(Stat::CostLess(N::Custom(|g, c| {
            if g.bfs.iter().any(|b| b.ctrl == Some(c.pi) && b.units.len() == 2) {
                2
            } else {
                0
            }
        })))
        .stat(Stat::SelfCost(keeper_law)),
    );
    r.add(
        "Master Yi, Unstoppable",
        sc().stat(Stat::CostLess(N::Custom(|g, c| {
            let x = g.players[c.pi].xp;
            if x >= 11 {
                6
            } else if x >= 6 {
                4
            } else if x >= 3 {
                2
            } else {
                0
            }
        })))
        .stat(Stat::SelfCost(yi_power))
        .stat(Stat::Grant(K::CantBeChosen, Cond::Level(16))),
    );
    r.add("Needlessly Large Yordle", sc().stat(Stat::SelfCost(big_yordle)));
    r.add(
        "Orianna, Mechanical Marvel",
        sc().stat(Stat::CostMod(orianna_cost)).on_if(
            YouPlayAny,
            Cond::Custom(|g, c| at_bf(g, c.src) && c.it.and_then(|x| g.gear(x)).is_some()),
            custom(|g, c| {
                if !g.players[c.pi].once.contains(&(c.src, 6100)) {
                    g.players[c.pi].once.push((c.src, 6100));
                }
                Ok(())
            }),
        ),
    );
    r.add("Mystic Vortex", sc().stat(Stat::CostMod(vortex_cost)));
    r.add(
        "Vaults of Helia",
        sc().on(
            HoldHere,
            custom(|g, c| {
                g.players[c.pi].unit_tax = 1;
                g.log(Some(c.pi), "Vaults of Helia: your non-token units cost 1 more this turn");
                Ok(())
            }),
        ),
    );
    r.add("Void Drone", sc().stat(Stat::SelfCost(not_from_hand_2)));
    r.add(
        "Drag Under",
        sc().stat(Stat::SelfCost(not_from_hand_2))
            .target(tg(unit().at_bf(), "Kill a unit at a battlefield", true))
            .spell(Eff::Kill(O::T(0)))
            .ai(AiKind::Kill),
    );
    r.add("Stargazer", sc().stat(Stat::CostMod(stargazer_cost)));
    r.add("Marai Spire", sc());
    r.add(
        "Piltovan Forge",
        sc().stat(Stat::AbilityCostMod(forge_ab)).on_if(
            YouUseGearAbility,
            Cond::Custom(|g, c| g.bfs.iter().any(|b| b.uid == c.src && b.ctrl == Some(c.pi))),
            custom(|g, c| {
                if !g.players[c.pi].once.contains(&(c.src, 6200)) {
                    g.players[c.pi].once.push((c.src, 6200));
                }
                Ok(())
            }),
        ),
    );
    r.add("Risen Altar", sc().stat(Stat::AbilityCostMod(altar_ab)));
    r.add("Prize of Progress", sc().on(YouUseGearAbility, might(O::Me, 1)));
    r.add(
        "Baccai Sandspinner",
        sc().stat(Stat::Grant(K::Deflect(1), E))
            .stat(Stat::Grant(K::Assault(2), E))
            .stat(Stat::AbilityCostMod(sandspinner_ab)),
    );
    r.add("Frostcoat Mother", sc().stat(Stat::Might(3, E)).stat(Stat::AbilityCostMod(per_rune_ab)));
    r.add(
        "Grumpy Rockbear",
        sc().stat(Stat::Grant(K::Deflect(1), E))
            .stat(Stat::Grant(K::Shield(3), E))
            .stat(Stat::AbilityCostMod(per_rune_ab)),
    );
    r.add("Hextech Gauntlets", sc().stat(Stat::AbilityCostMod(gauntlets_ab)));
    r.add("Jhin, Meticulous Killer", sc().stat(Stat::SelfCost(jhin_cost)));
    // additional costs
    r.add(
        "Crescent Guardian",
        sc().mods(PlayMods { extra: Some(CRESCENT), ..Default::default() }).on_if(Play, Cond::Paid, Eff::Ready(O::Me)),
    );
    r.add("Kraken Hunter", sc().mods(PlayMods { extra: Some(KRAKEN), ..Default::default() }));
    r.add("Commander Ledros", sc().mods(PlayMods { extra: Some(LEDROS), ..Default::default() }));
    r.add(
        "Atakhan",
        sc().mods(PlayMods { extra: Some(ATAKHAN), ..Default::default() }).on(
            Attack,
            custom(|g, c| {
                let Some(sd) = g.showdown.as_ref() else { return Ok(()) };
                let (d, bi) = (sd.def, sd.bf);
                let opts: Vec<u32> = g.bfs[bi].units.iter().filter(|u| u.ctrl == d).map(|u| u.uid).collect();
                if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
                    p: d,
                    options: opts,
                    optional: false,
                    prompt: "Atakhan: kill one of your units here".into(),
                    ai: PickAi::Worst,
                })? {
                    let mut cc = c.clone();
                    cc.prev = vec![x];
                    g.run_eff(&Eff::Kill(O::Prev), &mut cc)?;
                }
                Ok(())
            }),
        ),
    );
    r.add("Dune Devourer", sc().mods(PlayMods { extra: Some(DEVOURER), ..Default::default() }));
    r.add("Skystrike Squadron", sc().mods(PlayMods { extra: Some(SKYSTRIKE), ..Default::default() }));
    r.add("Ekko, Ingenious", sc().mods(PlayMods { extra: Some(EKKO_COST), ..Default::default() }));
    r.add(
        "Parallel Convergence",
        sc().mods(PlayMods { extra: Some(EKKO_COST), ..Default::default() })
            .target(tg(unit().at_bf(), "Deal 5 to a unit at a battlefield", true))
            .spell(dmg(O::T(0), 5))
            .ai(AiKind::Dmg(5)),
    );
    r.add(
        "Spirit of the Forge",
        sc().mods(PlayMods { extra: Some(FORGE_SPIRIT), ..Default::default() }).on_if(
            Play,
            Cond::Paid,
            custom(|g, c| {
                let e = std::mem::take(&mut g.players[c.pi].forge_e);
                g.set_exhausted(c.src, false);
                if let Some(u) = g.unit_mut(c.src) {
                    u.temp += e;
                }
                Ok(())
            }),
        ),
    );
    r.add(
        "Stalking Wolf",
        sc().mods(PlayMods { extra: Some(WOLF), ..Default::default() }).stat(Stat::ExtraPlayLocs(wolf_locs)),
    );
    r.add("Poppy, Defender of the Meek", sc().mods(PlayMods { extra: Some(POPPY), ..Default::default() }));
    r.add(
        "Conscription",
        sc().mods(PlayMods { extra: Some(CONSCRIPT), ..Default::default() })
            .target(tg(
                unit().enemy().at_bf(),
                "Take an enemy unit at a battlefield (3 Might or less, any with 5 XP)",
                true,
            ))
            .spell(custom(conscription))
            .ai(AiKind::Kill),
    );
    r.add(
        "Square Up",
        sc().mods(PlayMods { extra: Some(SQUARE_UP), ..Default::default() })
            .target(tg(unit(), "Give a unit Assault 4", false))
            .spell(seq(vec![
                Eff::Give(O::T(0), K::Assault(4), Dur::Turn),
                iff(Cond::Paid, Eff::Give(O::T(0), K::Assault(4), Dur::Turn)),
            ]))
            .ai(AiKind::Pump(4)),
    );
    r.add("Curtain Call", sc().spell(custom(curtain_call)).ai(AiKind::Dmg(2)));
    r.add(
        "Dancing Grenade",
        sc().target(tg(unit(), "Deal 2 to a unit", true)).spell(custom(grenade)).ai(AiKind::Dmg(2)),
    );
    // play from the trash
    r.add(
        "Death from Below",
        sc().target(tg(unit().at_bf(), "Kill a unit at a battlefield", true))
            .spell(custom(death_from_below))
            .ai(AiKind::Kill)
            .stat(Stat::TrashPlay(|g, pi, u| if in_trash_ok(g, pi, u) { ok_cost(0, 0, 1) } else { None })),
    );
    r.add(
        "Undying Legion",
        sc().stat(Stat::TrashPlay(|g, pi, _| {
            if g.players[pi].played >= 1 {
                Some(Cost { energy: 3, power: 1, dom: Some(crate::cards::Dom::Fury), ..Default::default() })
            } else {
                None
            }
        })),
    );
    r.add(
        "Forbidden Technique",
        sc().target(tg(unit(), "Ready a unit", false))
            .spell(Eff::Ready(O::T(0)))
            .stat(Stat::InTrash)
            .stat(Stat::TrashPlay(|g, pi, u| {
                if in_trash_ok(g, pi, u) {
                    Some(Cost { energy: 1, power: 2, dom: Some(crate::cards::Dom::Fury), ..Default::default() })
                } else {
                    None
                }
            }))
            .on_if(
                YouPlayAny,
                Cond::Custom(|g, c| played_big(g, c) && g.players[c.pi].trash.iter().any(|x| x.uid == c.src)),
                custom(allow_trash),
            ),
    );
    r.add(
        "Meticulous Restorationist",
        sc().stat(Stat::InTrash)
            .stat(Stat::TrashPlay(|g, pi, u| {
                if in_trash_ok(g, pi, u) {
                    Some(Cost { power: 1, dom: Some(crate::cards::Dom::Order), ..Default::default() })
                } else {
                    None
                }
            }))
            .on_if(
                YouPlayAny,
                Cond::Custom(|g, c| played_big(g, c) && g.players[c.pi].trash.iter().any(|x| x.uid == c.src)),
                custom(allow_trash),
            ),
    );
    r.add(
        "Immortal Phoenix",
        sc().stat(Stat::InTrash)
            .stat(Stat::TrashPlay(|g, pi, u| {
                if in_trash_ok(g, pi, u) {
                    Some(Cost { energy: 1, power: 1, dom: Some(crate::cards::Dom::Fury), ..Default::default() })
                } else {
                    None
                }
            }))
            .on_if(
                EnemyDies,
                Cond::Custom(|g, c| {
                    dead(g, c).is_some_and(|d| d.by_spell == Some(c.pi))
                        && g.players[c.pi].trash.iter().any(|x| x.uid == c.src)
                }),
                custom(allow_trash),
            ),
    );
    r.add(
        "Super Mega Death Rocket!",
        sc().target(tg(unit(), "Deal 5 to a unit", true))
            .spell(dmg(O::T(0), 5))
            .ai(AiKind::Dmg(5))
            .stat(Stat::InTrash)
            .on(YouConquer, custom(rocket_back)),
    );
    // death information
    r.add(
        "Solari Shrine",
        sc().on_if(EnemyDies, Cond::Custom(|g, c| dead(g, c).is_some_and(|d| d.stunned)), custom(shrine)),
    );
    r.add(
        "Storm Raptor",
        sc().on_if(
            EnemyDies,
            Cond::Custom(|g, c| {
                dead(g, c).is_some_and(|d| d.stunned && d.bf.is_some() && d.bf.map(Loc::Bf) == g.loc_of(c.src))
            }),
            draw(1),
        ),
    );
    r.add("Vanguard Helm", sc().on(FriendlyDies, custom(helm)));
    r.add("Unsung Hero", sc().on_if(Die, Cond::Custom(|g, c| g.dead.get(&c.src).is_some_and(|d| d.mighty)), draw(2)));
    r.add(
        "Baccai Witherclaw",
        sc().stat(Stat::Might(2, E)).on_if(
            Die,
            Cond::Custom(|g, c| g.dead.get(&c.src).is_some_and(|d| d.empowered)),
            Eff::Channel(N::C(2), true),
        ),
    );
    r.add(
        "Noxian Emissary",
        sc().on_if(
            Die,
            Cond::Custom(|g, c| g.dead.get(&c.src).is_some_and(|d| d.empowered)),
            token(Tok::Recruit, 2, To::Base),
        ),
    );
    r.add(
        "Lingering Animus",
        sc().on_if(
            Play,
            Cond::Custom(|g, c| g.players[c.pi].deaths > 0 || g.players[c.pi].gear_deaths > 0),
            Eff::Ready(O::Me),
        ),
    );
    r.add("Black Rose Sanctum", sc().on(FriendlyDies, custom(sanctum)).on(EnemyDies, custom(sanctum)));
    r.add("Shard of Undoing", sc().on(FriendlyDies, custom(shard)));
    r.add(
        "Shadow Watcher",
        sc().on_if(
            Play,
            Cond::Custom(|g, c| g.dead.values().any(|d| d.ctrl == c.pi && d.beginning)),
            Eff::Ready(O::Me),
        ),
    );
    r.add("Battlefield Armorer", sc().on(FriendlyGearDies, custom(armorer)));
    r.add(
        "Siphoning Strike",
        sc().target(tg(unit().at_bf(), "Deal 4 (7 with 7+ runes) to a unit at a battlefield", true))
            .spell(seq(vec![
                custom(|g, c| {
                    if let Some(x) = t(c, 0) {
                        g.players[c.pi].death_channel.push(x);
                    }
                    Ok(())
                }),
                Eff::Dmg(O::T(0), N::Custom(|g, c| if g.players[c.pi].runes.len() >= 7 { 7 } else { 4 })),
            ]))
            .ai(AiKind::Dmg(4)),
    );
    // new events
    r.add("Fiora, Worthy", sc().on(YouUnitMighty, custom(mighty_ready)));
    r.add("Fiora, Grand Duelist", sc().on(YouUnitMighty, custom(fiora_legend)));
    r.add("Frigid Jewel", sc().on(YouDrawSecond, might(O::Pick(unit().friendly()), 2)));
    r.add("Sumpworks Map", sc().on(OppScores, draw(1)));
    r.add(
        "Illaoi, Prophet of the Great Kraken",
        sc().on(Play, token(Tok::Tentacle, 1, To::Base))
            .on(Conquer, token(Tok::Tentacle, 1, To::Base))
            .on(Hold, token(Tok::Tentacle, 1, To::Base))
            .stat(Stat::MightFn(|g, me, _| {
                let Some(u) = g.unit(me) else { return 0 };
                g.units().iter().filter(|v| v.ctrl == u.ctrl && (def(v.id).token || v.copy)).count() as i32
            })),
    );
    r.add(
        "Udyr, Wildman",
        sc().act_full(
            act(
                "Spend my buff: choose one",
                cost(),
                custom(|g, c| {
                    if let Some(u) = g.unit_mut(c.src) {
                        u.buff = false;
                    }
                    g.run_eff(
                        &Eff::ChooseFresh(vec![
                            ("Deal 2 to a unit at a battlefield", Eff::Dmg(O::Pick(unit().at_bf().harm()), N::C(2))),
                            ("Stun a unit at a battlefield", Eff::Stun(O::Pick(unit().at_bf().harm()))),
                            ("Ready me", Eff::Ready(O::Me)),
                            ("Give me Ganking this turn", Eff::Give(O::Me, K::Ganking, Dur::Turn)),
                        ]),
                        c,
                    )
                }),
            )
            .when(Cond::Custom(|g, c| g.unit(c.src).is_some_and(|u| u.buff))),
        ),
    );
    r.add(
        "Aphelios, Exalted",
        sc().on(
            AttachedTo,
            Eff::ChooseFresh(vec![
                ("Ready 2 runes", Eff::ReadyRunes(N::C(2))),
                ("Channel 1 rune exhausted", Eff::Channel(N::C(1), true)),
                ("Buff a friendly unit", Eff::Buff(O::Pick(unit().friendly()))),
            ]),
        ),
    );
    r.add("Iascylla", sc().on(Hold, custom(|g, c| delay(g, c, 1))).on(MainStart, custom(|g, c| run_delayed(g, c, 1))));
    r.add(
        "Blue Sentinel",
        sc().on(Hold, custom(|g, c| delay(g, c, 2))).on(MainStart, custom(|g, c| run_delayed(g, c, 2))),
    );
    r.add("Affectionate Poro", sc().on_if(CombatEnds, Cond::Custom(|_, c| c.x == 0), draw(1)));
    r.add("Mournful Witness", sc().stat(Stat::Might(2, E)).on(CombatEnds, iff(Cond::Not(&E), Eff::Empower(O::Me))));
    r.add(
        "Lotus Trap",
        sc().target(tg(unit(), "Double all damage to a unit this turn", true)).spell(custom(|g, c| {
            if let Some(x) = t(c, 0) {
                g.double_dmg.push(x);
            }
            Ok(())
        })),
    );
    r.add("Kato the Arm", sc().on(MoveToBf, custom(kato)));
    // excess combat damage
    r.add("Tryndamere, Barbarian", sc().on_if(Conquer, excess(5), Eff::Score(N::C(1))));
    r.add("Sivir, Ambitious", sc().on_if(Conquer, excess(5), custom(sivir)));
    r.add("Yeti Brawler", sc().on_if(Conquer, excess(3), Eff::Token(Tok::Gold, N::C(2), To::Base, false)));
    r.add("Trapping Grounds", sc().on_if(ConquerHere, excess(3), token(Tok::Bird, 1, To::Base)));
    r.add("Vi, Piltover Enforcer", sc().on(YouConquer, custom(vi_legend)));
    // movement
    r.add("Stealthy Pursuer", sc().on(FriendlyMoves, custom(pursuer)));
    r.add("Volibear, Imposing", sc().on_if(EnemyMoves, Cond::Custom(voli_imposing), draw(1)));
    // play locations
    r.add("Deadbloom Predator", sc().stat(Stat::ExtraPlayLocs(deadbloom_locs)));
    r.add("Dauntless Vanguard", sc().stat(Stat::ExtraPlayLocs(deadbloom_locs)));
    r.add("Arachnoid Horror", sc().stat(Stat::FriendlyPlayLocs(arachnoid_locs)));
    r.add("Miss Fortune, Buccaneer", sc().stat(Stat::PlayToOpenBf).stat(Stat::FriendlyPlayLocs(mf_locs)));
    r.add(
        "Perched Grimwyrm",
        sc().stat(Stat::ExtraPlayLocs(|g, pi, _| {
            (0..g.bfs.len()).filter(|&i| g.scored[pi].contains(&i) && g.bfs[i].ctrl == Some(pi)).map(Dest::Bf).collect()
        }))
        .stat(Stat::OnlyPlayTo(conquered_only)),
    );
    r.add(
        "Last Caress",
        sc().spell(custom(|g, c| {
            g.players[c.pi].caress = true;
            g.log(Some(c.pi), "Last Caress: your next unit can go to any battlefield and is buffed");
            Ok(())
        })),
    );
    r.add("Dragon Roost", sc());
    let _ = (is_mech, unit_here_of, after_attack);
}
