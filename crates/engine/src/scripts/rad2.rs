//! Radiance, part 2: Body, Chaos, Order, legends, signature cards and battlefields (RAD-071 – RAD-167).

use super::h::{self, t};
use super::rad1::bomb;
use super::Reg;
use crate::cards::{def, CType, Cid};
use crate::game::*;
use crate::script::*;
use When::*;

fn deploy_at_my_bf(g: &Game, c: &Ctx) -> bool {
    let Some(Loc::Bf(bi)) = g.loc_of(c.src) else { return false };
    g.players[c.pi].gear.iter().any(|e| e.at == Some(bi) && def(e.id).kw.deploy)
}
fn deploy_here_mine(g: &Game, c: &Ctx, x: u32) -> bool {
    let Some(bi) = g.gear(c.src).and_then(|e| e.at) else { return false };
    g.unit(x).is_some_and(|u| u.ctrl == c.pi && g.loc_of(x) == Some(Loc::Bf(bi)))
}
fn raving(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.peek_hooks(c.pi)?;
    if g.players[c.pi].deck.is_empty() {
        return Ok(());
    }
    let card = g.players[c.pi].deck.remove(0);
    g.log(Some(c.pi), format!("Raving Witness reveals {}", def(card.id).name));
    g.revealed(c.pi, std::slice::from_ref(&card));
    if def(card.id).ctype == CType::Unit && def(card.id).might >= 5 {
        g.players[c.pi].hand.push(card);
    } else {
        g.players[c.pi].deck.push(card);
    }
    Ok(())
}
fn tusker(g: &mut Game, c: &mut Ctx) -> R<()> {
    let s = g.unit(c.src).map(|u| g.shield(u)).unwrap_or(0);
    if s == 0 {
        return Ok(());
    }
    let opts: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| matches!(g.loc_of(u.uid), Some(Loc::Bf(_))))
        .map(|u| u.uid)
        .filter(|&u| g.can_choose(c.pi, u))
        .collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: format!("Armored Tusker: you may deal {s} to a unit at a battlefield"),
        ai: PickAi::Theirs,
    })? {
        let k = s + g.bonus_dmg(x);
        g.deal_damage(x, k);
    }
    Ok(())
}
fn roar(g: &mut Game, c: &mut Ctx) -> R<()> {
    let m = g.players[c.pi]
        .hand
        .iter()
        .filter(|x| def(x.id).ctype == CType::Unit)
        .map(|x| def(x.id).might)
        .chain(g.units().iter().filter(|u| u.ctrl == c.pi).map(|u| g.might(u)))
        .max()
        .unwrap_or(0);
    g.run_eff(&Eff::Dmg(O::Pick(unit().harm()), N::C(m)), c)
}
fn cataclysm(g: &mut Game, c: &mut Ctx) -> R<()> {
    for o in g.opps(c.pi) {
        g.players[o].locked = true;
    }
    let opts: Vec<Dest> = (0..g.bfs.len())
        .filter(|&i| g.bfs[i].units.iter().any(|u| g.foe(c.pi, u.ctrl)) && g.bf_open(c.pi, i))
        .map(Dest::Bf)
        .collect();
    if opts.is_empty() {
        return Ok(());
    }
    let us: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi && !u.no_move).map(|u| u.uid).collect();
    let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: us,
        optional: false,
        prompt: "Cataclysm: move a friendly unit".into(),
        ai: PickAi::Best,
    })?
    else {
        return Ok(());
    };
    let d = g.pick_loc(c.pi, opts, "Cataclysm: to which occupied enemy battlefield?")?;
    g.move_unit(x, d);
    Ok(())
}
fn portal(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(bi) = g.gear(c.src).and_then(|e| e.at) else { return Ok(()) };
    let opts: Vec<u32> = g.bfs[bi].units.iter().filter(|u| u.exhausted).map(|u| u.uid).collect();
    if opts.is_empty() || !h::pay_opt(g, c, 0, 1, 0, "pay 1 Power to ready a unit here")? {
        return Ok(());
    }
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Portable Portal: ready which unit?".into(),
        ai: PickAi::Mine,
    })? {
        g.set_exhausted(x, false);
    }
    Ok(())
}
fn shrine(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = c.it else { return Ok(()) };
    let m = g.unit(x).map(|u| g.might(u)).unwrap_or(0);
    if g.units().iter().any(|u| u.uid != x && g.might(u) >= m) || g.gear(c.src).is_none_or(|e| e.exhausted) {
        return Ok(());
    }
    g.set_exhausted(c.src, true);
    g.draw(c.pi, 1);
    Ok(())
}
fn explosimian(g: &mut Game, c: &mut Ctx) -> R<()> {
    let bi = h::pick_bf(g, c.pi, "Explosimian: play three Bombs to which battlefield?")?;
    for _ in 0..3 {
        g.token(c.pi, Cid::named("Bomb"), Dest::Bf(bi), false, false);
    }
    Ok(())
}
fn waters(g: &mut Game, c: &mut Ctx) -> R<()> {
    if g.active == c.pi && c.from_hidden {
        for _ in 0..3 {
            g.token(c.pi, Cid::named("Gold"), Dest::Base, true, false);
        }
    } else {
        g.token(c.pi, Cid::named("Gold"), Dest::Base, false, false);
    }
    Ok(())
}
fn demon_shade(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let open: Vec<Dest> =
        (0..g.bfs.len()).filter(|&i| g.bfs[i].ctrl.is_none() && g.bfs[i].units.is_empty()).map(Dest::Bf).collect();
    if open.is_empty() {
        let mut cc = c.clone();
        cc.prev = vec![x];
        return g.run_eff(&Eff::Give(O::Prev, K::Ganking, Dur::Turn), &mut cc);
    }
    let d = g.pick_loc(c.pi, open, "Demon Shade: move it to which open battlefield?")?;
    g.move_unit(x, d);
    Ok(())
}
fn facedown_here(g: &Game, c: &Ctx) -> bool {
    matches!(g.loc_of(c.src), Some(Loc::Bf(b)) if g.bfs[b].facedown.as_ref().is_some_and(|f| f.owner == c.pi))
}
fn bandit(g: &mut Game, c: &mut Ctx) -> R<()> {
    let tops: Vec<Option<i32>> =
        (0..g.players.len()).map(|p| g.players[p].deck.first().map(|x| def(x.id).energy)).collect();
    let Some(mine) = tops[c.pi] else { return Ok(()) };
    let low = tops.iter().flatten().min().copied().unwrap_or(mine);
    if mine == low {
        g.draw(c.pi, 1);
        g.log(Some(c.pi), "Mechanical Bandit: your card was the cheapest: draw it");
    }
    for p in 0..g.players.len() {
        if (p != c.pi || mine != low) && !g.players[p].deck.is_empty() {
            let card = g.players[p].deck.remove(0);
            g.players[p].deck.push(card);
        }
    }
    Ok(())
}
fn ziggs_defend(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> = g.players[c.pi].gear.iter().filter(|x| x.ctrl == c.pi).map(|x| x.uid).collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Ziggs: you may kill a friendly gear for +2 Might".into(),
        ai: PickAi::Worst,
    })? {
        g.kill_gear(x);
        if let Some(u) = g.unit_mut(c.src) {
            u.temp += 2;
        }
    }
    Ok(())
}
fn wyrm(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(Loc::Bf(bi)) = g.loc_of(c.src) else { return Ok(()) };
    let o = g.pick_opp(c.pi, "to move a unit to the Wyrm's battlefield")?;
    let opts: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| u.ctrl == o && g.loc_of(u.uid) != Some(Loc::Bf(bi)) && !u.no_move)
        .map(|u| u.uid)
        .collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: o,
        options: opts,
        optional: false,
        prompt: "Angler Wyrm: move one of your units to its battlefield".into(),
        ai: PickAi::Worst,
    })? {
        g.move_unit(x, Dest::Bf(bi));
    }
    Ok(())
}
fn transpose(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let m = g.unit(x).map(|u| g.might(u)).unwrap_or(0);
    g.bounce(x);
    let opts: Vec<u32> = g.players[c.pi]
        .hand
        .iter()
        .filter(|y| y.uid != x && def(y.id).ctype == CType::Unit && def(y.id).might < m)
        .map(|y| y.uid)
        .collect();
    if let Ans::Uid(Some(y)) = g.ask_card(
        c.pi,
        opts,
        true,
        format!("Transpositionist: you may play a unit with less than {m} Might for free"),
        &[],
    )? {
        if let Some(i) = g.players[c.pi].hand.iter().position(|z| z.uid == y) {
            let card = g.players[c.pi].hand.remove(i);
            h::play_free(g, c.pi, card)?;
        }
    }
    Ok(())
}
fn for_demacia(g: &mut Game, c: &mut Ctx) -> R<()> {
    let bi = h::pick_bf(g, c.pi, "For Demacia!: choose a battlefield")?;
    let mut cc = c.clone();
    cc.prev = g.bfs[bi].units.iter().filter(|u| u.ctrl == c.pi).map(|u| u.uid).collect();
    g.run_eff(&Eff::Give(O::Prev, K::Shield(2), Dur::Turn), &mut cc)
}
fn small_or_gear(g: &Game, _: &Ctx, x: u32) -> bool {
    g.gear(x).is_some() || g.unit(x).is_some_and(|u| g.might(u) <= 3)
}
fn outrider(g: &Game, c: &Ctx) -> bool {
    let Some(l @ Loc::Bf(bi)) = g.loc_of(c.src) else { return false };
    let units = g.units().iter().filter(|u| u.ctrl == c.pi && u.uid != c.src && g.loc_of(u.uid) == Some(l)).count();
    let gear = g.players[c.pi].gear.iter().filter(|e| e.at == Some(bi)).count();
    units + gear >= 2
}
fn jarvan_heir(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(Loc::Bf(bi)) = g.loc_of(c.src) else { return Ok(()) };
    let opts: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| u.ctrl == c.pi && g.loc_of(u.uid) != Some(Loc::Bf(bi)) && !u.no_move)
        .map(|u| u.uid)
        .collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Jarvan IV: you may move a unit here".into(),
        ai: PickAi::Best,
    })? {
        g.move_unit(x, Dest::Bf(bi));
    }
    Ok(())
}
fn morde(g: &mut Game, c: &mut Ctx) -> R<()> {
    if g.players[c.pi].hand.is_empty() {
        return Ok(());
    }
    let mut opts: Vec<u32> = g.units().iter().map(|u| u.uid).filter(|&u| u != c.src && g.can_choose(c.pi, u)).collect();
    opts.extend(g.players.iter().flat_map(|p| p.gear.iter().map(|x| x.uid)));
    let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Mordekaiser: you may discard 1 to kill a unit or gear".into(),
        ai: PickAi::Theirs,
    })?
    else {
        return Ok(());
    };
    g.run_eff(&discard(1), c)?;
    let mut cc = c.clone();
    cc.prev = vec![x];
    g.run_eff(&Eff::Kill(O::Prev), &mut cc)
}
fn seraphine_might(g: &Game, me: u32, _: u32) -> i32 {
    let Some(u) = g.unit(me) else { return 0 };
    g.units().iter().filter(|v| v.ctrl == u.ctrl && v.uid != me && v.exhausted).count() as i32
}
fn realm(g: &mut Game, c: &mut Ctx) -> R<()> {
    let (Some(e), Some(f)) = (t(c, 0), t(c, 1)) else { return Ok(()) };
    if let Some(u) = g.unit_mut(e) {
        u.temp -= 2;
    }
    if let Some(u) = g.unit_mut(f) {
        u.temp += 2;
    }
    h::fight(g, f, e);
    Ok(())
}
fn ntofo(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    g.run_eff(&Eff::Give(O::T(0), K::Shield(2), Dur::Turn), c)?;
    let s = g.unit(x).map(|u| g.shield(u)).unwrap_or(0);
    g.run_eff(&Eff::Dmg(O::Pick(unit().enemy()), N::C(s)), c)
}

