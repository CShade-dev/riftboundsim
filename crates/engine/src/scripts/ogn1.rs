//! Origins, part 1: Fury and Calm (OGN-005 – OGN-099 not already scripted).

use super::h::{self, t};
use super::Reg;
use crate::cards::{def, CType};
use crate::game::*;
use crate::script::*;
use When::*;

fn lethal(g: &Game, x: u32) -> bool {
    g.unit(x).is_none_or(|u| u.damage >= g.might(u).max(1))
}
fn disintegrate(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    g.run_eff(&dmg(O::T(0), 3), c)?;
    if lethal(g, x) {
        g.draw(c.pi, 1);
    }
    Ok(())
}
fn sun_disc(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.players[c.pi].next_unit_ready = true;
    g.log(Some(c.pi), "Sun Disc: the next unit played this turn enters ready");
    Ok(())
}
fn thermo(g: &mut Game, c: &mut Ctx) -> R<()> {
    let all: Vec<u32> = g.players.iter().flat_map(|p| p.gear.iter().map(|x| x.uid)).collect();
    g.log(Some(c.pi), "Thermo Beam kills all gear");
    for x in all {
        g.kill_gear(x);
    }
    Ok(())
}
fn blind_fury(g: &mut Game, c: &mut Ctx) -> R<()> {
    // each opponent reveals their top card; choose one, the rest are recycled (they stay at the bottom)
    let os: Vec<usize> = g.opps(c.pi).into_iter().filter(|&o| !g.players[o].deck.is_empty()).collect();
    if os.is_empty() {
        return Ok(());
    }
    let tops: Vec<Card> = os.iter().map(|&o| g.players[o].deck[0].clone()).collect();
    let k = if os.len() == 1 {
        0
    } else {
        match g.ask(Req::Mode {
            p: c.pi,
            options: tops
                .iter()
                .zip(&os)
                .map(|(t, &o)| format!("{} ({})", def(t.id).name, g.players[o].name))
                .collect(),
            prompt: "Blind Fury: choose a card to banish and play".into(),
        })? {
            Ans::Mode(k) => k.min(os.len() - 1),
            _ => 0,
        }
    };
    for (j, &oo) in os.iter().enumerate() {
        if j != k {
            let x = g.players[oo].deck.remove(0);
            g.players[oo].deck.push(x);
        }
    }
    let o = os[k];
    let card = g.players[o].deck.remove(0);
    g.log(Some(c.pi), format!("Blind Fury reveals and banishes {}", def(card.id).name));
    match def(card.id).ctype {
        CType::Unit | CType::Gear | CType::Spell => h::play_free(g, c.pi, card),
        _ => {
            g.players[o].deck.push(card);
            Ok(())
        }
    }
}
fn brynhir(g: &mut Game, c: &mut Ctx) -> R<()> {
    for o in g.opps(c.pi) {
        g.players[o].locked = true;
    }
    g.log(Some(c.pi), "Brynhir Thundersong: the opponent can't play cards this turn");
    Ok(())
}
fn tome(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.players[c.pi].next_bonus += 1;
    Ok(())
}
fn firebrand(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.players[c.pi].next_spell_less = g.players[c.pi].next_spell_less.max(5);
    g.log(Some(c.pi), "Raging Firebrand: the next spell costs 5 less");
    Ok(())
}
fn shakedown(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let Some(o) = g.unit(x).map(|u| u.ctrl) else { return Ok(()) };
    let dies = g.unit(x).is_some_and(|u| g.might(u) - u.damage <= 6);
    let yes = matches!(
        g.ask(Req::YesNo {
            p: o,
            prompt: format!("Shakedown: let your opponent draw 2 to spare {}?", g.name_of(x)),
            card: Some(c.id),
            ai: dies
        })?,
        Ans::Bool(true)
    );
    if yes {
        g.draw(c.pi, 2);
        g.log(Some(o), "Shakedown: they draw 2 instead");
        Ok(())
    } else {
        g.run_eff(&dmg(O::T(0), 6), c)
    }
}
fn opp_controls_bf(g: &Game, c: &Ctx) -> bool {
    g.bfs.iter().any(|b| b.ctrl.is_some_and(|o| g.foe(c.pi, o)))
}
fn vayne_back(g: &mut Game, c: &mut Ctx) -> R<()> {
    if h::pay_opt(g, c, 1, 0, 0, "pay 1 to return Vayne to your hand")? {
        g.bounce(c.src);
    }
    Ok(())
}
fn kadregrin(g: &mut Game, c: &mut Ctx) -> R<()> {
    let n = g.units().iter().filter(|u| u.ctrl == c.pi && g.mighty(u)).count();
    g.draw(c.pi, n);
    Ok(())
}
fn volibear_split(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(l) = g.loc_of(c.src) else { return Ok(()) };
    let mut hits: Vec<u32> = vec![];
    for k in 0..5 {
        let opts: Vec<u32> =
            g.units().iter().filter(|u| g.foe(c.pi, u.ctrl) && g.loc_of(u.uid) == Some(l)).map(|u| u.uid).collect();
        if opts.is_empty() {
            break;
        }
        let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p: c.pi,
            options: opts,
            optional: false,
            prompt: format!("Volibear: assign damage {} of 5", k + 1),
            ai: PickAi::Theirs,
        })?
        else {
            break;
        };
        hits.push(x);
    }
    let mut seen: Vec<u32> = vec![];
    for &x in &hits {
        if !seen.contains(&x) {
            seen.push(x);
            let n = hits.iter().filter(|&&y| y == x).count() as i32;
            let n = n + g.bonus_dmg(x);
            g.log(Some(c.pi), format!("Volibear deals {n} to {}", g.name_of(x)));
            g.deal_damage(x, n);
        }
    }
    Ok(())
}
fn near_win(g: &Game, c: &Ctx) -> bool {
    g.opps(c.pi).iter().any(|&o| g.players[o].points >= g.victory() - 3)
}
fn meditation(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi && !u.exhausted).map(|u| u.uid).collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Meditation: you may exhaust a friendly unit to draw 2 instead of 1".into(),
        ai: PickAi::Worst,
    })? {
        g.set_exhausted(x, true);
        g.draw(c.pi, 2);
    } else {
        g.draw(c.pi, 1);
    }
    Ok(())
}
fn stand_united(g: &mut Game, c: &mut Ctx) -> R<()> {
    if let Some(x) = t(c, 0) {
        g.buff_unit(c.pi, x);
    }
    let b: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi && u.buff).map(|u| u.uid).collect();
    for x in b {
        if let Some(u) = g.unit_mut(x) {
            u.temp += 1;
        }
    }
    Ok(())
}
fn alone_in_combat(g: &Game, c: &Ctx) -> bool {
    let Some(u) = g.unit(c.src) else { return false };
    if g.role_of(u, None).is_none() {
        return false;
    }
    let l = g.loc_of(c.src);
    g.units().iter().filter(|v| v.ctrl == u.ctrl && g.loc_of(v.uid) == l).count() == 1
}
fn adaptatron(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> = g.players.iter().flat_map(|p| p.gear.iter().map(|x| x.uid)).collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Adaptatron: you may kill a gear to buff me".into(),
        ai: PickAi::Theirs,
    })? {
        g.kill_gear(x);
        g.buff_unit(c.pi, c.src);
    }
    Ok(())
}
fn has_poro(g: &Game, c: &Ctx) -> bool {
    g.units().iter().any(|u| u.ctrl == c.pi && u.uid != c.src && def(u.id).has_tag("Poro"))
}
fn reinforce(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let n = g.players[pi].deck.len().min(5);
    let mut top: Vec<Card> = g.players[pi].deck.drain(..n).collect();
    let cost_of = |g: &Game, id| {
        let mut k = g.base_cost(pi, id, false, false);
        k.energy = (k.energy - 5).max(0);
        k
    };
    let opts: Vec<u32> = top
        .iter()
        .filter(|x| def(x.id).ctype == CType::Unit && g.pay_plan(pi, &cost_of(g, x.id)).is_some())
        .map(|x| x.uid)
        .collect();
    if let Ans::Uid(Some(x)) =
        g.ask_card(pi, opts, true, "Reinforce: you may banish a unit and play it for 5 less", &top)?
    {
        if let Some(i) = top.iter().position(|y| y.uid == x) {
            let card = top.remove(i);
            let k = cost_of(g, card.id);
            if let Some(plan) = g.pay_plan(pi, &k) {
                g.apply_pay(pi, &plan);
            }
            h::play_free(g, pi, card)?;
        }
    }
    g.players[pi].deck.extend(top);
    Ok(())
}
fn buffed_no_deflect(g: &Game, c: &Ctx, x: u32) -> bool {
    g.unit(x).is_some_and(|u| u.ctrl == c.pi && u.buff && def(u.id).kw.deflect == 0)
}
fn buffed(g: &Game, c: &Ctx) -> bool {
    g.unit(c.src).is_some_and(|u| u.buff)
}
fn last_stand(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let m = g.unit(x).map(|u| g.might(u).max(0)).unwrap_or(0);
    if let Some(u) = g.unit_mut(x) {
        u.temp += m;
        u.temporary = true;
    }
    g.log(Some(c.pi), format!("Last Stand doubles {}'s Might and gives it Temporary", g.name_of(x)));
    Ok(())
}
fn party(g: &mut Game, c: &mut Ctx) -> R<()> {
    // each other player chooses; you and they each get what they chose
    let others: Vec<usize> = {
        let n = g.players.len();
        (1..n).map(|k| (c.pi + k) % n).filter(|&p| !g.out[p]).collect()
    };
    let mut picks = vec![];
    for &o in &others {
        let Ans::Mode(i) = g.ask(Req::Mode {
            p: o,
            options: vec!["Cards: you each draw 1".into(), "Runes: you each channel 1 rune exhausted".into()],
            prompt: "Party Favors: choose Cards or Runes".into(),
        })?
        else {
            continue;
        };
        picks.push((o, i));
    }
    for (o, i) in picks {
        for p in [c.pi, o] {
            if i == 0 {
                g.draw(p, 1);
            } else {
                let mut cc = c.clone();
                cc.pi = p;
                g.run_eff(&Eff::Channel(N::C(1), true), &mut cc)?;
            }
        }
    }
    Ok(())
}
fn leona_aura(g: &Game, u: u32, src: u32) -> i32 {
    let (Some(x), Some(me)) = (g.unit(u), g.unit(src)) else { return 0 };
    if !x.stunned || x.ctrl == me.ctrl || g.loc_of(u) != g.loc_of(src) {
        return 0;
    }
    let base = def(x.id).might + x.perm + x.temp + x.buff as i32;
    -(8.min(base - 1).max(0))
}

