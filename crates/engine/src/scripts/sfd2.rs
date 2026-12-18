//! Spiritforged, part 2: Mind, Body, Chaos and Order (SFD-082 – SFD-162 not already scripted).

use super::h::{self, t};
use super::sfd1::is_mech;
use super::Reg;
use crate::cards::{def, CType};
use crate::game::*;
use crate::script::*;
use When::*;

fn mech_f(g: &Game, c: &Ctx, x: u32) -> bool {
    is_mech(g, x) && g.unit(x).is_some_and(|u| u.ctrl == c.pi)
}
/// Convert one resource into another (Hextech Anomaly, Ancient Henge).
fn convert(g: &mut Game, c: &mut Ctx, to_energy: bool) -> R<()> {
    let mk = |n: i32| {
        if to_energy {
            Cost { rainbow: n, ..Default::default() }
        } else {
            Cost { energy: n, ..Default::default() }
        }
    };
    let max = (1..=12).take_while(|&n| g.pay_plan(c.pi, &mk(n)).is_some()).last().unwrap_or(0);
    if max == 0 {
        return Ok(());
    }
    let opts: Vec<String> = (1..=max).map(|n| format!("Convert {n}")).collect();
    let Ans::Mode(i) = g.ask(Req::Mode {
        p: c.pi,
        options: opts,
        prompt: if to_energy {
            "Pay how much Power for Energy?".into()
        } else {
            "Pay how much Energy for Power?".into()
        },
    })?
    else {
        return Ok(());
    };
    let n = i as i32 + 1;
    if let Some(plan) = g.pay_plan(c.pi, &mk(n)) {
        g.apply_pay(c.pi, &plan);
    }
    if to_energy {
        g.players[c.pi].pool_e += n;
    } else {
        g.players[c.pi].pool_p += n;
    }
    Ok(())
}
fn jayce(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let opts: Vec<u32> = g.players[pi].gear.iter().filter(|x| x.ctrl == pi).map(|x| x.uid).collect();
    let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: pi,
        options: opts,
        optional: true,
        prompt: "Jayce: you may kill a friendly gear to play a gear from hand for free".into(),
        ai: PickAi::Worst,
    })?
    else {
        return Ok(());
    };
    g.kill_gear(x);
    let hand: Vec<u32> = g.players[pi]
        .hand
        .iter()
        .filter(|y| {
            let d = def(y.id);
            d.ctype == CType::Gear
                && d.energy <= 7
                && g.pay_plan(pi, &Cost { power: d.power, dom: d.domain, dom2: d.domains[1], ..Default::default() })
                    .is_some()
        })
        .map(|y| y.uid)
        .collect();
    if let Ans::Uid(Some(y)) =
        g.ask_card(pi, hand, true, "Jayce: play a gear (cost 7 or less) ignoring its Energy cost", &[])?
    {
        if let Some(i) = g.players[pi].hand.iter().position(|z| z.uid == y) {
            let card = g.players[pi].hand.remove(i);
            let d = def(card.id);
            if let Some(plan) =
                g.pay_plan(pi, &Cost { power: d.power, dom: d.domain, dom2: d.domains[1], ..Default::default() })
            {
                g.apply_pay(pi, &plan);
            }
            h::play_free(g, pi, card)?;
        }
    }
    Ok(())
}
fn played_card_power(g: &Game, c: &Ctx) -> i32 {
    let Some(x) = c.it else { return 0 };
    let id = g.find_card(x).or_else(|| {
        g.chain.iter().find_map(|i| match &i.kind {
            ChainKind::Spell { card, .. } if card.uid == x => Some(card.id),
            _ => None,
        })
    });
    id.map_or(0, |i| def(i).power)
}
fn mighty_count(g: &Game, c: &Ctx) -> i32 {
    g.units().iter().filter(|u| u.ctrl == c.pi && g.mighty(u)).count() as i32
}
fn strike_down(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let opts: Vec<u32> =
        g.units().iter().filter(|u| g.foe(c.pi, u.ctrl)).map(|u| u.uid).filter(|&u| g.can_choose(c.pi, u)).collect();
    if let Ans::Uid(Some(e)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Strike Down: deal its Might to an enemy unit".into(),
        ai: PickAi::Theirs,
    })? {
        let m = g.unit(x).map(|u| g.might(u).max(0)).unwrap_or(0) + g.bonus_dmg(e);
        g.deal_damage(e, m);
    }
    let eq: Vec<u32> = g.attached_to(x).iter().map(|e| e.uid).collect();
    if let Ans::Uid(Some(e)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: eq,
        optional: false,
        prompt: "Strike Down: detach an Equipment".into(),
        ai: PickAi::Worst,
    })? {
        if let Some(z) = g.gear_mut(e) {
            z.attached = None;
        }
    }
    Ok(())
}
fn equipped(g: &Game, _: &Ctx, x: u32) -> bool {
    !g.attached_to(x).is_empty()
}
fn one_on_one(g: &Game, c: &Ctx) -> bool {
    let Some(l) = g.loc_of(c.src) else { return false };
    let mine = g.units().iter().filter(|u| u.ctrl == c.pi && g.loc_of(u.uid) == Some(l)).count();
    let theirs = g.units().iter().filter(|u| g.foe(c.pi, u.ctrl) && g.loc_of(u.uid) == Some(l)).count();
    mine == 1 && theirs == 1
}
fn double_me(g: &mut Game, c: &mut Ctx) -> R<()> {
    let m = g.unit(c.src).map(|u| g.might(u).max(0)).unwrap_or(0);
    if let Some(u) = g.unit_mut(c.src) {
        u.temp += m;
    }
    Ok(())
}
fn here_to_help(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let mine: Vec<Dest> = (0..g.bfs.len()).filter(|&i| g.bfs[i].ctrl == Some(pi)).map(Dest::Bf).collect();
    if mine.is_empty() {
        return Ok(());
    }
    let cost_of = |g: &Game, id| {
        let mut k = g.base_cost(pi, id, false, false);
        k.energy = (k.energy - 3).max(0);
        k
    };
    let opts: Vec<u32> = g.players[pi]
        .hand
        .iter()
        .filter(|x| def(x.id).ctype == CType::Unit && g.pay_plan(pi, &cost_of(g, x.id)).is_some())
        .map(|x| x.uid)
        .collect();
    let Ans::Uid(Some(x)) =
        g.ask_card(pi, opts, true, "Here to Help: you may play a unit for 3 less to a battlefield you control", &[])?
    else {
        return Ok(());
    };
    let Some(i) = g.players[pi].hand.iter().position(|y| y.uid == x) else { return Ok(()) };
    let card = g.players[pi].hand.remove(i);
    let k = cost_of(g, card.id);
    if let Some(plan) = g.pay_plan(pi, &k) {
        g.apply_pay(pi, &plan);
    }
    let dest = g.pick_loc(pi, mine, "Play it to which battlefield?")?;
    g.play_unit_from_effect(pi, &card, dest);
    Ok(())
}
fn jax_draw(g: &mut Game, c: &mut Ctx) -> R<()> {
    if h::pay_opt(g, c, 1, 0, 0, "pay 1 to draw 1")? {
        g.draw(c.pi, 1);
    }
    Ok(())
}
fn porter(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(l) = g.loc_of(c.src) else { return Ok(()) };
    let opts: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| u.ctrl == c.pi && g.loc_of(u.uid) != Some(l) && !u.no_move)
        .map(|u| u.uid)
        .collect();
    if opts.is_empty() || !h::pay_opt(g, c, 0, 1, 0, "pay 1 Power to bring another unit along")? {
        return Ok(());
    }
    if let (Ans::Uid(Some(x)), Loc::Bf(b)) = (
        g.ask(Req::PickUnit {
            p: c.pi,
            options: opts,
            optional: false,
            prompt: "Fae Porter: move which unit here?".into(),
            ai: PickAi::Mine,
        })?,
        l,
    ) {
        g.move_unit(x, Dest::Bf(b));
    }
    Ok(())
}
fn pup(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(b) = c.bf else { return Ok(()) };
    if g.loc_of(c.src) == Some(Loc::Bf(b)) || g.unit(c.src).is_none_or(|u| u.no_move) {
        return Ok(());
    }
    let yes = matches!(
        g.ask(Req::YesNo {
            p: c.pi,
            prompt: format!("Loyal Pup: move to {} to help defend?", g.bf_name(b)),
            card: Some(c.id),
            ai: true
        })?,
        Ans::Bool(true)
    );
    if yes {
        g.move_unit(c.src, Dest::Bf(b));
    }
    Ok(())
}
fn fan(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(l) = g.loc_of(c.src) else { return Ok(()) };
    let atk: Vec<u32> =
        g.units().iter().filter(|u| g.foe(c.pi, u.ctrl) && g.loc_of(u.uid) == Some(l)).map(|u| u.uid).collect();
    if atk.is_empty() {
        return Ok(());
    }
    let yes = matches!(
        g.ask(Req::YesNo {
            p: c.pi,
            prompt: "Overzealous Fan: kill me to send an attacker to its base?".into(),
            card: Some(c.id),
            ai: true
        })?,
        Ans::Bool(true)
    );
    if !yes {
        return Ok(());
    }
    let mut cc = c.clone();
    cc.prev = vec![c.src];
    g.run_eff(&Eff::Kill(O::Prev), &mut cc)?;
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: atk,
        optional: false,
        prompt: "Overzealous Fan: move which attacker to its base?".into(),
        ai: PickAi::Theirs,
    })? {
        g.move_unit(x, Dest::Base);
    }
    Ok(())
}
fn temptation(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let Some(u) = g.unit(x) else { return Ok(()) };
    let (ctrl, here) = (u.ctrl, g.loc_of(x));
    let mut opts: Vec<Dest> = vec![];
    for i in 0..g.bfs.len() {
        if Some(Loc::Bf(i)) != here && g.bfs[i].units.iter().any(|v| v.ctrl == ctrl) {
            opts.push(Dest::Bf(i));
        }
    }
    if !matches!(here, Some(Loc::Base(_))) && g.players[ctrl].base.iter().any(|v| v.uid != x) {
        opts.push(Dest::Base);
    }
    if opts.is_empty() {
        return Ok(());
    }
    let d = g.pick_loc(c.pi, opts, "Temptation: move it where?")?;
    g.move_unit(x, d);
    Ok(())
}
fn warmonger(g: &Game, me: u32, _: u32) -> i32 {
    let Some(u) = g.unit(me) else { return 0 };
    if g.role_of(u, None) != Some(Role::Att) {
        return 0;
    }
    let l = g.loc_of(me);
    g.units().iter().filter(|v| g.foe(u.ctrl, v.ctrl) && g.loc_of(v.uid) == l).count() as i32
}
fn downwell(g: &mut Game, c: &mut Ctx) -> R<()> {
    let us: Vec<u32> = g.units().iter().map(|u| u.uid).collect();
    for x in us {
        g.bounce(x);
    }
    let gs: Vec<u32> = g.players.iter().flat_map(|p| p.gear.iter().map(|x| x.uid)).collect();
    for x in gs {
        g.bounce(x);
    }
    g.log(Some(c.pi), "Downwell returns all units and gear to their owners' hands");
    Ok(())
}
fn draven_dies(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mut cc = c.clone();
    cc.pi = g
        .showdown
        .as_ref()
        .filter(|s| s.combat)
        .map(|s| if s.att == c.pi { s.def } else { s.att })
        .unwrap_or_else(|| g.leader_foe(c.pi));
    g.run_eff(&Eff::Score(N::C(1)), &mut cc)
}
fn guards(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.run_eff(&token(Tok::SandSoldier, 1, To::Base), c)?;
    if let Some(&x) = c.prev.first() {
        if h::pay_opt(g, c, 0, 1, 0, "pay 1 Power to ready the Sand Soldier")? {
            g.set_exhausted(x, false);
        }
    }
    Ok(())
}
fn zaun_punk(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mine: Vec<u32> = g.players[c.pi].gear.iter().filter(|x| x.ctrl == c.pi).map(|x| x.uid).collect();
    let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: mine,
        optional: true,
        prompt: "Zaun Punk: you may kill a friendly gear to kill a gear".into(),
        ai: PickAi::Worst,
    })?
    else {
        return Ok(());
    };
    g.kill_gear(x);
    g.run_eff(&Eff::Kill(O::Pick(gear().harm())), c)
}
fn blood_money(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let mine = g.unit(x).is_some_and(|u| u.ctrl == c.pi);
    g.run_eff(&Eff::Kill(O::T(0)), c)?;
    if g.unit(x).is_none() {
        g.run_eff(&Eff::Token(Tok::Gold, N::C(if mine { 2 } else { 1 }), To::Base, false), c)?;
    }
    Ok(())
}