pub fn add(r: &mut Reg) {
    r.add("Nazuman Ntofo", sc());
    r.add("Overloaded Traveler", sc().stat(Stat::Might(1, Cond::Custom(deploy_at_my_bf))));
    r.add("Raving Witness", sc().on(Move, custom(raving)));
    r.add("Sneaky Zeebles", sc().on(Conquer, Eff::AddPower(N::C(1))));
    r.add("Wrath of the Freljord", sc().stat(Stat::EnterReadySelf));
    r.add("Armored Tusker", sc().on(Move, custom(tusker)));
    r.add("Avalanche", sc().spell(Eff::Dmg(O::Each(unit().in_base()), N::C(3))).ai(AiKind::Dmg(3)));
    r.add("Bloodscent Swarm", sc().stat(Stat::CostLess(N::Custom(|g, c| 2 * g.scored[c.pi].len() as i32))));
    r.add(
        "Primordial Roar",
        sc().mods(PlayMods { show_off: true, show_off_q: Some(|d| d.ctype == CType::Unit), ..Default::default() })
            .spell(iff(Cond::ShowedOff, custom(roar)))
            .ai(AiKind::Dmg(4)),
    );
    r.add(
        "Stalwart Goatherd",
        sc().on(
            Play,
            Eff::Kill(O::MayPick(gear().harm().when(|g, _, x| g.gear(x).is_some_and(|e| def(e.id).energy <= 4)))),
        ),
    );
    r.add("Cataclysm", sc().spell(custom(cataclysm)));
    r.add("K'Sante, Courageous", sc().on(Hold, Eff::Channel(N::C(1), false)));
    r.add(
        "Portable Portal",
        sc().on(Play, custom(portal)).stat(Stat::AuraKw(unit().when(deploy_here_mine), K::Ganking)),
    );
    r.add("Staunch Survivor", sc());
    r.add("Titanic Shrine", sc().on(YouPlayUnit, custom(shrine)));
    r.add("Evelynn, Consuming", sc().on(YouPlayHidden, seq(vec![Eff::Ready(O::Me), might(O::Me, 1)])));
    r.add(
        "Jarvan IV, Martial Paragon",
        sc().on_if(Conquer, Cond::Custom(deploy_at_my_bf), Eff::Channel(N::C(1), true)),
    );
    r.add("Seraphic Wyvern", sc());
    r.add(
        "Disposal Expert",
        sc().on_if(
            Play,
            Cond::Custom(|g, c| !g.units().iter().any(|u| u.ctrl == c.pi && u.uid != c.src)),
            Eff::Ready(O::Me),
        ),
    );
    r.add("Explosimian", sc().on(Hold, custom(explosimian)));
    r.add("Momentary Companion", sc().on_if(Play, Cond::NotMyTurn, Eff::Temporary(O::Me)));
    r.add("Satchel Charge", sc().spell(seq(vec![Eff::Move(O::Pick(unit().friendly()), To::ChooseLoc), bomb()])));
    r.add("Siren of the Shallows", sc());
    r.add(
        "Siren's Song",
        sc().target(tg(
            unit().enemy().when(|g, _, x| g.unit(x).is_some_and(|u| u.moves > 0)),
            "Move an enemy unit that moved this turn",
            true,
        ))
        .spell(Eff::Move(O::T(0), To::ChooseLoc)),
    );
    r.add("Suave Negotiator", sc().on(Play, Eff::Draw(P::Each, N::C(1))));
    r.add("The Waters' Wage", sc().spell(custom(waters)));
    r.add(
        "Demon Shade",
        sc().target(tg(unit().friendly(), "Choose a friendly unit", false)).spell(custom(demon_shade)),
    );
    r.add(
        "Pitiless Stalker",
        sc().act_full(act("Stun an enemy unit", cost().t(), Eff::Stun(O::T(0))).target(tg(
            unit().enemy(),
            "Stun which unit?",
            true,
        ))),
    );
    r.add("Bushwhack Trap", sc());
    r.add("Evelynn, In Control", sc().on_if(Hold, Cond::Custom(facedown_here), Eff::Score(N::C(1))));
    r.add(
        "Lulu, Whimsical",
        sc().on(
            Move,
            custom(|g, c| {
                let opts: Vec<u32> = g.units().iter().filter(|u| u.uid != c.src).map(|u| u.uid).collect();
                if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
                    p: c.pi,
                    options: opts,
                    optional: true,
                    prompt: "Lulu: you may make another unit's base Might 4 this turn".into(),
                    ai: PickAi::Mine,
                })? {
                    if let Some(u) = g.unit_mut(x) {
                        u.set_might = Some(4);
                    }
                }
                Ok(())
            }),
        ),
    );
    r.add("Mechanical Bandit", sc().on(Begin, custom(bandit)));
    r.add("Ziggs, Explosive", sc().act("Play a Bomb", cost().e(1).t(), bomb()).on(Defend, custom(ziggs_defend)));
    r.add(
        "Angler Wyrm",
        sc().act_full(act("Make the opponent move a unit here", cost().t(), custom(wyrm)).when(Cond::AtBf)),
    );
    r.add(
        "Transpositionist",
        sc().act_full(act("Return a unit, play a smaller one", cost().p(1).t(), custom(transpose)).target(tg(
            unit().friendly().other(),
            "Return which unit?",
            false,
        ))),
    );
    r.add("For Demacia!", sc().spell(custom(for_demacia)).ai(AiKind::PumpAll));
    r.add(
        "Herald of the Emperor",
        sc().on(
            Play,
            custom(|g, c| {
                let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi).map(|u| u.uid).collect();
                if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
                    p: c.pi,
                    options: opts,
                    optional: false,
                    prompt: "Herald of the Emperor: its base Might becomes 5".into(),
                    ai: PickAi::Worst,
                })? {
                    if let Some(u) = g.unit_mut(x) {
                        u.set_might = Some(5);
                    }
                }
                Ok(())
            }),
        ),
    );
    r.add(
        "One-Two Punch",
        sc().spell(seq(vec![Eff::Buff(O::Pick(unit().friendly())), Eff::Stun(O::Pick(unit().enemy()))]))
            .ai(AiKind::Stun),
    );
    r.add(
        "Party Crasher",
        sc().stat(Stat::CostLess(N::Custom(|g, c| {
            g.units().iter().filter(|u| u.ctrl == c.pi && u.exhausted).count() as i32
        }))),
    );
    r.add(
        "Burn Away",
        sc().target(tg(unit_or_gear().when(small_or_gear), "Banish a unit (3 Might or less) or a gear", true))
            .spell(seq(vec![Eff::Banish(O::T(0)), Eff::Burn(P::You, N::C(2))]))
            .ai(AiKind::Kill),
    );
    r.add(
        "Rousing Display",
        sc().mods(PlayMods { show_off: true, show_off_q: Some(|d| d.energy >= 7), ..Default::default() })
            .spell(ifelse(Cond::ShowedOff, token(Tok::Recruit, 4, To::Base), token(Tok::Recruit, 2, To::Base)))
            .ai(AiKind::Token),
    );
    r.add("Steadfast Outrider", sc().stat(Stat::Might(2, Cond::Custom(outrider))));
    r.add("Demacian Illuminators", sc().on(FriendlyDies, Eff::Buff(O::Pick(unit().friendly()))));
    r.add("Heimerdinger, Academy Instructor", sc());
    r.add("Jarvan IV, Royal Heir", sc().on(Attack, custom(jarvan_heir)));
    r.add(
        "Raucous Anthem",
        sc().spell(seq(vec![
            Eff::Ready(O::Each(unit().friendly())),
            Eff::Might(O::Each(unit().friendly()), N::C(3), Dur::Turn),
        ]))
        .ai(AiKind::PumpAll),
    );
    r.add("Mordekaiser, Dominating", sc().on(Play, custom(morde)).on(Attack, custom(morde)));
    r.add(
        "Seraphine, Not Alone",
        sc().on(Play, token(Tok::Recruit, 1, To::Base))
            .on(Exhausted, token(Tok::Recruit, 1, To::Base))
            .stat(Stat::MightFn(seraphine_might)),
    );
    r.add("Ziggs, Hexplosives Expert", sc().act("Play a Bomb", cost().e(1).a(1).t(), bomb()));
    r.add(
        "Realm of Death",
        sc().target(tg(unit().enemy(), "Give an enemy unit -2", true))
            .target(tg(unit().friendly(), "Give a friendly unit +2", false))
            .spell(custom(realm))
            .ai(AiKind::Dmg(3)),
    );
    r.add(
        "Ntofo Strikes",
        sc().target(tg(unit().friendly(), "Give a friendly unit Shield 2", false))
            .spell(custom(ntofo))
            .ai(AiKind::Dmg(2)),
    );
    r.add(
        "Cosmic Vista",
        sc().on_if(HoldHere, Cond::Custom(|g, c| g.players[c.pi].rune_deck.is_empty()), Eff::Score(N::C(1))),
    );
}
