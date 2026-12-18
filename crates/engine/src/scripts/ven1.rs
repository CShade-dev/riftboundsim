//! Vendetta, part 1: Fury, Calm, Mind and Body (VEN-001 – VEN-086 not already scripted).

use super::h::{self, t};
use super::Reg;
use crate::cards::{def, CType, Dom};
use crate::game::*;
use crate::script::*;
use When::*;

const E: Cond = Cond::Empowered;
fn always() -> Cond {
    Cond::Custom(|_, _| true)
}
pub fn has_dom(g: &Game, x: u32, d: Dom) -> bool {
    g.unit(x).is_some_and(|u| def(u.id).domains.contains(&Some(d)))
        || g.gear(x).is_some_and(|u| def(u.id).domains.contains(&Some(d)))
}
fn fewer_runes(g: &Game, c: &Ctx) -> bool {
    g.opps(c.pi).iter().any(|&o| g.players[c.pi].runes.len() < g.players[o].runes.len())
}
fn few_runes(g: &Game, c: &Ctx) -> bool {
    g.players[c.pi].runes.len() <= 4
}
fn many_runes(g: &Game, c: &Ctx) -> bool {
    g.players[c.pi].runes.len() >= 7
}
fn name_in_trash(g: &Game, c: &Ctx) -> i32 {
    let n = def(c.id).name;
    g.players[c.pi].trash.iter().filter(|x| def(x.id).name == n).count() as i32
}
fn pay_then(g: &mut Game, c: &mut Ctx, e: i32, p: i32, prompt: &str, eff: Eff) -> R<()> {
    if h::pay_opt(g, c, e, p, 0, prompt)? {
        g.run_eff(&eff, c)?;
    }
    Ok(())
}
fn morgana(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> =
        g.units().iter().filter(|u| u.damage > 0).map(|u| u.uid).filter(|&u| g.can_choose(c.pi, u)).collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Morgana: deal damage equal to the damage marked on a unit".into(),
        ai: PickAi::Theirs,
    })? {
        let k = g.unit(x).map(|u| u.damage).unwrap_or(0) + g.bonus_dmg(x);
        g.deal_damage(x, k);
    }
    Ok(())
}
fn amplifier(g: &Game, u: u32, src: u32) -> i32 {
    let (Some(x), Some(a)) = (g.unit(u), g.gear(src)) else { return 0 };
    if g.foe(a.ctrl, x.ctrl) {
        0
    } else if a.empowered {
        2
    } else {
        1
    }
}
fn akali(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mut locs: Vec<Loc> = vec![];
    if c.x > 0 {
        locs.push(Loc::Bf((c.x - 1) as usize));
    }
    if let Some(l @ Loc::Bf(_)) = g.loc_of(c.src) {
        locs.push(l);
    }
    let opts: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| u.uid != c.src && g.loc_of(u.uid).is_some_and(|l| locs.contains(&l)))
        .map(|u| u.uid)
        .filter(|&u| g.can_choose(c.pi, u))
        .collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Akali: you may deal damage to a unit where she moved to or from".into(),
        ai: PickAi::Theirs,
    })? {
        let k = if g.is_empowered(c.src) { 2 } else { 1 } + g.bonus_dmg(x);
        g.deal_damage(x, k);
    }
    Ok(())
}
fn pakaa(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.peek_hooks(c.pi)?;
    if g.players[c.pi].deck.is_empty() {
        return Ok(());
    }
    let card = g.players[c.pi].deck.remove(0);
    g.log(Some(c.pi), format!("Pakaa Protector reveals {}", def(card.id).name));
    g.revealed(c.pi, std::slice::from_ref(&card));
    if def(card.id).ctype == CType::Unit {
        g.players[c.pi].hand.push(card);
    } else {
        g.players[c.pi].trash.push(card);
        if let Some(u) = g.unit_mut(c.src) {
            u.temp += 2;
        }
    }
    Ok(())
}
fn resonating(g: &mut Game, c: &mut Ctx) -> R<()> {
    // played from face down, the battlefield is the one it was hidden at (811.1.d.2); the unit "at a
    // different location" is chosen freely (the card's own restriction rules out that battlefield)
    let mine: Vec<Dest> = (0..g.bfs.len())
        .filter(|&i| g.bfs[i].ctrl == Some(c.pi) && (!c.from_hidden || c.bf == Some(i)))
        .map(Dest::Bf)
        .collect();
    if mine.is_empty() {
        return Ok(());
    }
    let Dest::Bf(bi) = g.pick_loc(c.pi, mine, "Resonating Strike: choose a battlefield you control")? else {
        return Ok(());
    };
    let opts: Vec<u32> =
        g.units().iter().filter(|u| u.ctrl == c.pi && g.loc_of(u.uid) != Some(Loc::Bf(bi))).map(|u| u.uid).collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Resonating Strike: move which unit there?".into(),
        ai: PickAi::Best,
    })? {
        g.move_unit(x, Dest::Bf(bi));
        if let Some(u) = g.unit_mut(x) {
            u.temp += 2;
        }
    }
    Ok(())
}
fn empowerable(g: &Game, _: &Ctx, x: u32) -> bool {
    g.obj(x).is_some_and(|o| def(o.0).kw.empower.is_some()) && !g.is_empowered(x)
}
pub fn empowered_f(g: &Game, _: &Ctx, x: u32) -> bool {
    g.is_empowered(x)
}
pub fn set_power(g: &mut Game, x: u32, v: bool) {
    if let Some(u) = g.unit_mut(x) {
        u.empowered = v;
        if !v {
            u.emp_n = 0;
        } else if u.emp_n == 0 {
            u.emp_n = 1;
        }
    } else if let Some(e) = g.gear_mut(x) {
        e.empowered = v;
    } else {
        for p in g.players.iter_mut() {
            if p.legend.uid == x {
                p.legend.empowered = v;
            }
            for l in p.extra_legends.iter_mut() {
                if l.uid == x {
                    l.empowered = v;
                }
            }
        }
    }
}
fn barbara(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> =
        g.opps(c.pi).iter().flat_map(|&o| g.players[o].gear.iter().map(|x| x.uid).collect::<Vec<_>>()).collect();
    let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Tomb-Raider Barbara: choose an enemy gear".into(),
        ai: PickAi::Theirs,
    })?
    else {
        return Ok(());
    };
    if g.is_empowered(x) {
        set_power(g, x, false);
    } else {
        g.kill_gear(x);
    }
    Ok(())
}
fn riven(g: &Game, c: &Ctx) -> i32 {
    2 * g.attached_to(c.src).len() as i32
}
fn one_other_here(g: &Game, c: &Ctx) -> bool {
    let l = g.loc_of(c.src);
    g.units().iter().filter(|u| u.ctrl == c.pi && u.uid != c.src && g.loc_of(u.uid) == l).count() == 1
}
fn sky_cruiser(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> =
        g.players[c.pi].hand.iter().filter(|x| def(x.id).ctype == CType::Gear).map(|x| x.uid).collect();
    let Ans::Uid(Some(x)) = g.ask_card(c.pi, opts, false, "Sky Cruiser: discard a gear", &[])? else { return Ok(()) };
    g.discard_specific(c.pi, &[x]);
    g.run_eff(&dmg(O::Pick(unit().at_bf().harm()), 4), c)
}
fn died_here(g: &Game, c: &Ctx) -> bool {
    c.bf.is_some() && g.loc_of(c.src) == c.bf.map(Loc::Bf)
}
fn constellation(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mut opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi).map(|u| u.uid).collect();
    opts.extend(g.players[c.pi].gear.iter().filter(|x| x.ctrl == c.pi && x.uid != c.src).map(|x| x.uid));
    if opts.len() < 3 {
        return Ok(());
    }
    let yes = matches!(
        g.ask(Req::YesNo {
            p: c.pi,
            prompt: "Bottled Constellation: kill 3 other friendly units or gear to score 1 point?".into(),
            card: Some(c.id),
            ai: g.players[c.pi].points + 1 >= g.victory()
        })?,
        Ans::Bool(true)
    );
    if !yes {
        return Ok(());
    }
    for k in 0..3 {
        let o: Vec<u32> = opts.iter().copied().filter(|&x| g.unit(x).is_some() || g.gear(x).is_some()).collect();
        if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p: c.pi,
            options: o,
            optional: false,
            prompt: format!("Kill which? ({} of 3)", k + 1),
            ai: PickAi::Worst,
        })? {
            let mut cc = c.clone();
            cc.prev = vec![x];
            g.run_eff(&Eff::Kill(O::Prev), &mut cc)?;
        }
    }
    g.run_eff(&Eff::Score(N::C(1)), c)
}
fn ready_else(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mut opts: Vec<u32> =
        g.units().iter().filter(|u| u.ctrl == c.pi && u.exhausted && u.uid != c.src).map(|u| u.uid).collect();
    opts.extend(g.players[c.pi].gear.iter().filter(|x| x.exhausted).map(|x| x.uid));
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Jayce: you may ready something else".into(),
        ai: PickAi::Best,
    })? {
        g.set_exhausted(x, false);
    }
    Ok(())
}
fn played_gear(g: &Game, c: &Ctx) -> bool {
    c.it.and_then(|x| g.gear(x)).is_some_and(|x| x.ctrl == c.pi && !def(x.id).token)
}
fn repair(g: &Game, me: u32, _: u32) -> i32 {
    let Some(u) = g.unit(me) else { return 0 };
    if g.role_of(u, None) == Some(Role::Att) {
        g.players[u.ctrl].gear.iter().filter(|x| x.ctrl == u.ctrl).count() as i32
    } else {
        0
    }
}
fn demolition(g: &mut Game, c: &mut Ctx) -> R<()> {
    let m = g.unit(c.src).map(|u| g.might(u)).unwrap_or(0);
    let opts: Vec<u32> =
        g.players.iter().flat_map(|p| p.gear.iter()).filter(|x| def(x.id).energy <= m).map(|x| x.uid).collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Noxian Demolitionist: you may kill a gear".into(),
        ai: PickAi::Theirs,
    })? {
        g.kill_gear(x);
    }
    Ok(())
}
fn decree_strength(g: &mut Game, c: &mut Ctx) -> R<()> {
    let o = g.pick_opp(c.pi, "to reveal their hand (Decree of Strength)")?;
    let names: Vec<&str> = g.players[o].hand.iter().map(|x| def(x.id).name).collect();
    g.log(
        Some(c.pi),
        format!(
            "Decree of Strength: {} hand is {}",
            g.poss(o),
            if names.is_empty() { "empty".into() } else { names.join(", ") }
        ),
    );
    let opts: Vec<u32> =
        g.players[o].hand.iter().filter(|x| def(x.id).domains.contains(&Some(Dom::Mind))).map(|x| x.uid).collect();
    if let Ans::Uid(Some(x)) =
        g.ask_card(c.pi, opts, false, "Decree of Strength: choose a Mind card for them to recycle", &[])?
    {
        if let Some(i) = g.players[o].hand.iter().position(|y| y.uid == x) {
            let card = g.players[o].hand.remove(i);
            g.players[o].deck.push(card);
        }
    }
    Ok(())
}

