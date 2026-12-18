//! Meta-cycle cards, batch 2: items 50 onward of `--example metaplan --cards`.

use super::h::{self, t};
use super::Reg;
use crate::cards::{def, CType};
use crate::game::*;
use crate::script::*;
use When::*;

// ---------------------------------------------------------------- conditions & numbers
/// Lonely Poro: no other friendly units where it died.
fn died_alone(g: &Game, c: &Ctx) -> bool {
    let at = c.bf.map(Loc::Bf);
    !g.units().iter().any(|u| {
        u.ctrl == c.pi
            && u.uid != c.src
            && match at {
                Some(l) => g.loc_of(u.uid) == Some(l),
                None => matches!(g.loc_of(u.uid), Some(Loc::Base(_))),
            }
    })
}
/// Master Yi, Wuju Bladesman: a friendly unit defending alone gets +2.
fn yi_alone(g: &Game, u: u32, src: u32) -> i32 {
    let (Some(sd), Some(x)) = (g.showdown.as_ref(), g.unit(u)) else { return 0 };
    if !sd.combat || Some(x.ctrl) != g.obj(src).map(|o| o.1) || x.ctrl != sd.def {
        return 0;
    }
    let here = Some(Loc::Bf(sd.bf));
    if g.loc_of(u) != here {
        return 0;
    }
    if g.units().iter().filter(|v| v.ctrl == x.ctrl && g.loc_of(v.uid) == here).count() == 1 {
        2
    } else {
        0
    }
}
/// Packed Amphitheater: champion units here +1.
fn amphitheater(g: &Game, u: u32, src: u32) -> i32 {
    let Some(bi) = g.bfs.iter().position(|b| b.uid == src) else { return 0 };
    match g.unit(u) {
        Some(x) if def(x.id).champion && g.loc_of(u) == Some(Loc::Bf(bi)) => 1,
        _ => 0,
    }
}
/// Kha'Zix, Mutating Horror: an enemy unit is alone here.
fn enemy_alone_here(g: &Game, c: &Ctx) -> bool {
    let Some(l) = g.loc_of(c.src) else { return false };
    let n = g.units().iter().filter(|u| g.foe(c.pi, u.ctrl) && g.loc_of(u.uid) == Some(l)).count();
    n == 1
}
fn other_might_5(g: &Game, c: &Ctx) -> bool {
    g.units().iter().filter(|u| u.ctrl == c.pi && u.uid != c.src).map(|u| g.might(u).max(0)).sum::<i32>() >= 5
}
/// Sett, Kingpin: +1 per buffed friendly unit at my battlefield (itself included).
fn kingpin(g: &Game, me: u32, _: u32) -> i32 {
    let Some(u) = g.unit(me) else { return 0 };
    let Some(l @ Loc::Bf(_)) = g.loc_of(me) else { return 0 };
    g.units().iter().filter(|v| v.ctrl == u.ctrl && v.buff && g.loc_of(v.uid) == Some(l)).count() as i32
}
fn gear_here(g: &Game, c: &Ctx) -> bool {
    c.bf.is_some() && g.gear(c.src).and_then(|x| x.at) == c.bf
}
fn mighty_here(g: &Game, c: &Ctx) -> bool {
    c.bf.is_some_and(|b| g.units().iter().any(|u| u.ctrl == c.pi && g.loc_of(u.uid) == Some(Loc::Bf(b)) && g.mighty(u)))
}

