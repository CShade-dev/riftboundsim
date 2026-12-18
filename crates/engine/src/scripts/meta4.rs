//! Meta-cycle cards, batch 4: items 121–160 of `--example metaplan --cards` (Lillia, Orianna, Ornn, Azir).

use super::h::{self, t};
use super::Reg;
use crate::cards::{def, CType, Cid};
use crate::game::*;
use crate::script::*;
use When::*;

/// Look at the top `n` cards; you may reveal one matching `q` and draw it; recycle the rest.
pub fn look_draw_recycle(
    g: &mut Game,
    pi: usize,
    n: usize,
    q: fn(&crate::cards::CardDef) -> bool,
    who: &str,
    what: &str,
) -> R<()> {
    g.peek_hooks(pi)?;
    let n = g.players[pi].deck.len().min(n);
    let mut rest: Vec<Card> = g.players[pi].deck.drain(..n).collect();
    let opts: Vec<u32> = rest.iter().filter(|x| q(def(x.id))).map(|x| x.uid).collect();
    if !opts.is_empty() {
        if let Ans::Uid(Some(x)) =
            g.ask_card(pi, opts, true, format!("{who}: you may reveal {what} and draw it"), &rest)?
        {
            if let Some(i) = rest.iter().position(|y| y.uid == x) {
                let card = rest.remove(i);
                g.log(Some(pi), format!("{who} reveals {}", def(card.id).name));
                g.revealed(pi, std::slice::from_ref(&card));
                g.players[pi].hand.push(card);
            }
        }
    }
    if !rest.is_empty() {
        g.players[pi].deck.extend(rest);
        g.fire(When::YouRecycleCard, pi, None, None, 0);
    }
    Ok(())
}
fn moonfall(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<Dest> =
        (0..g.bfs.len()).filter(|&i| g.bfs[i].units.iter().any(|u| u.ctrl == c.pi)).map(Dest::Bf).collect();
    if opts.is_empty() {
        return Ok(());
    }
    let Dest::Bf(bi) = g.pick_loc(c.pi, opts, "Moonfall: choose a battlefield where you have units")? else {
        return Ok(());
    };
    let en: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| g.foe(c.pi, u.ctrl) && g.loc_of(u.uid) != Some(Loc::Bf(bi)))
        .map(|u| u.uid)
        .filter(|&u| g.can_choose(c.pi, u))
        .collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: en,
        optional: true,
        prompt: "Moonfall: you may move an enemy unit there".into(),
        ai: PickAi::Theirs,
    })? {
        g.move_unit(x, Dest::Bf(bi));
    }
    let there: Vec<u32> = g.bfs[bi].units.iter().filter(|u| g.foe(c.pi, u.ctrl)).map(|u| u.uid).collect();
    for x in there {
        if let Some(u) = g.unit_mut(x) {
            u.temp -= 2;
        }
    }
    g.log(Some(c.pi), format!("Moonfall: enemy units at {} get -2 Might", g.bf_name(bi)));
    Ok(())
}
fn alone_here(g: &Game, c: &Ctx) -> bool {
    let Some(x) = c.it else { return false };
    let Some(l) = g.loc_of(x) else { return false };
    g.units().iter().filter(|u| u.ctrl == c.pi && g.loc_of(u.uid) == Some(l)).count() == 1
}
fn dusk_rose(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(bi) = g.bfs.iter().position(|b| b.uid == c.src) else { return Ok(()) };
    let opts: Vec<u32> = g.bfs[bi].units.iter().filter(|u| u.ctrl == c.pi).map(|u| u.uid).collect();
    if opts.is_empty() {
        return Ok(());
    }
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Dusk Rose Lab: you may kill a unit you control here to draw 1".into(),
        ai: PickAi::Worst,
    })? {
        let mut cc = c.clone();
        cc.prev = vec![x];
        g.run_eff(&Eff::Kill(O::Prev), &mut cc)?;
        g.draw(c.pi, 1);
    }
    Ok(())
}
fn lillia_sprite(g: &mut Game, c: &mut Ctx) -> R<()> {
    let dest = if c.x > 0 { Dest::Bf((c.x - 1) as usize) } else { Dest::Base };
    g.token(c.pi, Cid::named("Sprite"), dest, false, true);
    Ok(())
}
fn smoke(g: &mut Game, c: &mut Ctx) -> R<()> {
    if let (Some(a), Some(b)) = (t(c, 0), t(c, 1)) {
        let temp = [a, b].iter().any(|&x| g.unit(x).is_some_and(|u| u.temporary || def(u.id).kw.temporary));
        if temp {
            h::swap_places(g, a, b);
        }
    }
    g.draw(c.pi, 1);
    Ok(())
}
fn temp_count(g: &Game, pi: usize) -> i32 {
    g.units().iter().filter(|u| u.ctrl == pi && (u.temporary || def(u.id).kw.temporary)).count() as i32
}
fn lillia_cost(g: &Game, pi: usize) -> Cost {
    Cost { energy: (4 - temp_count(g, pi)).max(0), ..Default::default() }
}
fn lillia_can(g: &Game, c: &Ctx) -> bool {
    g.pay_plan(c.pi, &lillia_cost(g, c.pi)).is_some()
}
fn lillia_act(g: &mut Game, c: &mut Ctx) -> R<()> {
    let cost = lillia_cost(g, c.pi);
    let Some(plan) = g.pay_plan(c.pi, &cost) else { return Ok(()) };
    g.apply_pay(c.pi, &plan);
    g.token(c.pi, Cid::named("Sprite"), Dest::Base, true, true);
    Ok(())
}
fn friendly_gear_here(g: &Game, c: &Ctx) -> bool {
    let Some(Loc::Bf(bi)) = g.loc_of(c.src) else { return false };
    g.players[c.pi]
        .gear
        .iter()
        .any(|x| x.at == Some(bi) || x.attached.is_some_and(|u| g.loc_of(u) == Some(Loc::Bf(bi))))
}
fn played_gear(g: &Game, c: &Ctx) -> bool {
    c.it.and_then(|x| g.gear(x)).is_some_and(|x| x.ctrl == c.pi)
}
/// Ornn's Forge: while you control it, your first non-token gear each turn costs [1] less.
fn forge_cost(g: &Game, src: u32, payer: usize, id: Cid, c: &mut Cost) {
    let d = def(id);
    if d.ctype == CType::Gear
        && !d.token
        && g.bfs.iter().any(|b| b.uid == src && b.ctrl == Some(payer))
        && g.players[payer].played_kinds & 2 == 0
        && c.energy > 0
    {
        c.energy -= 1;
    }
}
fn veiled(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> = g.players[c.pi].gear.iter().filter(|x| x.ctrl == c.pi).map(|x| x.uid).collect();
    if opts.is_empty() {
        return Ok(());
    }
    let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Veiled Temple: you may ready a friendly gear".into(),
        ai: PickAi::Mine,
    })?
    else {
        return Ok(());
    };
    g.set_exhausted(x, false);
    let att = g.gear(x).is_some_and(|gg| gg.attached.is_some() && def(gg.id).equipment);
    if att {
        let yes = matches!(
            g.ask(Req::YesNo {
                p: c.pi,
                prompt: format!("Veiled Temple: detach {}?", g.name_of(x)),
                card: None,
                ai: false
            })?,
            Ans::Bool(true)
        );
        if yes {
            let mut cc = c.clone();
            cc.prev = vec![x];
            g.run_eff(&Eff::Detach(O::Prev), &mut cc)?;
        }
    }
    Ok(())
}
fn card_sharp(g: &mut Game, c: &mut Ctx) -> R<()> {
    let gold = Cid::named("Gold");
    let me = matches!(
        g.ask(Req::YesNo {
            p: c.pi,
            prompt: "Card Sharp: play a Gold token exhausted?".into(),
            card: Some(c.id),
            ai: true
        })?,
        Ans::Bool(true)
    );
    if me {
        g.token(c.pi, gold, Dest::Base, false, false);
    }
    for o in g.opps(c.pi) {
        let them = matches!(
            g.ask(Req::YesNo {
                p: o,
                prompt: "Card Sharp: play a Gold token exhausted? (Its controller then gets another.)".into(),
                card: Some(c.id),
                ai: false
            })?,
            Ans::Bool(true)
        );
        if them {
            g.token(o, gold, Dest::Base, false, false);
            g.token(c.pi, gold, Dest::Base, false, false);
        }
    }
    Ok(())
}
fn orianna(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let opts: Vec<u32> =
        g.players[pi].gear.iter().filter(|x| x.ctrl == pi && Some(x.uid) != g.animated[pi]).map(|x| x.uid).collect();
    if opts.is_empty() || !h::pay_opt(g, c, 1, 0, 0, "pay 1 to turn a friendly gear into a unit")? {
        return Ok(());
    }
    let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: pi,
        options: opts,
        optional: false,
        prompt: "Orianna: choose a friendly gear to become a unit".into(),
        ai: PickAi::Best,
    })?
    else {
        return Ok(());
    };
    // the previous one goes back to being only a gear
    if let Some(old) = g.animated[pi].take() {
        if let Some((u, loc)) = g.take_unit(old) {
            let at = match loc {
                Loc::Bf(i) => Some(i),
                _ => None,
            };
            g.players[u.ctrl].gear.push(Gear {
                uid: u.uid,
                id: u.id,
                owner: u.owner,
                ctrl: u.ctrl,
                exhausted: u.exhausted,
                temporary: u.temporary,
                attached: None,
                at,
                empowered: u.empowered,
            });
        }
    }
    let Some(i) = g.players[pi].gear.iter().position(|y| y.uid == x) else { return Ok(()) };
    let gg = g.players[pi].gear.remove(i);
    for p in g.players.iter_mut() {
        for e in p.gear.iter_mut() {
            if e.attached == Some(x) {
                e.attached = None;
            }
        }
    }
    let mut u = Unit::new(gg.uid, gg.id, pi);
    u.owner = gg.owner;
    u.exhausted = gg.exhausted;
    u.temporary = gg.temporary;
    u.set_might = Some(def(gg.id).energy);
    let dest = match gg.at {
        Some(b) => Dest::Bf(b),
        None => Dest::Base,
    };
    g.put_unit(u, dest);
    // a unit appearing at a battlefield contests it like any other arrival
    if let Dest::Bf(b) = dest {
        g.contest(pi, b);
    }
    g.animated[pi] = Some(x);
    g.log(Some(pi), format!("Orianna: {} becomes a unit with {} Might", def(gg.id).name, def(gg.id).energy));
    Ok(())
}
fn gear_here(g: &Game, c: &Ctx) -> bool {
    c.bf.is_some() && g.gear(c.src).and_then(|x| x.at) == c.bf
}
fn ornn_look(g: &mut Game, c: &mut Ctx) -> R<()> {
    look_draw_recycle(g, c.pi, 4, |d| d.ctype == CType::Gear, "Ornn", "a gear")
}
fn deathgrip(g: &mut Game, c: &mut Ctx) -> R<()> {
    if let Some(a) = t(c, 0) {
        let m = g.unit(a).map(|u| g.might(u).max(0)).unwrap_or(0);
        let mut cc = c.clone();
        cc.prev = vec![a];
        g.run_eff(&Eff::Kill(O::Prev), &mut cc)?;
        if g.unit(a).is_none() {
            if let Some(b) = t(c, 1) {
                if let Some(u) = g.unit_mut(b) {
                    u.temp += m;
                }
                g.log(Some(c.pi), format!("Deathgrip gives {} +{m} Might", g.name_of(b)));
            }
        }
    }
    g.draw(c.pi, 1);
    Ok(())
}
fn azir_march(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(Loc::Bf(bi)) = g.loc_of(c.src) else { return Ok(()) };
    let mut done: Vec<u32> = vec![];
    loop {
        let opts: Vec<u32> = g
            .units()
            .iter()
            .filter(|u| {
                u.ctrl == c.pi
                    && !done.contains(&u.uid)
                    && u.is_token()
                    && g.loc_of(u.uid) != Some(Loc::Bf(bi))
                    && !u.no_move
            })
            .map(|u| u.uid)
            .collect();
        if opts.is_empty() {
            break;
        }
        let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p: c.pi,
            options: opts,
            optional: true,
            prompt: "Azir: move a token unit to this battlefield (skip when done)".into(),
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
fn arise(g: &mut Game, c: &mut Ctx) -> R<()> {
    let n = g.players[c.pi].gear.iter().filter(|x| x.ctrl == c.pi && def(x.id).equipment).count();
    let ss = Cid::named("Sand Soldier");
    let mut made = vec![];
    for _ in 0..n {
        made.push(g.token(c.pi, ss, Dest::Base, false, false));
    }
    for _ in 0..2 {
        let opts: Vec<u32> = made.iter().copied().filter(|&u| g.unit(u).is_some_and(|x| x.exhausted)).collect();
        if opts.is_empty() {
            break;
        }
        let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p: c.pi,
            options: opts,
            optional: true,
            prompt: "Arise!: ready a Sand Soldier".into(),
            ai: PickAi::Mine,
        })?
        else {
            break;
        };
        g.set_exhausted(x, false);
    }
    Ok(())
}
fn hall(g: &mut Game, c: &mut Ctx) -> R<()> {
    if !g.players[c.pi].legend.exhausted {
        return Ok(());
    }
    if h::pay_opt(g, c, 1, 0, 0, "pay 1 to ready your legend")? {
        let l = g.players[c.pi].legend.uid;
        g.set_exhausted(l, false);
    }
    Ok(())
}
fn move_deploy(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> =
        g.players[c.pi].gear.iter().filter(|x| x.ctrl == c.pi && def(x.id).kw.deploy).map(|x| x.uid).collect();
    let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Command: Attack. Move a Deploy gear to a battlefield".into(),
        ai: PickAi::Mine,
    })?
    else {
        return Ok(());
    };
    let bi = h::pick_bf(g, c.pi, "Move it to which battlefield?")?;
    let pi = c.pi;
    if let Some(gg) = g.players[pi].gear.iter_mut().find(|y| y.uid == x) {
        gg.at = Some(bi);
    }
    g.log(Some(pi), format!("{} moves to {}", g.name_of(x), g.bf_name(bi)));
    g.fire(When::Move, pi, Some(x), Some(bi), 0);
    Ok(())
}
fn look5(g: &mut Game, c: &mut Ctx) -> R<()> {
    look_draw_recycle(g, c.pi, 5, |d| d.ctype == CType::Gear, "Command: Attack", "a gear")
}

