//! Vendetta, part 2: Body, Chaos, Order, legends, signature cards and battlefields (VEN-087 – VEN-166).

use super::h::{self, t};
use super::ven1::{empowered_f, has_dom, set_power};
use super::Reg;
use crate::cards::{def, CType, Cid, Dom};
use crate::game::*;
use crate::script::*;
use When::*;

const E: Cond = Cond::Empowered;
fn name_in_trash(g: &Game, c: &Ctx) -> i32 {
    let n = def(c.id).name;
    g.players[c.pi].trash.iter().filter(|x| def(x.id).name == n).count() as i32
}
fn wild_claw(g: &mut Game, c: &mut Ctx) -> R<()> {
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
        .filter(|x| matches!(def(x.id).ctype, CType::Unit | CType::Gear) && g.pay_plan(pi, &cost_of(g, x.id)).is_some())
        .map(|x| x.uid)
        .collect();
    if let Ans::Uid(Some(x)) =
        g.ask_card(pi, opts, true, "Wild Claw: you may banish a unit or gear and play it for 5 less", &top)?
    {
        if let Some(i) = top.iter().position(|y| y.uid == x) {
            let card = top.remove(i);
            let k = cost_of(g, card.id);
            if let Some(plan) = g.pay_plan(pi, &k) {
                g.apply_pay(pi, &plan);
            }
            let can_emp = def(card.id).kw.empower.is_some();
            h::play_free(g, pi, card)?;
            if can_emp && (g.unit(x).is_some() || g.gear(x).is_some()) {
                let yes = matches!(
                    g.ask(Req::YesNo { p: pi, prompt: "Wild Claw: empower it?".into(), card: Some(c.id), ai: true })?,
                    Ans::Bool(true)
                );
                if yes {
                    let mut cc = c.clone();
                    cc.prev = vec![x];
                    g.run_eff(&Eff::Empower(O::Prev), &mut cc)?;
                }
            }
        }
    }
    g.players[pi].deck.extend(top);
    Ok(())
}
fn duel(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mut keep = vec![];
    for k in 0..2 {
        let p = (c.pi + k) % 2;
        let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == p).map(|u| u.uid).collect();
        if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p,
            options: opts,
            optional: false,
            prompt: "Cataclysmic Duel: choose a unit to keep".into(),
            ai: PickAi::Best,
        })? {
            keep.push(x);
        }
    }
    let mut cc = c.clone();
    cc.prev = g.units().iter().map(|u| u.uid).filter(|x| !keep.contains(x)).collect();
    g.run_eff(&Eff::Kill(O::Prev), &mut cc)
}
fn corrupted(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mut done: Vec<u32> = vec![];
    loop {
        let l = g.loc_of(c.src);
        let opts: Vec<u32> = g
            .units()
            .iter()
            .filter(|u| g.foe(c.pi, u.ctrl) && !done.contains(&u.uid) && g.loc_of(u.uid) == l && g.might(u) <= 5)
            .map(|u| u.uid)
            .filter(|&u| g.can_choose(c.pi, u))
            .collect();
        if opts.is_empty() {
            break;
        }
        let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p: c.pi,
            options: opts,
            optional: true,
            prompt: "Corrupted Dragon: move an enemy unit (5 Might or less) to its base (skip when done)".into(),
            ai: PickAi::Theirs,
        })?
        else {
            break;
        };
        done.push(x);
        g.move_unit(x, Dest::Base);
    }
    Ok(())
}
fn renekton(g: &mut Game, c: &mut Ctx) -> R<()> {
    if let Some(u) = g.unit_mut(c.src) {
        u.temp += 1;
    }
    if g.unit(c.src).is_some_and(|u| g.might(u) >= 10) && !g.is_empowered(c.src) {
        set_power(g, c.src, true);
        g.log(Some(c.pi), "Renekton is empowered");
    }
    Ok(())
}
fn spiderling(g: &Game, me: u32, _: u32) -> i32 {
    let (Some(u), Some(l)) = (g.unit(me), g.loc_of(me)) else { return 0 };
    g.units()
        .iter()
        .filter(|v| v.uid != me && v.ctrl == u.ctrl && def(v.id).name == "Spiderling" && g.loc_of(v.uid) == Some(l))
        .count() as i32
}
fn gust_monk(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> = g.players.iter().flat_map(|p| p.trash.iter().map(|x| x.uid)).collect();
    let Ans::Uid(Some(x)) = g.ask_card(c.pi, opts, false, "Gust Monk: banish a card from a trash", &[])? else {
        return Ok(());
    };
    for p in 0..g.players.len() {
        if let Some(i) = g.players[p].trash.iter().position(|y| y.uid == x) {
            let card = g.players[p].trash.remove(i);
            g.players[p].banished.push(card);
        }
    }
    g.run_eff(&Eff::Give(O::Pick(unit()), K::Assault(2), Dur::Turn), c)
}
fn shadows_past(g: &mut Game, c: &mut Ctx) -> R<()> {
    for _ in 0..2 {
        let opts: Vec<u32> = g
            .players
            .iter()
            .flat_map(|p| p.trash.iter().filter(|x| def(x.id).ctype == CType::Unit).map(|x| x.uid))
            .collect();
        let Ans::Uid(Some(x)) =
            g.ask_card(c.pi, opts, true, "Shadows of the Past: return a unit from a trash to its owner's hand", &[])?
        else {
            break;
        };
        for p in 0..g.players.len() {
            if let Some(i) = g.players[p].trash.iter().position(|y| y.uid == x) {
                let card = g.players[p].trash.remove(i);
                g.players[p].hand.push(card);
            }
        }
    }
    Ok(())
}
fn wind_ghosts(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    if g.unit(x).is_some_and(|u| g.might(u) <= 3) {
        g.run_eff(&Eff::Banish(O::T(0)), c)
    } else {
        g.bounce(x);
        Ok(())
    }
}
fn discord(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mut budget = 5;
    let mut done: Vec<u32> = vec![];
    loop {
        let opts: Vec<u32> = g
            .units()
            .iter()
            .filter(|u| {
                g.foe(c.pi, u.ctrl) && !done.contains(&u.uid) && has_dom(g, u.uid, Dom::Order) && g.might(u) <= budget
            })
            .map(|u| u.uid)
            .filter(|&u| g.can_choose(c.pi, u))
            .collect();
        if opts.is_empty() {
            break;
        }
        let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p: c.pi,
            options: opts,
            optional: true,
            prompt: format!("Decree of Discord: return an enemy Order unit ({budget} Might left)"),
            ai: PickAi::Theirs,
        })?
        else {
            break;
        };
        done.push(x);
        budget -= g.unit(x).map(|u| g.might(u)).unwrap_or(0);
        g.bounce(x);
    }
    Ok(())
}
fn relic(g: &mut Game, c: &mut Ctx) -> R<()> {
    if g.players[c.pi].deck.is_empty() {
        return Ok(());
    }
    let card = g.players[c.pi].deck.remove(0);
    let d = def(card.id);
    g.log(Some(c.pi), format!("Forgotten Relic burns {}", d.name));
    g.players[c.pi].trash.push(card);
    if d.ctype == CType::Unit && d.might > 0 {
        g.run_eff(&Eff::Might(O::Pick(unit().friendly()), N::C(d.might), Dur::Turn), c)?;
    }
    Ok(())
}
fn zed_swap(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> =
        g.units().iter().filter(|u| u.ctrl == c.pi && def(u.id).name == "Shadow Clone").map(|u| u.uid).collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Zed: swap with which Shadow Clone?".into(),
        ai: PickAi::Best,
    })? {
        h::swap_places(g, c.src, x);
    }
    Ok(())
}
fn one_other_at_bf(g: &Game, c: &Ctx) -> bool {
    let Some(l @ Loc::Bf(_)) = g.loc_of(c.src) else { return false };
    g.units().iter().filter(|u| u.ctrl == c.pi && u.uid != c.src && g.loc_of(u.uid) == Some(l)).count() == 1
}
fn aurok(g: &Game, u: u32, src: u32) -> i32 {
    let (Some(x), Some(me)) = (g.unit(u), g.unit(src)) else { return 0 };
    if x.ctrl == me.ctrl && me.empowered && x.empowered {
        2
    } else {
        0
    }
}
fn kennen_stun(g: &mut Game, c: &mut Ctx) -> R<()> {
    if h::pay_opt(g, c, 2, 0, 0, "pay 2 to stun a unit")? {
        g.run_eff(&Eff::Stun(O::Pick(unit().harm())), c)?;
    }
    Ok(())
}
fn kennen_might(g: &Game, me: u32, _: u32) -> i32 {
    let (Some(u), Some(l)) = (g.unit(me), g.loc_of(me)) else { return 0 };
    if g.units().iter().any(|v| g.foe(u.ctrl, v.ctrl) && v.stunned && g.loc_of(v.uid) == Some(l)) {
        2
    } else {
        0
    }
}
fn ambessa_kill(g: &mut Game, c: &mut Ctx) -> R<()> {
    let me = g.unit(c.src).map(|u| g.might(u)).unwrap_or(0);
    let l = g.loc_of(c.src);
    let opts: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| g.foe(c.pi, u.ctrl) && g.loc_of(u.uid) == l && g.might(u) < me)
        .map(|u| u.uid)
        .collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Ambessa: kill a weaker enemy unit here".into(),
        ai: PickAi::Theirs,
    })? {
        let mut cc = c.clone();
        cc.prev = vec![x];
        g.run_eff(&Eff::Kill(O::Prev), &mut cc)?;
    }
    Ok(())
}
fn akali_legend(g: &mut Game, c: &mut Ctx) -> R<()> {
    if g.active != c.pi {
        return Ok(());
    }
    let Some(bi) = g.showdown.as_ref().map(|s| s.bf) else { return Ok(()) };
    let opts: Vec<u32> = g.bfs[bi].units.iter().filter(|u| u.ctrl == c.pi).map(|u| u.uid).collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Akali: move which unit to base?".into(),
        ai: PickAi::Worst,
    })? {
        g.move_unit(x, Dest::Base);
        if g.players[c.pi].legend.empowered {
            g.set_exhausted(x, false);
        }
    }
    Ok(())
}
fn shuriken(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.run_eff(&dmg(O::MayPick(unit().enemy().at_bf()), 2), c)?;
    g.run_eff(&Eff::Move(O::Pick(unit().friendly()), To::ChooseLoc), c)
}
fn shadow_dash(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let opts: Vec<Dest> = (0..g.bfs.len())
        .filter(|&i| g.bfs[i].units.iter().any(|u| u.ctrl == c.pi) && g.loc_of(x) != Some(Loc::Bf(i)))
        .map(Dest::Bf)
        .collect();
    if opts.is_empty() {
        return Ok(());
    }
    let Dest::Bf(bi) = g.pick_loc(c.pi, opts, "Shadow Dash: move it to which battlefield?")? else { return Ok(()) };
    g.move_unit(x, Dest::Bf(bi));
    let mine: Vec<u32> = g.bfs[bi].units.iter().filter(|u| u.ctrl == c.pi).map(|u| u.uid).collect();
    if mine.len() == 2 {
        for m in mine {
            if let Some(u) = g.unit_mut(m) {
                u.temp += 1;
            }
        }
    }
    Ok(())
}
fn gate(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mut left = 4;
    while left > 0 {
        let mut opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi && u.exhausted).map(|u| u.uid).collect();
        opts.extend(g.players[c.pi].gear.iter().filter(|x| x.exhausted).map(|x| x.uid));
        let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p: c.pi,
            options: opts,
            optional: true,
            prompt: format!("Acceleration Gate: ready a unit or gear ({left} left; skip to ready runes)"),
            ai: PickAi::Best,
        })?
        else {
            break;
        };
        g.set_exhausted(x, false);
        left -= 1;
    }
    g.run_eff(&Eff::ReadyRunes(N::C(left)), c)
}
fn rebuttal(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    if h::pay_opt(g, c, 0, 0, 1, "pay 1 Power to take control of the spell (otherwise it's countered)")? {
        if let Some(it) = g.chain.iter_mut().find(|i| i.id == x) {
            it.pi = c.pi;
        }
        Ok(())
    } else {
        g.run_eff(&Eff::Counter(O::T(0)), c)
    }
}
fn spell_max4(g: &Game, _: &Ctx, x: u32) -> bool {
    g.chain
        .iter()
        .find(|i| i.id == x)
        .is_some_and(|i| matches!(&i.kind, ChainKind::Spell { card, .. } if def(card.id).energy <= 4))
}
fn public_exec(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let m = g.unit(x).map(|u| g.might(u)).unwrap_or(0);
    let opts: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| g.foe(c.pi, u.ctrl) && g.might(u) < m)
        .map(|u| u.uid)
        .filter(|&u| g.can_choose(c.pi, u))
        .collect();
    if let Ans::Uid(Some(e)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Public Execution: kill a weaker enemy unit".into(),
        ai: PickAi::Theirs,
    })? {
        let mut cc = c.clone();
        cc.prev = vec![e];
        g.run_eff(&Eff::Kill(O::Prev), &mut cc)?;
    }
    Ok(())
}
fn temple(g: &Game, u: u32, src: u32) -> i32 {
    let Some(bi) = g.bfs.iter().position(|b| b.uid == src) else { return 0 };
    match g.unit(u) {
        Some(x) if g.loc_of(u) == Some(Loc::Bf(bi)) && g.tank(x) => 1,
        _ => 0,
    }
}
fn threshold(g: &mut Game, _c: &mut Ctx) -> R<()> {
    for p in 0..g.players.len() {
        g.players[p].pool_e += 1;
    }
    g.log(None, "Threshold of the Gray: each player adds 1 Energy");
    Ok(())
}