// ---------------------------------------------------------------- custom effects
fn firelights(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.players[c.pi].next_accel = true;
    g.log(Some(c.pi), "Firelights' Hideout: the next unit played this turn has Accelerate");
    Ok(())
}
fn fizz(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let opts: Vec<u32> = g.players[pi]
        .trash
        .iter()
        .filter(|x| {
            let d = def(x.id);
            d.ctype == CType::Spell && d.energy <= 3 && d.script.spell.is_some()
        })
        .map(|x| x.uid)
        .collect();
    let opts: Vec<u32> = opts
        .into_iter()
        .filter(|&u| {
            let d = def(g.players[pi].trash.iter().find(|x| x.uid == u).unwrap().id);
            g.pay_plan(pi, &Cost { power: d.power, dom: d.domain, dom2: d.domains[1], ..Default::default() }).is_some()
        })
        .collect();
    if opts.is_empty() {
        return Ok(());
    }
    let Ans::Uid(Some(x)) = g.ask_card(
        pi,
        opts,
        true,
        "Fizz: you may play a spell (cost 3 or less) from your trash, paying only its Power",
        &[],
    )?
    else {
        return Ok(());
    };
    let Some((_, card)) = h::take_from_trash(g, x) else { return Ok(()) };
    let d = def(card.id);
    if let Some(plan) =
        g.pay_plan(pi, &Cost { power: d.power, dom: d.domain, dom2: d.domains[1], ..Default::default() })
    {
        g.apply_pay(pi, &plan);
    }
    h::play_free(g, pi, card)?;
    if let Some(i) = g.players[pi].trash.iter().position(|y| y.uid == x) {
        let c2 = g.players[pi].trash.remove(i);
        g.players[pi].deck.push(c2);
        g.log(Some(pi), format!("Fizz recycles {}", d.name));
    }
    Ok(())
}
fn kennen_flow(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> =
        g.players[c.pi].trash.iter().filter(|x| def(x.id).ctype == CType::Spell).map(|x| x.uid).collect();
    if opts.is_empty() {
        return Ok(());
    }
    if let Ans::Uid(Some(x)) =
        g.ask_card(c.pi, opts, false, "Kennen: give a spell in your trash Flow this turn", &[])?
    {
        g.players[c.pi].flow_grant.push(x);
        let n = g.players[c.pi].trash.iter().find(|y| y.uid == x).map(|y| def(y.id).name).unwrap_or("?");
        g.log(Some(c.pi), format!("Kennen gives {n} Flow this turn"));
    }
    Ok(())
}
fn grim_resolve(g: &mut Game, c: &mut Ctx) -> R<()> {
    if let Some(x) = t(c, 0) {
        g.players[c.pi].win_xp.push((x, 2));
    }
    Ok(())
}
fn ready_me(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.set_exhausted(c.src, false);
    Ok(())
}
fn trifarian(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let n = g.players[pi].deck.len().min(4);
    let top: Vec<Card> = g.players[pi].deck.drain(..n).collect();
    let names: Vec<&str> = top.iter().map(|x| def(x.id).name).collect();
    g.log(Some(pi), format!("Trifarian Captain looks at {}", names.join(", ")));
    let opts: Vec<u32> = top
        .iter()
        .filter(|x| {
            let d = def(x.id);
            matches!(d.ctype, CType::Unit | CType::Gear) && d.energy <= 3 && d.power <= 1
        })
        .map(|x| x.uid)
        .collect();
    let mut rest = top;
    if !opts.is_empty() {
        if let Ans::Uid(Some(x)) = g.ask_card(
            pi,
            opts,
            true,
            "Trifarian Captain: reveal and draw a unit or gear (cost 3 or less, 1 Power or less)",
            &rest,
        )? {
            if let Some(i) = rest.iter().position(|y| y.uid == x) {
                let card = rest.remove(i);
                g.log(Some(pi), format!("Trifarian Captain reveals {}", def(card.id).name));
                g.players[pi].hand.push(card);
            }
        }
    }
    g.players[pi].deck.extend(rest);
    Ok(())
}
fn spend_buff_draw(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi && u.buff).map(|u| u.uid).collect();
    if opts.is_empty() {
        return Ok(());
    }
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "You may spend a buff to draw 1".into(),
        ai: PickAi::Worst,
    })? {
        if let Some(u) = g.unit_mut(x) {
            u.buff = false;
        }
        g.draw(c.pi, 1);
    }
    Ok(())
}
fn valley(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = c.it else { return Ok(()) };
    let Some(u) = g.unit(x) else { return Ok(()) };
    if u.buff {
        return Ok(());
    }
    let mut cc = c.clone();
    cc.pi = u.ctrl;
    cc.id = u.id;
    if h::pay_opt(g, &cc, 1, 0, 0, "pay 1 to buff it (Valley of Idols)")? {
        if let Some(u) = g.unit_mut(x) {
            u.buff = true;
        }
    }
    Ok(())
}
fn sunken(g: &mut Game, c: &mut Ctx) -> R<()> {
    if h::pay_opt(g, c, 1, 0, 0, "pay 1 to draw 1 (Sunken Temple)")? {
        g.draw(c.pi, 1);
    }
    Ok(())
}