pub fn add(r: &mut Reg) {
    r.add("Moonfall", sc().spell(custom(moonfall)).ai(AiKind::Debuff(2)));
    let sprite = Eff::Token(Tok::Sprite, N::C(1), To::Base, true);
    r.add("Sprite Fountain", sc().on(Play, sprite.clone()).on(Die, sprite));
    r.add("Brutalizer", sc());
    r.add(
        "Mask of Foresight",
        sc().on_if(FriendlyAttacks, Cond::Custom(alone_here), might(O::It, 1)).on_if(
            FriendlyDefends,
            Cond::Custom(alone_here),
            might(O::It, 1),
        ),
    );
    r.add("Sprite Burst", sc().spell(Eff::Token(Tok::Sprite, N::C(2), To::Base, true)).ai(AiKind::Token));
    r.add("Dusk Rose Lab", sc().on(Begin, custom(dusk_rose)));
    r.add("Riptide Rex", sc().on(Play, Eff::Dmg(O::Pick(unit().enemy().at_bf()), N::C(6))));
    r.add("Disarming Rake", sc().on(Play, Eff::Kill(O::MayPick(gear()))));
    r.add("Lillia, Fae Fawn", sc().on(Move, custom(lillia_sprite)));
    r.add(
        "Smoke and Mirrors",
        sc().target(tg(unit().friendly(), "Choose a unit you control", false))
            .target(Tg {
                free_hidden: true,
                ..tg(
                    unit()
                        .friendly()
                        .when(|g, c, x| c.targets.first().is_none_or(|&a| a != x && g.loc_of(a) != g.loc_of(x))),
                    "Choose another unit you control at a different location",
                    false,
                )
            })
            .spell(custom(smoke)),
    );
    r.add(
        "Lillia, Bashful Bloom",
        sc().act_full(
            act("Play a ready Sprite (4, less 1 per Temporary unit)", cost().t(), custom(lillia_act))
                .when(Cond::Custom(lillia_can)),
        ),
    );
    r.add("Strigian Oracle", sc().on(Exhausted, Eff::Predict(N::C(1))));
    r.add(
        "Singularity",
        sc().target(tg(unit(), "Deal 6 to a unit", true))
            .target(Tg {
                optional: true,
                ..tg(unit().when(|_, c, x| c.targets.first() != Some(&x)), "You may deal 6 to a second unit", true)
            })
            .spell(seq(vec![dmg(O::T(0), 6), dmg(O::T(1), 6)]))
            .ai(AiKind::Dmg(6)),
    );
    r.add("Orianna, Exquisite", sc().stat(Stat::NoCombatDamageUnless(Cond::Custom(friendly_gear_here))));
    r.add("Pit Crew", sc().on_if(YouPlayAny, Cond::Custom(played_gear), Eff::Ready(O::Me)));
    r.add("Sterak's Gage", sc());
    r.add("Cloth Armor", sc());
    r.add("Ornn's Forge", sc().stat(Stat::CostMod(forge_cost)));
    r.add("Veiled Temple", sc().on(ConquerHere, custom(veiled)));
    r.add("Card Sharp", sc().on(Play, custom(card_sharp)));
    r.add("Blossoming Dreamroot", sc().on_if(YouWinCombat, Cond::Custom(gear_here), draw(1)));
    r.add("Orianna, Lady of Clockwork", sc().on(MainStart, custom(orianna)));
    r.add(
        "Clockwork Keeper",
        sc().mods(PlayMods { extra_power: 1, ..Default::default() }).on_if(Play, Cond::Paid, draw(1)),
    );
    r.add(
        "Seal of Focus",
        sc().act_full(
            act(
                "Add 1 Calm Power",
                cost().t(),
                custom(|g, c| {
                    g.players[c.pi].pool_dom.push(crate::cards::Dom::Calm);
                    Ok(())
                }),
            )
            .mana(),
        ),
    );
    r.add("Poro Snax", sc().on(Play, draw(1)).act("Draw 1", cost().e(1).p(1).t().kill(), draw(1)));
    r.add("Ornn, Blacksmith", sc().on(Play, custom(ornn_look)).on(Hold, custom(ornn_look)));
    r.add(
        "Twilight Shroud",
        sc().target(tg(unit().friendly(), "Choose a friendly unit", false))
            .spell(seq(vec![might(O::T(0), 1), Eff::Give(O::T(0), K::CantBeChosen, Dur::Turn)]))
            .ai(AiKind::Pump(1)),
    );
    r.add(
        "Deathgrip",
        sc().target(tg(unit().friendly(), "Choose a friendly unit to kill", false))
            .target(tg(
                unit().friendly().when(|_, c, x| c.targets.first() != Some(&x)),
                "Choose another friendly unit to get its Might",
                false,
            ))
            .spell(custom(deathgrip)),
    );
    r.add("Salvage", sc().spell(seq(vec![Eff::Kill(O::MayPick(gear())), draw(1)])).ai(AiKind::Draw));
    r.add("Doran's Shield", sc());
    r.add("Eye of the Herald", sc());
    r.add("Azir, Sovereign", sc().on(Attack, custom(azir_march)));
    r.add(
        "Azir, Emperor of the Sands",
        sc().act_full(
            act("Play a Sand Soldier to base", cost().e(1).t(), token(Tok::SandSoldier, 1, To::Base))
                .when(Cond::Custom(|g, c| g.players[c.pi].equip_played)),
        ),
    );
    r.add("Arise!", sc().spell(custom(arise)).ai(AiKind::Token));
    r.add("Hall of Legends", sc().on(ConquerHere, custom(hall)));
    r.add("Soul Sword", sc());
    r.add("Hand Hammer", sc());
    r.add(
        "Command: Attack",
        sc().spell(Eff::Choose(vec![
            ("Move a friendly Deploy gear to a battlefield", custom(move_deploy)),
            ("Look at the top 5 for a gear", custom(look5)),
        ])),
    );
}