pub fn add(r: &mut Reg) {
    r.add(
        "Hextech Disc",
        sc().act_full(
            act(
                "Disempower: play a Mech",
                cost().e(1).t(),
                seq(vec![
                    custom(|g, c| {
                        set_power(g, c.src, false);
                        Ok(())
                    }),
                    token(Tok::Mech, 1, To::Base),
                ]),
            )
            .when(E),
        ),
    );
    r.add(
        "Jayce, Hammer in Hand",
        sc().on(
            Readied,
            Eff::Choose(vec![
                ("Assault 2", Eff::Give(O::Me, K::Assault(2), Dur::Turn)),
                ("Deflect 2", Eff::Give(O::Me, K::Deflect(2), Dur::Turn)),
                ("Ganking", Eff::Give(O::Me, K::Ganking, Dur::Turn)),
            ]),
        ),
    );
    r.add("Wild Claw", sc().spell(custom(wild_claw)));
    r.add("Cataclysmic Duel", sc().spell(custom(duel)));
    r.add(
        "Corrupted Dragon",
        sc().on_if(Play, Cond::Custom(|g, c| g.players[c.pi].points < g.victory() - 3), Eff::Ready(O::Me))
            .on(Attack, custom(corrupted)),
    );
    r.add(
        "Renekton, Brute",
        sc().act("+1 Might", cost().e(1), custom(renekton))
            .stat(Stat::Grant(K::Deflect(1), E))
            .stat(Stat::Grant(K::Ganking, E)),
    );
    r.add("Kinkou Lifeblade", sc().stat(Stat::Might(1, E)).stat(Stat::Grant(K::Ganking, E)));
    r.add(
        "Mask Mother",
        sc().on(
            Discarded,
            custom(|g, c| {
                if h::pay_opt(g, c, 1, 0, 0, "pay 1 to give a friendly unit +2")? {
                    g.run_eff(&might(O::Pick(unit().friendly()), 2), c)?;
                }
                Ok(())
            }),
        ),
    );
    r.add("Shadowblade Lurker", sc().stat(Stat::CostLess(N::Custom(|g, c| 2 * name_in_trash(g, c)))));
    r.add("Spiderling", sc().stat(Stat::MightFn(spiderling)));
    r.add(
        "Gust Monk",
        sc().mods(PlayMods { extra_energy: 1, ..Default::default() }).on_if(Play, Cond::Paid, custom(gust_monk)),
    );
    r.add("Shadows of the Past", sc().spell(custom(shadows_past)));
    r.add(
        "Twilight Step",
        sc().target(tg(unit().max(3), "Move a unit with 3 Might or less", false))
            .spell(Eff::Move(O::T(0), To::ChooseLoc)),
    );
    r.add(
        "Wind and Ghosts",
        sc().target(tg(unit().at_bf(), "Choose a unit at a battlefield", true))
            .spell(custom(wind_ghosts))
            .ai(AiKind::Bounce),
    );
    r.add("Decree of Discord", sc().spell(custom(discord)).ai(AiKind::Bounce));
    r.add("Forgotten Relic", sc().on(Play, custom(relic)).on(Begin, custom(relic)));
    r.add("Mel, Defiant Soul", sc().on(Empowered, Eff::Banish(O::Pick(unit().enemy().at_bf().max(3)))));
    r.add(
        "Minah Swiftfoot",
        sc().on(
            MoveToBf,
            Eff::Choose(vec![
                ("Each player discards 1", seq(vec![discard(1), Eff::Discard(P::Opp, N::C(1))])),
                ("Each player draws 1", Eff::Draw(P::Each, N::C(1))),
            ]),
        ),
    );
    r.add(
        "Zed, Without a Sound",
        sc().on(Conquer, token(Tok::ShadowClone, 1, To::Base)).act_full(
            act("Swap with a Shadow Clone", cost().e(1).p(1), custom(zed_swap)).action().when(Cond::Exists(
                unit().friendly().when(|g, _, x| g.unit(x).is_some_and(|u| def(u.id).name == "Shadow Clone")),
            )),
        ),
    );
    r.add(
        "Dragon Form",
        sc().target(tg(unit(), "Its base Might becomes 5", false)).spell(custom(|g, c| {
            if let Some(x) = t(c, 0) {
                if let Some(u) = g.unit_mut(x) {
                    u.set_might = Some(5);
                }
            }
            Ok(())
        })),
    );
    r.add("Disciple of Shen", sc().stat(Stat::Grant(K::Shield(3), Cond::Custom(one_other_at_bf))));
    r.add("Horns of the Dragon", sc());
    r.add(
        "Masa, Crashing Thunder",
        sc().mods(PlayMods { extra_power: 1, ..Default::default() }).on_if(
            Play,
            Cond::Paid,
            Eff::Stun(O::Pick(unit().enemy().at_bf())),
        ),
    );
    r.add("Reluctant Leader", sc().on(YouPlayUnit, might(O::Me, 2)));
    r.add("Solari Sunhawk", sc().stat(Stat::Might(1, E)).stat(Stat::Grant(K::Deflect(2), E)));
    r.add("Soulspinner", sc());
    r.add("Escaped Grayback", sc().stat(Stat::Might(2, E)));
    r.add(
        "Hungry Wolf",
        sc().act_full(
            act("Ready me, +1 Might", cost().p(1), seq(vec![Eff::Ready(O::Me), might(O::Me, 1)]))
                .once()
                .when(Cond::Custom(|g, c| g.players[c.pi].enemy_chosen > 0)),
        ),
    );
    r.add(
        "Ki Barrier",
        sc().target(tg(unit(), "Prevent the next damage to a unit", false)).spell(custom(|g, c| {
            if let Some(x) = t(c, 0) {
                g.players[c.pi].ward.push((x, 7));
            }
            Ok(())
        })),
    );
    r.add(
        "Lacerate",
        sc().target(tg(unit(), "Choose a unit", true))
            .spell(custom(|g, c| {
                if let Some(x) = t(c, 0) {
                    if g.is_empowered(x) {
                        set_power(g, x, false);
                    }
                    if g.unit(x).is_some_and(|u| g.might(u) <= 3) {
                        g.run_eff(&Eff::Kill(O::T(0)), c)?;
                    }
                }
                Ok(())
            }))
            .ai(AiKind::Kill),
    );
    r.add("Sacred Protector", sc().stat(Stat::NoCombatDamageUnless(Cond::Custom(one_other_at_bf))));
    r.add("Aurok General", sc().stat(Stat::AuraFn(aurok)));
    r.add(
        "Decree of Unity",
        sc().target(tg(
            unit_or_gear().enemy().when(|g, _, x| has_dom(g, x, Dom::Chaos)),
            "Kill an enemy Chaos unit or gear",
            true,
        ))
        .spell(Eff::Kill(O::T(0)))
        .ai(AiKind::Kill),
    );
    r.add(
        "Kennen, Keeper of Balance",
        sc().on(Play, custom(kennen_stun)).on(Attack, custom(kennen_stun)).stat(Stat::MightFn(kennen_might)),
    );
    r.add(
        "Ambessa, Respected and Feared",
        sc().stat(Stat::Grant(K::Assault(2), E)).on_if(Attack, E, custom(ambessa_kill)),
    );
    r.add(
        "Shen, Leader of the Kinkou Order",
        sc().on_if(
            Hold,
            Cond::Custom(|g, c| {
                let l = g.loc_of(c.src);
                g.units().iter().filter(|u| u.ctrl == c.pi && u.uid != c.src && g.loc_of(u.uid) == l).count() == 1
            }),
            Eff::Score(N::C(1)),
        ),
    );
    r.add(
        "Akali, Rogue Assassin",
        sc().act_full(
            act("Move a unit in a showdown to base", cost().t(), custom(akali_legend))
                .action()
                .when(Cond::Custom(|g, c| g.active == c.pi && g.showdown.is_some())),
        ),
    );
    r.add("Shuriken Flip", sc().spell(custom(shuriken)).ai(AiKind::Dmg(2)));
    r.add(
        "Death Mark",
        sc().spell(seq(vec![Eff::Burn(P::You, N::C(3)), token(Tok::ShadowClone, 1, To::Base)])).ai(AiKind::Token),
    );
    r.add(
        "Shen, Eye of Twilight",
        sc().act_full(
            act("Give a friendly unit Tank", cost().t(), Eff::Give(O::T(0), K::Tank, Dur::Turn)).action().target(tg(
                unit().friendly(),
                "Give which unit Tank?",
                false,
            )),
        ),
    );
    r.add("Shadow Dash", sc().target(tg(unit().enemy(), "Move an enemy unit", true)).spell(custom(shadow_dash)));
    r.add("Acceleration Gate", sc().spell(custom(gate)));
    r.add(
        "Rebuttal",
        sc().target(tg(spell().when(spell_max4), "Choose a spell costing 4 or less", true))
            .spell(custom(rebuttal))
            .ai(AiKind::Counter),
    );
    r.add(
        "Public Execution",
        sc().target(tg(unit().friendly(), "Choose a friendly unit", false)).spell(custom(public_exec)).ai(AiKind::Kill),
    );
    r.add("Heisho, Shell of the World", sc());
    r.add("Kinkou Temple", sc().stat(Stat::AuraFn(temple)));
    r.add(
        "Protective Sands",
        sc().on_if(
            ConquerHere,
            Cond::Custom(|g, c| g.players[c.pi].runes.len() <= 4),
            custom(|g, c| {
                if h::pay_opt(g, c, 1, 0, 0, "pay 1 to draw 1")? {
                    g.draw(c.pi, 1);
                }
                Ok(())
            }),
        ),
    );
    r.add("Threshold of the Gray", sc().on(AttackHere, custom(threshold)));
    let _ = (empowered_f, Cid(0));
}