pub fn add(r: &mut Reg) {
    r.add("Ruin Runner", sc().stat(Stat::Untargetable));
    r.add("Pit Rookie", sc().on(Play, Eff::Buff(O::Pick(unit().friendly().other()))));
    r.add("Lonely Poro", sc().on_if(Die, Cond::Custom(died_alone), draw(1)));
    r.add("Onslaught", sc().target(tg(unit(), "Choose a unit", false)).spell(might(O::T(0), 6)).ai(AiKind::Pump(6)));
    r.add("Grove of the God-Willow", sc().on(HoldHere, draw(1)));
    r.add("Master Yi, Wuju Bladesman", sc().stat(Stat::AuraFn(yi_alone)));
    r.add(
        "Master Yi, Tempered",
        sc().stat(Stat::Grant(K::Deflect(1), Cond::Level(6))).stat(Stat::Grant(K::Ganking, Cond::Level(6))),
    );
    r.add("Firelights' Hideout", sc().on(ConquerHere, custom(firelights)));
    r.add("Fizz, Trickster", sc().on(Play, custom(fizz)));
    r.add(
        "Irresistible Faefolk",
        sc().on(
            MoveToBf,
            custom(|g, c| {
                if super::h::ai_repeat_ok(g, c.pi, c.src) {
                    g.run_eff(&Eff::Move(O::MayPick(unit().enemy().not_here()), To::Here), c)
                } else {
                    Ok(())
                }
            }),
        ),
    );
    r.add("Kennen, Storm of Shuriken", sc().on(Play, Eff::Burn(P::You, N::C(2))).on(Conquer, custom(kennen_flow)));
    r.add("Packed Amphitheater", sc().stat(Stat::AuraFn(amphitheater)));
    r.add(
        "Grim Resolve",
        sc().target(tg(unit().friendly(), "Choose a friendly unit", false))
            .spell(seq(vec![might(O::T(0), 3), custom(grim_resolve)]))
            .ai(AiKind::Pump(3)),
    );
    let kz = seq(vec![might(O::Me, 2), Eff::Xp(N::C(2))]);
    r.add(
        "Kha'Zix, Mutating Horror",
        sc().on_if(Attack, Cond::Custom(enemy_alone_here), kz.clone()).on_if(
            Defend,
            Cond::Custom(enemy_alone_here),
            kz,
        ),
    );
    r.add(
        "Kha'Zix, Voidreaver",
        sc().on(YouWinCombat, Eff::Xp(N::C(1)))
            .act_full(act("Buff a unit", cost().xp(1).t(), Eff::Buff(O::T(0))).target(tg(
                unit().friendly(),
                "Buff which unit?",
                false,
            )))
            .act_full(
                act("Move an exhausted friendly unit to base", cost().xp(2).t(), Eff::Move(O::T(0), To::Base))
                    .target(tg(unit().friendly().exhausted().at_bf(), "Move which exhausted unit to base?", false)),
            ),
    );
    r.add(
        "Void Assault",
        sc().target(tg(unit().friendly(), "Choose a friendly unit to move", false))
            .target(tg(unit().enemy(), "Choose an enemy unit to move", true))
            .spell(seq(vec![Eff::Move(O::T(0), To::ChooseLoc), Eff::Move(O::T(1), To::ChooseLoc)])),
    );
    r.add(
        "Shadow Order Disciple",
        sc().on(
            Move,
            may("Burn 1 to give me +1 Might this turn", seq(vec![Eff::Burn(P::You, N::C(1)), might(O::Me, 1)])),
        ),
    );
    r.add("Sandswept Tomb", sc().stat(Stat::SpellsHereCheaper));
    let graves = Eff::Dmg(O::Each(unit().enemy().here()), N::Might(O::Me));
    r.add("Graves, Blasting Through", sc().stat(Stat::NoCombatDamage).on(Attack, graves.clone()).on(Defend, graves));
    r.add("Trifarian Captain", sc().on(Play, custom(trifarian)));
    r.add("Kinkou Initiate", sc().on_if(Play, Cond::Custom(other_might_5), draw(1)));
    r.add("Vi, Peacekeeper", sc().on(Attack, Eff::Stun(O::Pick(unit().enemy().here()))));
    r.add(
        "Call to Glory",
        sc().mods(PlayMods { spend_buff_free: true, ..Default::default() })
            .target(tg(unit(), "Choose a unit", false))
            .spell(might(O::T(0), 3))
            .ai(AiKind::Pump(3)),
    );
    r.add(
        "Fiora, Victorious",
        sc().stat(Stat::Grant(K::Deflect(1), Cond::Mighty))
            .stat(Stat::Grant(K::Ganking, Cond::Mighty))
            .stat(Stat::Grant(K::Shield(1), Cond::Mighty)),
    );
    r.add("Sett, Kingpin", sc().stat(Stat::MightFn(kingpin)));
    r.add("Sett, The Boss", sc().on(YouConquer, custom(ready_me)));
    r.add(
        "Showstopper",
        sc().target(tg(unit().friendly().in_base(), "Choose a friendly unit in your base", false))
            .spell(seq(vec![Eff::Buff(O::T(0)), Eff::Move(O::T(0), To::ChooseBf)])),
    );
    r.add("Monastery of Hirana", sc().on(ConquerHere, custom(spend_buff_draw)));
    r.add("Valley of Idols", sc().on(PlayHere, custom(valley)));
    r.add(
        "Pillaged Armory",
        sc().on(Play, Eff::Buff(O::Pick(unit().friendly()))).on_if(
            YouConquer,
            Cond::Custom(gear_here),
            Eff::Buff(O::Pick(unit().friendly())),
        ),
    );
    r.add(
        "Noxus Hopeful",
        sc().stat(Stat::CostLess(N::Custom(|g, c| if g.players[c.pi].played >= 1 { 2 } else { 0 }))),
    );
    r.add("Kai'Sa, Survivor", sc().on(Conquer, draw(1)));
    r.add("Sunken Temple", sc().on_if(ConquerHere, Cond::Custom(mighty_here), custom(sunken)));
    r.add("Ferrous Forerunner", sc().on(Die, token(Tok::Mech, 2, To::Base)));
}