pub fn add(r: &mut Reg) {
    r.add(
        "Disintegrate",
        sc().target(tg(unit().at_bf(), "Deal 3 to a unit at a battlefield", true))
            .spell(custom(disintegrate))
            .ai(AiKind::Dmg(3)),
    );
    r.add("Legion Rearguard", sc());
    r.add("Captain Farron", sc().stat(Stat::AuraKw(unit().friendly().other().here(), K::Assault(1))));
    r.add("Dangerous Duo", sc().on_if(Play, Cond::Legion, might(O::Pick(unit()), 2)));
    r.add(
        "Iron Ballista",
        sc().on(Play, Eff::Exhaust(O::Me)).act_full(
            act("Deal 2 to a unit at a battlefield", cost().t(), dmg(O::T(0), 2)).target(tg(
                unit().at_bf(),
                "Deal 2 to which unit?",
                true,
            )),
        ),
    );
    r.add("Noxus Saboteur", sc());
    r.add("Scrapyard Champion", sc().on_if(Play, Cond::Legion, seq(vec![discard(2), draw(2)])));
    r.add(
        "Sun Disc",
        sc().act_full(
            act("The next unit you play enters ready", cost().t(), custom(sun_disc))
                .when(Cond::Custom(|g, c| g.players[c.pi].played >= 1)),
        ),
    );
    r.add("Thermo Beam", sc().spell(custom(thermo)));
    r.add("Blind Fury", sc().spell(custom(blind_fury)));
    r.add("Brynhir Thundersong", sc().on(Play, custom(brynhir)));
    r.add(
        "Darius, Trifarian",
        sc().on_if(
            YouPlayAny,
            Cond::Custom(|g, c| g.players[c.pi].played == 2),
            seq(vec![might(O::Me, 2), Eff::Ready(O::Me)]),
        ),
    );
    r.add("Draven, Showboat", sc().stat(Stat::MightFn(|g, me, _| g.unit(me).map_or(0, |u| g.players[u.ctrl].points))));
    r.add("Raging Firebrand", sc().on(Play, custom(firebrand)));
    r.add("Ravenborn Tome", sc().act("Next spell deals 1 bonus damage", cost().t(), custom(tome)));
    r.add(
        "Shakedown",
        sc().target(tg(unit().enemy(), "Choose an enemy unit", true)).spell(custom(shakedown)).ai(AiKind::Dmg(6)),
    );
    r.add(
        "Vayne, Hunter",
        sc().on_if(Play, Cond::Custom(opp_controls_bf), Eff::Ready(O::Me)).on(Conquer, custom(vayne_back)),
    );
    r.add("Kadregrin the Infernal", sc().on(Play, custom(kadregrin)));
    r.add(
        "Seal of Rage",
        sc().act_full(
            act(
                "Add 1 Fury Power",
                cost().t(),
                custom(|g, c| {
                    g.players[c.pi].pool_dom.push(crate::cards::Dom::Fury);
                    Ok(())
                }),
            )
            .mana(),
        ),
    );
    r.add("Volibear, Furious", sc().on(Attack, custom(volibear_split)));
    r.add(
        "Find Your Center",
        sc().stat(Stat::CostLess(N::Custom(|g, c| if near_win(g, c) { 2 } else { 0 })))
            .spell(seq(vec![draw(1), Eff::Channel(N::C(1), true)]))
            .ai(AiKind::Draw),
    );
    r.add("Meditation", sc().spell(custom(meditation)).ai(AiKind::Draw));
    r.add("Playful Phantom", sc());
    r.add("Rune Prison", sc().target(tg(unit(), "Stun a unit", true)).spell(Eff::Stun(O::T(0))).ai(AiKind::Stun));
    r.add("Solari Shieldbearer", sc().on(Play, Eff::Stun(O::Pick(unit().harm()))));
    r.add("Stalwart Poro", sc());
    r.add(
        "Stand United",
        sc().target(tg(unit().friendly(), "Buff a friendly unit", false))
            .spell(custom(stand_united))
            .ai(AiKind::PumpAll),
    );
    r.add("Sunlit Guardian", sc());
    r.add("Wielder of Water", sc().stat(Stat::Might(2, Cond::Custom(alone_in_combat))));
    r.add("Adaptatron", sc().on(Conquer, custom(adaptatron)));
    r.add(
        "Block",
        sc().target(tg(unit().friendly(), "Give a unit Shield 3 and Tank", false))
            .spell(seq(vec![Eff::Give(O::T(0), K::Shield(3), Dur::Turn), Eff::Give(O::T(0), K::Tank, Dur::Turn)]))
            .ai(AiKind::Pump(3)),
    );
    r.add("Eclipse Herald", sc().on(YouStunEnemy, seq(vec![Eff::Ready(O::Me), might(O::Me, 1)])));
    r.add("Poro Herder", sc().on_if(Play, Cond::Custom(has_poro), seq(vec![Eff::Buff(O::Me), draw(1)])));
    r.add("Reinforce", sc().spell(custom(reinforce)));
    r.add(
        "Spirit's Refuge",
        sc().on(Play, Eff::Buff(O::Pick(unit().friendly())))
            .stat(Stat::AuraKw(unit().when(buffed_no_deflect), K::Deflect(1))),
    );
    r.add(
        "Wind Wall",
        sc().target(tg(spell(), "Counter a spell", true)).spell(Eff::Counter(O::T(0))).ai(AiKind::Counter),
    );
    r.add("Wizened Elder", sc().stat(Stat::Might(1, Cond::Custom(buffed))));
    r.add("Ahri, Alluring", sc().on(Hold, Eff::Score(N::C(1))));
    r.add(
        "Caitlyn, Patrolling",
        sc().stat(Stat::Grant(K::Backline, Cond::Custom(|_, _| true))).act_full(
            act("Deal my Might to a unit at a battlefield", cost().t(), Eff::Dmg(O::T(0), N::Might(O::Me)))
                .when(Cond::AtBf)
                .target(tg(unit().at_bf(), "Deal damage to which unit?", true)),
        ),
    );
    r.add(
        "Last Stand",
        sc().target(tg(unit().friendly(), "Double a friendly unit's Might", false))
            .spell(custom(last_stand))
            .ai(AiKind::Pump(4)),
    );
    r.add("Party Favors", sc().spell(custom(party)).ai(AiKind::Draw));
    r.add("Sona, Harmonious", sc().on_if(EndTurn, Cond::AtBf, Eff::ReadyRunes(N::C(4))));
    r.add("Taric, Protector", sc().stat(Stat::AuraKw(unit().friendly().other().here(), K::Shield(1))));
    r.add("Tasty Faefolk", sc().on(Die, seq(vec![Eff::Channel(N::C(2), true), draw(1)])));
    r.add("Yasuo, Remorseful", sc().on(Attack, Eff::Dmg(O::Pick(unit().enemy().here()), N::Might(O::Me))));
    r.add("Zhonya's Hourglass", sc());
    r.add("Lee Sin, Ascetic", sc().act("Buff me", cost().t(), Eff::Buff(O::Me)));
    r.add("Leona, Zealot", sc().on_if(Play, Cond::Custom(near_win), Eff::Ready(O::Me)).stat(Stat::AuraFn(leona_aura)));
    r.add("Whiteflame Protector", sc().on(Play, might(O::Pick(unit()), 8)));
    r.add(
        "Falling Comet",
        sc().target(tg(unit().at_bf(), "Deal 6 to a unit at a battlefield", true))
            .spell(dmg(O::T(0), 6))
            .ai(AiKind::Dmg(6)),
    );
    r.add("Mega-Mech", sc());
    r.add("Blastcone Fae", sc().on(Play, Eff::MinusMight(O::Pick(unit().harm()), N::C(2))));
    r.add("Energy Conduit", sc().act_full(act("Add 1 Energy", cost().t(), Eff::AddEnergy(N::C(1))).mana()));
    r.add("Garbage Grabber", sc().act("Draw 1", cost().recycle(3).e(1).t(), draw(1)));
}