pub fn add(r: &mut Reg) {
    let ez = Eff::Dmg(O::Pick(unit().enemy().here()), N::Might(O::Me));
    r.add(
        "Ezreal, Dashing",
        sc().stat(Stat::NoCombatDamage)
            .on(Attack, ez.clone())
            .on(Defend, ez)
            .act_full(act("Move me to your base", cost().p(1), Eff::Move(O::Me, To::Base)).action()),
    );
    r.add(
        "Hextech Anomaly",
        sc().act_full(act("Pay Power to add that much Energy", cost().t(), custom(|g, c| convert(g, c, true))).mana()),
    );
    r.add("Jayce, Man of Progress", sc().on(Play, custom(jayce)));
    r.add(
        "Ornn, Forge God",
        sc().stat(Stat::MightFn(|g, me, _| {
            g.unit(me).map_or(0, |u| g.players[u.ctrl].gear.iter().filter(|x| x.ctrl == u.ctrl).count() as i32)
        })),
    );
    r.add("World Atlas", sc());
    r.add("Premonition", sc().spell(draw(3)).ai(AiKind::Draw));
    r.add(
        "Renata Glasc, Mastermind",
        sc().act_full(act("Draw 1", cost().e(1).p(1), draw(1)).when(Cond::AtBf))
            .act_full(act("Score 1 point", cost().e(4).p(4).t(), Eff::Score(N::C(1))).when(Cond::AtBf)),
    );
    r.add("Rumble, Scrapper", sc().stat(Stat::Aura(unit().when(mech_f), 1)).on(Hold, token(Tok::Mech, 1, To::Base)));
    r.add("Buhru Captain", sc().on(Play, Eff::Choose(vec![("Draw 1", draw(1)), ("Buff me", Eff::Buff(O::Me))])));
    r.add("Combat Chef", sc());
    r.add(
        "Direwing",
        sc().on_if(
            Play,
            Cond::Custom(|g, c| {
                g.units().iter().any(|u| u.ctrl == c.pi && u.uid != c.src && def(u.id).has_tag("Dragon"))
            }),
            Eff::Ready(O::Me),
        ),
    );
    r.add("Laurent Bladekeeper", sc().stat(Stat::Grant(K::Ganking, Cond::Custom(|_, _| true))));
    r.add(
        "Sea Monkey",
        sc().mods(PlayMods { extra_energy: 1, ..Default::default() }).on_if(Play, Cond::Paid, Eff::Buff(O::Me)),
    );
    r.add("Veteran Poro", sc());
    r.add("Yordle Explorer", sc().on_if(YouPlayAny, Cond::Custom(|g, c| played_card_power(g, c) >= 2), draw(1)));
    r.add("Hexdrinker", sc());
    r.add("Jaull-Fish", sc().stat(Stat::CostLess(N::Custom(|g, c| 2 * mighty_count(g, c)))));
    r.add("Petricite Monument", sc().stat(Stat::AuraKw(unit().friendly(), K::Deflect(1))));
    r.add("Show of Strength", sc().spell(Eff::Draw(P::You, N::Custom(mighty_count))).ai(AiKind::Draw));
    r.add(
        "Strike Down",
        sc().target(tg(unit().friendly().when(equipped), "Choose an equipped friendly unit", false))
            .spell(custom(strike_down))
            .ai(AiKind::Dmg(4)),
    );
    r.add("Warmog's Armor", sc());
    r.add(
        "Fiora, Peerless",
        sc().on_if(Attack, Cond::Custom(one_on_one), custom(double_me)).on_if(
            Defend,
            Cond::Custom(one_on_one),
            custom(double_me),
        ),
    );
    r.add("Here to Help", sc().spell(custom(here_to_help)));
    r.add(
        "Marching Orders",
        sc().target(tg(unit().friendly(), "Choose a friendly unit", false))
            .target(tg(unit().enemy().at_bf(), "Choose an enemy unit at a battlefield", true))
            .spell(custom(|g, c| {
                if let (Some(a), Some(b)) = (t(c, 0), t(c, 1)) {
                    h::fight(g, a, b);
                }
                Ok(())
            }))
            .ai(AiKind::Dmg(3)),
    );
    r.add(
        "Ancient Henge",
        sc().act_full(act("Pay Energy to add that much Power", cost().t(), custom(|g, c| convert(g, c, false))).mana()),
    );
    r.add("Boneshiver", sc());
    r.add("Jax, Unrelenting", sc().on(AttachedTo, custom(jax_draw)));
    r.add("Black Market Broker", sc().on(YouPlayHidden, Eff::Token(Tok::Gold, N::C(1), To::Base, false)));
    r.add(
        "Called Shot",
        sc().spell(custom(|g, c| super::meta4::look_draw_recycle(g, c.pi, 2, |_| true, "Called Shot", "a card")))
            .ai(AiKind::Draw),
    );
    r.add("Corrupt Enforcer", sc().on(MoveToBf, discard(1)).on(WinCombat, draw(1)));
    r.add("Doran's Ring", sc());
    r.add("Fae Porter", sc().on(MoveToBf, custom(porter)));
    r.add("Loyal Pup", sc().tr(trig(FriendlyDefends, custom(pup)).once()));
    r.add("Master Bingwen", sc());
    r.add("Overzealous Fan", sc().on(Defend, custom(fan)));
    r.add("Temptation", sc().target(tg(unit().enemy(), "Move an enemy unit", true)).spell(custom(temptation)));
    r.add("Ancient Warmonger", sc().stat(Stat::MightFn(warmonger)));
    r.add(
        "Beast Below",
        sc().on(Play, seq(vec![Eff::Bounce(O::Pick(unit().friendly().other())), Eff::Bounce(O::Pick(unit().enemy()))])),
    );
    r.add("Cull", sc());
    r.add(
        "Factory Recall",
        sc().target(tg(gear(), "Return a gear to its owner's hand", true)).spell(Eff::Bounce(O::T(0))),
    );
    r.add("Harpoon Squad", sc().on_if(Move, Cond::Custom(|_, c| c.x > 0), might(O::Me, 2)));
    r.add("Windsinger", sc().on(Play, Eff::Bounce(O::MayPick(unit().at_bf().other().max(3).harm()))));
    r.add("Irelia, Graceful", sc());
    r.add("Jae Medarda", sc().on(Chosen, draw(1)));
    r.add(
        "Spirit Wheel",
        sc().on(
            YouChooseFriendly,
            custom(|g, c| {
                if g.gear(c.src).is_none_or(|x| x.exhausted) {
                    return Ok(());
                }
                if h::pay_opt(g, c, 1, 0, 0, "pay 1 and exhaust Spirit Wheel to draw 1")? {
                    g.set_exhausted(c.src, true);
                    g.draw(c.pi, 1);
                }
                Ok(())
            }),
        ),
    );
    r.add("Downwell", sc().spell(custom(downwell)));
    r.add(
        "Draven, Audacious",
        sc().tr(trig(WinCombat, Eff::Score(N::C(1))).once()).on_if(
            Die,
            Cond::Custom(|g, _| g.showdown.as_ref().is_some_and(|s| s.combat)),
            custom(draven_dies),
        ),
    );
    r.add(
        "Bonds of Strength",
        sc().target(tg(unit().friendly(), "Give a friendly unit +1", false))
            .target(tg(
                unit().friendly().when(|_, c, x| c.targets.first() != Some(&x)),
                "Give another friendly unit +1",
                false,
            ))
            .spell(seq(vec![might(O::T(0), 1), might(O::T(1), 1)]))
            .ai(AiKind::Pump(1)),
    );
    r.add("Eminent Benefactor", sc().on(Hold, Eff::Token(Tok::Gold, N::C(2), To::Base, false)));
    r.add("Guards!", sc().spell(custom(guards)).ai(AiKind::Token));
    r.add("Laurent Duelist", sc());
    r.add("Royal Guard", sc().on(Play, token(Tok::SandSoldier, 1, To::Here)));
    r.add("Sandshifter", sc().on(Play, Eff::Kill(O::Pick(unit().enemy().max(3)))));
    r.add(
        "Trusty Ramhound",
        sc().stat(Stat::Might(
            1,
            Cond::Custom(|g, c| {
                let l = g.loc_of(c.src);
                g.units().iter().any(|u| u.ctrl == c.pi && u.uid != c.src && g.loc_of(u.uid) == l)
            }),
        )),
    );
    r.add("Zaun Punk", sc().on(Play, custom(zaun_punk)));
    r.add("B.F. Sword", sc());
    r.add(
        "Blood Money",
        sc().target(tg(unit().at_bf().max(2), "Kill a unit at a battlefield with 2 Might or less", true))
            .spell(custom(blood_money))
            .ai(AiKind::Kill),
    );
}