pub fn add(r: &mut Reg) {
    r.add(
        "Blade Twirler",
        sc().tr(trig(
            Move,
            Eff::Choose(vec![
                ("The opponent burns 1", Eff::Burn(P::Opp, N::C(1))),
                ("You burn 1", Eff::Burn(P::You, N::C(1))),
            ]),
        )
        .once()),
    );
    r.add("Dune Surfer", sc());
    r.add("Forsaken Baccai", sc().on_if(Begin, Cond::Custom(fewer_runes), might(O::Me, 1)));
    r.add(
        "Oasis Raider",
        sc().on_if(
            Begin,
            Cond::Custom(fewer_runes),
            seq(vec![might(O::Me, 2), Eff::Give(O::Me, K::Ganking, Dur::Turn)]),
        ),
    );
    r.add("Punching Poro", sc().stat(Stat::Might(1, E)));
    r.add(
        "Ruthless Strike",
        sc().mods(PlayMods { discard_extra: 1, ..Default::default() })
            .target(tg(unit().at_bf(), "Deal 3 (5 if you discarded) to a unit at a battlefield", true))
            .spell(Eff::Dmg(O::T(0), N::Custom(|_, c| if c.paid { 5 } else { 3 })))
            .ai(AiKind::Dmg(3)),
    );
    r.add(
        "Baccai Reaper",
        sc().on(
            Attack,
            custom(|g, c| {
                pay_then(g, c, 0, 1, "pay 1 Power for Assault 2", Eff::Give(O::Me, K::Assault(2), Dur::Turn))
            }),
        ),
    );
    r.add(
        "Consuming Curse",
        sc().target(tg(unit().at_bf(), "Deal 2 to a unit at a battlefield", true))
            .spell(Eff::Dmg(O::T(0), N::Custom(|g, c| 2 + name_in_trash(g, c))))
            .ai(AiKind::Dmg(2)),
    );
    r.add("Pendulum Blade", sc());
    r.add(
        "Perfect Execution",
        sc().target(tg(unit(), "Ready a unit and give it Assault 3", false))
            .spell(seq(vec![Eff::Ready(O::T(0)), Eff::Give(O::T(0), K::Assault(3), Dur::Turn)]))
            .ai(AiKind::Pump(3)),
    );
    r.add("Shadow Assassin", sc().on_if(Play, Cond::Custom(|g, c| name_in_trash(g, c) > 0), Eff::Ready(O::Me)));
    r.add("Shadow Fiend", sc().stat(Stat::Grant(K::Assault(3), E)));
    r.add("Eclipse Dragon", sc().on_if(Move, Cond::Custom(few_runes), draw(1)));
    r.add("Morgana, Vindictive", sc().on(Play, custom(morgana)));
    r.add("Rage Amplifier", sc().stat(Stat::AuraFn(amplifier)));
    r.add(
        "Renekton, Rage Fueled",
        sc().on_if(Attack, Cond::Custom(few_runes), Eff::Dmg(O::Each(unit().enemy().here()), N::C(2))),
    );
    r.add("Twilight Reveler", sc().on(Attack, Eff::Ready(O::Pick(unit().friendly().other()))));
    r.add("Akali, Deadly Weapon", sc().stat(Stat::Might(1, E)).on(Move, custom(akali)));
    r.add(
        "Zed, From the Shadows",
        sc().mods(PlayMods { discard_extra: 1, ..Default::default() }).on_if(
            Play,
            Cond::Paid,
            token(Tok::ShadowClone, 1, To::Base),
        ),
    );
    r.add("Esteemed Hierophant", sc());
    r.add("Field Musicians", sc().on(Play, might(O::Pick(unit()), 3)));
    r.add("Serene Ascetic", sc().stat(Stat::Grant(K::Deflect(1), E)).stat(Stat::Grant(K::Shield(3), E)));
    r.add("Pakaa Protector", sc().on(Move, custom(pakaa)));
    r.add("Resonating Strike", sc().spell(custom(resonating)).ai(AiKind::Pump(2)));
    r.add("Sandstone Chimera", sc());
    r.add("Tomb-Raider Barbara", sc().on_if(Play, Cond::Custom(many_runes), custom(barbara)));
    r.add(
        "Crumbling Sands",
        sc().target(tg(spell().enemy(), "Counter a spell", true))
            .spell(iff(
                Cond::Custom(|g, c| g.opps(c.pi).iter().any(|&o| g.players[o].spells_played >= 2)),
                Eff::Counter(O::T(0)),
            ))
            .ai(AiKind::Counter),
    );
    r.add("Riven, Shattered", sc().on(Attack, Eff::Dmg(O::Pick(unit().enemy().here()), N::Custom(riven))));
    r.add("Shen, Scourge of Shadows", sc().on_if(Hold, Cond::Custom(one_other_here), draw(1)));
    r.add("Nasus, Ascended", sc().on_if(Conquer, E, Eff::Score(N::C(1))));
    r.add("Apprentice Mage", sc().stat(Stat::Might(1, E)).on(Empowered, Eff::Predict(N::C(2))));
    r.add("Cloud Drake", sc().on(Play, draw(1)));
    r.add("Iterative Design", sc().spell(token(Tok::Mech, 1, To::Base)).ai(AiKind::Token));
    r.add(
        "Mesmerize",
        sc().spell(Eff::Choose(vec![
            ("Give an enemy unit -2", Eff::Might(O::Pick(unit().enemy()), N::C(-2), Dur::Turn)),
            ("Return a friendly unit to hand", Eff::Bounce(O::Pick(unit().friendly()))),
        ]))
        .ai(AiKind::Debuff(2)),
    );
    r.add("Otterpus", sc());
    r.add(
        "Questionable Tome",
        sc().act_full(
            act(
                "Disempower: draw 1",
                cost().e(1).t(),
                seq(vec![
                    custom(|g, c| {
                        set_power(g, c.src, false);
                        Ok(())
                    }),
                    draw(1),
                ]),
            )
            .when(E),
        ),
    );
    r.add("Clairvoyance", sc().spell(seq(vec![Eff::Predict(N::C(5)), draw(2)])).ai(AiKind::Draw));
    r.add("Covert Informant", sc().on_if(Move, E, draw(1)));
    r.add(
        "Shock Blast",
        sc().stat(Stat::CostLess(N::Custom(|g, c| {
            if g.all_objects().into_iter().any(|o| g.obj(o).is_some_and(|x| x.1 == c.pi) && g.is_empowered(o)) {
                2
            } else {
                0
            }
        })))
        .target(tg(unit().at_bf(), "Deal 4 to a unit at a battlefield", true))
        .spell(dmg(O::T(0), 4))
        .ai(AiKind::Dmg(4)),
    );
    r.add(
        "Sky Cruiser",
        sc().act_full(
            act("Discard a gear: deal 4", cost().e(1).t(), custom(sky_cruiser))
                .when(Cond::Custom(|g, c| g.players[c.pi].hand.iter().any(|x| def(x.id).ctype == CType::Gear))),
        ),
    );
    r.add(
        "Decree of Insight",
        sc().target(tg(unit().enemy().when(|g, _, x| has_dom(g, x, Dom::Body)), "Give an enemy Body unit -5", true))
            .spell(might(O::T(0), -5))
            .ai(AiKind::Debuff(5)),
    );
    r.add(
        "Hextech Formula",
        sc().on(Play, Eff::Exhaust(O::Me)).act(
            "Empower another gear",
            cost().t(),
            Eff::Empower(O::Pick(gear().friendly().other().when(empowerable))),
        ),
    );
    r.add(
        "Nasus, Guardian of Knowledge",
        sc().tr(trig(EnemyDies, Eff::Channel(N::C(1), true)).once().cond(Cond::Custom(died_here))),
    );
    r.add("Plaza Guardian", sc().stat(Stat::CostLess(N::Custom(|g, c| g.players[c.pi].gear.len() as i32))));
    r.add("Bottled Constellation", sc().on(MainStart, custom(constellation)));
    r.add(
        "Jayce, Brilliant Inventor",
        sc().on(Play, custom(ready_else))
            .tr(trig(YouPlayAny, custom(ready_else)).once().cond(Cond::Custom(played_gear))),
    );
    r.add("Mel, Newly Awakened", sc().on(Play, draw(1)));
    r.add("Brutal Hunter", sc().stat(Stat::Might(2, E)).stat(Stat::Grant(K::Ganking, E)));
    r.add("Fretful Feline", sc().on(Readied, might(O::Me, 2)));
    r.add(
        "Guttural Roar",
        sc().target(tg(unit(), "Give a unit +2 (+4 if Empowered)", false))
            .spell(Eff::Might(
                O::T(0),
                N::Custom(|g, c| if c.targets.first().is_some_and(|&x| g.is_empowered(x)) { 4 } else { 2 }),
                Dur::Turn,
            ))
            .ai(AiKind::Pump(2)),
    );
    r.add("Jagged Cutlass", sc());
    r.add("Legion Marauder", sc().stat(Stat::Might(1, E)));
    r.add(
        "Platewyrm Egg",
        sc().on(Play, Eff::Exhaust(O::Me)).act_full(
            act(
                "Add 1 Energy (2 if Empowered)",
                cost().t(),
                Eff::AddEnergy(N::Custom(|g, c| if g.is_empowered(c.src) { 2 } else { 1 })),
            )
            .mana(),
        ),
    );
    r.add("Repair Specialist", sc().stat(Stat::MightFn(repair)));
    r.add(
        "Tools of Empire",
        sc().act_full(
            act(
                "Give a unit +2 (+4 if Empowered)",
                cost().t(),
                Eff::Might(O::T(0), N::Custom(|g, c| if g.is_empowered(c.src) { 4 } else { 2 }), Dur::Turn),
            )
            .target(tg(unit(), "Pump which unit?", false)),
        ),
    );
    r.add("Noxian Demolitionist", sc().on(Conquer, custom(demolition)));
    r.add("Ambessa, The Wolf", sc().stat(Stat::Might(3, E)));
    r.add("Decree of Strength", sc().spell(custom(decree_strength)));
    r.add("Gangplank, Naval", sc());
    let _ = always();
    let _ = t;
}
