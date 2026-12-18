//! Radiance, part 1: Fury, Calm and Mind (RAD-001 – RAD-069 not already scripted), plus the Bomb token.

use super::h::{self, t};
use super::sfd1::is_mech;
use super::Reg;
use crate::cards::{def, CType, Cid};
use crate::game::*;
use crate::script::*;
use When::*;

fn bomb_dies(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(bi) = c.bf else { return Ok(()) };
    let opts: Vec<u32> = g.bfs[bi].units.iter().filter(|u| g.foe(c.pi, u.ctrl)).map(|u| u.uid).collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Bomb: deal 2 to an enemy unit here".into(),
        ai: PickAi::Theirs,
    })? {
        let k = 2 + g.bonus_dmg(x);
        g.log(Some(c.pi), format!("Bomb deals {k} to {}", g.name_of(x)));
        g.deal_damage(x, k);
    }
    let others: Vec<u32> =
        g.players[c.pi].gear.iter().filter(|x| x.at == Some(bi) && def(x.id).name == "Bomb").map(|x| x.uid).collect();
    for x in others {
        g.kill_gear(x);
    }
    Ok(())
}
pub fn bomb() -> Eff {
    Eff::Token(Tok::Bomb, N::C(1), To::ChooseBf, false)
}
fn deploy_here_mine(g: &Game, c: &Ctx, x: u32) -> bool {
    let Some(bi) = g.gear(c.src).and_then(|e| e.at) else { return false };
    g.unit(x).is_some_and(|u| u.ctrl == c.pi && g.loc_of(x) == Some(Loc::Bf(bi)))
}
fn scorched(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<Dest> = (0..g.bfs.len()).filter(|&i| !g.bfs[i].units.is_empty()).map(Dest::Bf).collect();
    if opts.is_empty() {
        return Ok(());
    }
    let Dest::Bf(bi) = g.pick_loc(c.pi, opts, "Scorched Earth: choose a battlefield")? else { return Ok(()) };
    let mut hits = vec![];
    for k in 0..5 {
        let opts = h::units_at(g, bi);
        let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p: c.pi,
            options: opts,
            optional: false,
            prompt: format!("Scorched Earth: assign damage {} of 5", k + 1),
            ai: PickAi::Theirs,
        })?
        else {
            break;
        };
        hits.push(x);
    }
    let mut seen = vec![];
    for &x in &hits {
        if !seen.contains(&x) {
            seen.push(x);
            let n = hits.iter().filter(|&&y| y == x).count() as i32 + g.bonus_dmg(x);
            g.deal_damage(x, n);
        }
    }
    Ok(())
}
fn rally_war(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<Dest> =
        (0..g.bfs.len()).filter(|&i| g.bfs[i].units.iter().any(|u| g.foe(c.pi, u.ctrl))).map(Dest::Bf).collect();
    if opts.is_empty() {
        return Ok(());
    }
    let d = g.pick_loc(c.pi, opts, "Rally for War: choose an occupied enemy battlefield")?;
    for _ in 0..3 {
        g.token(c.pi, Cid::named("Recruit"), d, false, false);
    }
    if let Dest::Bf(i) = d {
        g.contest(c.pi, i);
    }
    Ok(())
}
fn packmaster(g: &mut Game, c: &mut Ctx) -> R<()> {
    // the top card of each opponent's deck; choose one, recycle the rest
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
            prompt: "Drakehound Packmaster: choose a card to banish and play".into(),
        })? {
            Ans::Mode(k) => k.min(os.len() - 1),
            _ => 0,
        }
    };
    for (j, &oo) in os.iter().enumerate() {
        if j != k {
            let x = g.players[oo].deck.remove(0);
            g.revealed(oo, std::slice::from_ref(&x));
            g.players[oo].deck.push(x);
        }
    }
    let o = os[k];
    let card = g.players[o].deck.remove(0);
    g.log(Some(c.pi), format!("Drakehound Packmaster reveals and banishes {}", def(card.id).name));
    g.revealed(o, std::slice::from_ref(&card));
    if matches!(def(card.id).ctype, CType::Unit | CType::Gear | CType::Spell) {
        h::play_free(g, c.pi, card)
    } else {
        g.players[o].deck.push(card);
        Ok(())
    }
}
fn coalesced(g: &mut Game, c: &mut Ctx) -> R<()> {
    let rs: Vec<Rune> = std::mem::take(&mut g.players[c.pi].runes);
    g.players[c.pi].rune_deck.extend(rs);
    g.channel(c.pi, 4, true);
    g.log(Some(c.pi), "Coalesced Energy: runes recycled, 4 channelled");
    Ok(())
}
fn amplifier_play(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mut opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi).map(|u| u.uid).collect();
    opts.extend(g.players[c.pi].gear.iter().filter(|x| x.ctrl == c.pi && x.uid != c.src).map(|x| x.uid));
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Detonation Amplifier: you may kill another friendly unit or gear to draw 1".into(),
        ai: PickAi::Worst,
    })? {
        let mut cc = c.clone();
        cc.prev = vec![x];
        g.run_eff(&Eff::Kill(O::Prev), &mut cc)?;
        g.draw(c.pi, 1);
    }
    Ok(())
}
fn raider(g: &mut Game, c: &mut Ctx) -> R<()> {
    let en: Vec<u32> = g.units().iter().filter(|u| g.foe(c.pi, u.ctrl)).map(|u| u.uid).collect();
    for x in en {
        g.set_exhausted(x, false);
    }
    Ok(())
}
fn ekko_rev(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.run_eff(&discard(1), c)?;
    if let Some((u, _)) = g.take_unit(c.src) {
        for p in g.players.iter_mut() {
            for e in p.gear.iter_mut() {
                if e.attached == Some(c.src) {
                    e.attached = None;
                    e.at = None;
                }
            }
        }
        g.play_unit_from_effect(u.owner, &Card { uid: u.uid, id: u.orig_id.unwrap_or(u.id) }, Dest::Base);
    }
    Ok(())
}
fn kill_friendly_then(g: &mut Game, c: &mut Ctx, gear_only: bool, then: Eff) -> R<()> {
    let opts: Vec<u32> = if gear_only {
        g.players[c.pi].gear.iter().filter(|x| x.ctrl == c.pi && x.uid != c.src).map(|x| x.uid).collect()
    } else {
        g.units().iter().filter(|u| u.ctrl == c.pi).map(|u| u.uid).collect()
    };
    let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Whirling Twirligig: kill which?".into(),
        ai: PickAi::Worst,
    })?
    else {
        return Ok(());
    };
    let mut cc = c.clone();
    cc.prev = vec![x];
    g.run_eff(&Eff::Kill(O::Prev), &mut cc)?;
    g.run_eff(&then, c)
}
fn iridescent(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    if g.unit(x).is_some_and(|u| u.buff) {
        if let Some(u) = g.unit_mut(x) {
            u.temp += 2;
        }
    } else {
        g.buff_unit(c.pi, x);
    }
    Ok(())
}
fn big_card(g: &Game, c: &Ctx) -> bool {
    let Some(x) = c.it else { return false };
    let id = g.find_card(x).or_else(|| {
        g.chain.iter().find_map(|i| match &i.kind {
            ChainKind::Spell { card, .. } if card.uid == x => Some(card.id),
            _ => None,
        })
    });
    id.is_some_and(|i| def(i).energy >= 7)
}
fn ferryman(g: &mut Game, c: &mut Ctx) -> R<()> {
    let l = g.loc_of(c.src);
    let opts: Vec<u32> =
        g.units().iter().filter(|u| u.ctrl == c.pi && u.uid != c.src && g.loc_of(u.uid) == l).map(|u| u.uid).collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Stoic Ferryman: you may move another unit here to base".into(),
        ai: PickAi::None,
    })? {
        g.move_unit(x, Dest::Base);
    }
    Ok(())
}
fn bloom_draw(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> =
        g.units().iter().filter(|u| u.ctrl == c.pi && !u.exhausted && g.mighty(u)).map(|u| u.uid).collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Invigorating Bloom: exhaust a Mighty unit".into(),
        ai: PickAi::Worst,
    })? {
        g.set_exhausted(x, true);
        g.draw(c.pi, 1);
    }
    Ok(())
}
fn power2_spell(g: &Game, _: &Ctx, x: u32) -> bool {
    g.chain
        .iter()
        .find(|i| i.id == x)
        .is_some_and(|i| matches!(&i.kind, ChainKind::Spell { card, .. } if def(card.id).power >= 2))
}
fn ksante(g: &mut Game, c: &mut Ctx) -> R<()> {
    let l = g.loc_of(c.src);
    let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi && g.loc_of(u.uid) == l).map(|u| u.uid).collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "K'Sante: double a unit's Shield".into(),
        ai: PickAi::Best,
    })? {
        let s = g.unit(x).map(|u| g.shield(u)).unwrap_or(0);
        if s > 0 {
            let mut cc = c.clone();
            cc.prev = vec![x];
            g.run_eff(&Eff::Give(O::Prev, K::Shield(s), Dur::Turn), &mut cc)?;
        }
    }
    Ok(())
}
fn exhausted_count(g: &Game, c: &Ctx) -> i32 {
    g.units().iter().filter(|u| u.ctrl == c.pi && u.exhausted).count() as i32
}
fn mech_f(g: &Game, c: &Ctx, x: u32) -> bool {
    is_mech(g, x) && g.unit(x).is_some_and(|u| u.ctrl == c.pi)
}
fn projectile(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let e = g.gear(x).map(|z| def(z.id).energy).unwrap_or(0);
    g.run_eff(&Eff::Dmg(O::Pick(unit().at_bf().harm()), N::C(e)), c)
}
fn guidebot(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = c.it else { return Ok(()) };
    let id = g.find_card(x).or_else(|| {
        g.chain.iter().find_map(|i| match &i.kind {
            ChainKind::Spell { card, .. } if card.uid == x => Some(card.id),
            _ => None,
        })
    });
    let Some(id) = id else { return Ok(()) };
    let e = def(id).energy;
    if e <= def(c.id).might {
        return Ok(());
    }
    let yes = matches!(
        g.ask(Req::YesNo {
            p: c.pi,
            prompt: format!("Piltovan Guidebot: make my base Might {e} this turn?"),
            card: Some(c.id),
            ai: true
        })?,
        Ans::Bool(true)
    );
    if yes {
        if let Some(u) = g.unit_mut(c.src) {
            u.set_might = Some(e);
        }
    }
    Ok(())
}
fn clocktower_dk(g: &mut Game, c: &mut Ctx) -> R<()> {
    if g.players[c.pi].deck.is_empty() {
        return Ok(());
    }
    let card = g.players[c.pi].deck.remove(0);
    let d = def(card.id);
    let yes = matches!(
        g.ask(Req::YesNo {
            p: c.pi,
            prompt: format!("Clocktower Guardian: play {} (paying only its Power)?", d.name),
            card: Some(card.id),
            ai: true
        })?,
        Ans::Bool(true)
    );
    let k = Cost { power: d.power, dom: d.domain, dom2: d.domains[1], ..Default::default() };
    if yes && matches!(d.ctype, CType::Unit | CType::Gear | CType::Spell) && g.pay_plan(c.pi, &k).is_some() {
        let plan = g.pay_plan(c.pi, &k).unwrap();
        g.apply_pay(c.pi, &plan);
        h::play_free(g, c.pi, card)
    } else {
        g.players[c.pi].banished.push(card);
        Ok(())
    }
}

pub fn add(r: &mut Reg) {
    r.add("Bomb", sc().on(Die, custom(bomb_dies)));
    r.add("Amateur Demolitionist", sc().on(Play, bomb()));
    r.add("Banner of Conquest", sc().stat(Stat::AuraKw(unit().when(deploy_here_mine), K::Assault(1))));
    r.add(
        "Brawl",
        sc().target(tg(unit(), "Give a unit Assault equal to its Might", false))
            .spell(custom(|g, c| {
                if let Some(x) = t(c, 0) {
                    let m = g.unit(x).map(|u| g.might(u).max(0)).unwrap_or(0);
                    let mut cc = c.clone();
                    cc.prev = vec![x];
                    g.run_eff(&Eff::Give(O::Prev, K::Assault(m), Dur::Turn), &mut cc)?;
                }
                Ok(())
            }))
            .ai(AiKind::Pump(3)),
    );
    r.add("Scorched Earth", sc().spell(custom(scorched)).ai(AiKind::Dmg(3)));
    r.add("Rally for War", sc().spell(custom(rally_war)).ai(AiKind::Token));
    r.add("War Scout", sc().on(Play, might(O::Pick(unit()), 2)));
    r.add(
        "Antagonistic Apparatus",
        sc().stat(Stat::EnterReadySelf).on(Play, Eff::Token(Tok::Mech, N::C(1), To::Here, true)),
    );
    r.add(
        "Incorrigible Construct",
        sc().mods(PlayMods {
            show_off: true,
            show_off_q: Some(|d| d.name == "Mech" || d.has_tag("Mech")),
            ..Default::default()
        })
        .on_if(Play, Cond::ShowedOff, Eff::Ready(O::Me)),
    );
    r.add(
        "Lost to the Sands",
        sc().spell(Eff::Choose(vec![
            ("Deal 4 to a unit at a battlefield", dmg(O::Pick(unit().at_bf().harm()), 4)),
            ("Kill a gear", Eff::Kill(O::Pick(gear().harm()))),
        ]))
        .ai(AiKind::Dmg(4)),
    );
    r.add("Coalesced Energy", sc().on(EndTurn, custom(coalesced)));
    r.add("Detonation Amplifier", sc().on(Play, custom(amplifier_play)));
    r.add("Drakehound Packmaster", sc().on(Play, custom(packmaster)));
    r.add("Firebrand Raider", sc().stat(Stat::EnterReadySelf).on(Play, custom(raider)));
    r.add("Mordekaiser, Twice Slain", sc());
    r.add(
        "Ekko, Revolutionary",
        sc().stat(Stat::EnterReadySelf).act_full(
            act("Discard 1: replay me to base", cost().e(1).p(1), custom(ekko_rev))
                .action()
                .when(Cond::Custom(|g, c| !g.players[c.pi].hand.is_empty())),
        ),
    );
    r.add(
        "Whirling Twirligig",
        sc().act("Play a Gold token", cost().t(), Eff::Token(Tok::Gold, N::C(1), To::Base, false))
            .act_full(
                act(
                    "Kill a friendly gear: play a Recruit",
                    cost().t(),
                    custom(|g, c| kill_friendly_then(g, c, true, token(Tok::Recruit, 1, To::Base))),
                )
                .when(Cond::Custom(|g, c| g.players[c.pi].gear.iter().any(|x| x.uid != c.src))),
            )
            .act_full(
                act(
                    "Kill a friendly unit: play a Mech",
                    cost().t(),
                    custom(|g, c| kill_friendly_then(g, c, false, token(Tok::Mech, 1, To::Base))),
                )
                .when(Cond::Exists(unit().friendly())),
            ),
    );
    r.add("Ziggs, Short-Fused", sc().on(Play, bomb()));
    r.add(
        "Consult the Heavens",
        sc().target(tg(unit(), "Give a unit Shield 2", false))
            .spell(seq(vec![Eff::Give(O::T(0), K::Shield(2), Dur::Turn), Eff::Predict(N::C(1))]))
            .ai(AiKind::Pump(2)),
    );
    r.add(
        "Entrenched Boar",
        sc().on(
            Play,
            may(
                "Enter ready (can't move this turn)",
                custom(|g, c| {
                    g.set_exhausted(c.src, false);
                    if let Some(u) = g.unit_mut(c.src) {
                        u.no_move = true;
                    }
                    Ok(())
                }),
            ),
        ),
    );
    r.add(
        "Iridescent Avian",
        sc().act_full(act("Buff a unit (or +2 if buffed)", cost().t(), custom(iridescent)).target(tg(
            unit(),
            "Which unit?",
            false,
        ))),
    );
    r.add(
        "Life from Stone",
        sc().mods(PlayMods { exhaust_friendly: true, ..Default::default() })
            .spell(seq(vec![draw(1), Eff::Channel(N::C(1), true)]))
            .ai(AiKind::Draw),
    );
    r.add("Sanctum Conservator", sc().on_if(YouPlayAny, Cond::Custom(big_card), Eff::Ready(O::Me)));
    r.add("Stoic Ferryman", sc().on(PlayToBf, custom(ferryman)));
    r.add(
        "Hunker Down",
        sc().target(tg(unit().friendly(), "Ready a friendly unit", false))
            .spell(seq(vec![
                Eff::Ready(O::T(0)),
                custom(|g, c| {
                    if let Some(x) = t(c, 0) {
                        if let Some(u) = g.unit_mut(x) {
                            u.no_move = true;
                        }
                    }
                    Ok(())
                }),
                draw(1),
            ]))
            .ai(AiKind::Draw),
    );
    r.add(
        "Invigorating Bloom",
        sc().on(Play, might(O::Pick(unit().friendly()), 3)).act_full(
            act("Exhaust a Mighty unit: draw 1", cost().t(), custom(bloom_draw))
                .when(Cond::Custom(|g, c| g.units().iter().any(|u| u.ctrl == c.pi && !u.exhausted && g.mighty(u)))),
        ),
    );
    r.add("Watchful Curator", sc());
    r.add("Ahri, Confident", sc());
    r.add("Ephemeral Ward", sc().stat(Stat::Aura(unit().friendly(), 2)).on(YouPlayUnit, Eff::Kill(O::Me)));
    r.add(
        "Hush",
        sc().target(tg(spell().when(power2_spell), "Counter a spell with 2+ Power cost", true))
            .spell(Eff::Counter(O::T(0)))
            .ai(AiKind::Counter),
    );
    r.add(
        "Hunting Blind",
        sc().on(Play, Eff::Move(O::MayPick(unit().enemy()), To::Here))
            .stat(Stat::AuraKw(unit().when(deploy_here_mine), K::Shield(2))),
    );
    r.add("K'Sante, Dauntless", sc().on(Attack, custom(ksante)).on(Defend, custom(ksante)));
    r.add(
        "Resplendent Rostrum",
        sc().act("Draw 1, channel 1 exhausted", cost().t(), seq(vec![draw(1), Eff::Channel(N::C(1), true)]))
            .on(Exhausted, might(O::Pick(unit().friendly()), 3)),
    );
    r.add(
        "High Note",
        sc().target(tg(unit(), "Give a unit -Might", true))
            .spell(Eff::Might(O::T(0), N::Custom(|g, c| -exhausted_count(g, c)), Dur::Turn))
            .ai(AiKind::Debuff(2)),
    );
    r.add("Industrious Mechsmith", sc().on(Play, token(Tok::Mech, 1, To::Here)));
    r.add("Mysterious Chronomancer", sc().on(Play, Eff::Predict(N::C(2))));
    r.add(
        "Resource Extractor",
        sc().on_if(
            EndTurn,
            Cond::Custom(|g, c| g.gear(c.src).and_then(|e| e.at).is_some_and(|b| g.bfs[b].ctrl == Some(c.pi))),
            Eff::Token(Tok::Gold, N::C(1), To::Base, false),
        ),
    );
    r.add("Trinket Peddler", sc());
    r.add("Clanging Sentry", sc().stat(Stat::AuraKw(unit().when(mech_f), K::Disarm(1))));
    r.add(
        "Improvised Projectile",
        sc().target(tg(gear().friendly(), "Choose a friendly gear", false))
            .spell(custom(projectile))
            .ai(AiKind::Dmg(3)),
    );
    r.add("Piltovan Guidebot", sc().on(YouPlayAny, custom(guidebot)));
    r.add("Riptide Mage", sc().on(Play, Eff::Might(O::Pick(unit().enemy()), N::C(-3), Dur::Turn)));
    r.add(
        "Supernova",
        sc().target(tg(unit(), "Deal 10 to a unit", true))
            .spell(seq(vec![dmg(O::T(0), 10), draw(2)]))
            .ai(AiKind::Dmg(10)),
    );
    r.add("Gravity Field", sc().on(Die, draw(1)));
    r.add("Kai'Sa, Rebel", sc());
    r.add(
        "Scrutinizing Scope",
        sc().act(
            "Reveal the top card",
            cost().e(1).t(),
            custom(|g, c| {
                if g.players[c.pi].deck.is_empty() {
                    return Ok(());
                }
                let card = g.players[c.pi].deck.remove(0);
                g.log(Some(c.pi), format!("Scrutinizing Scope reveals {}", def(card.id).name));
                g.revealed(c.pi, std::slice::from_ref(&card));
                // the opponent guesses the most common type in the deck
                if def(card.id).ctype == CType::Unit {
                    g.players[c.pi].deck.push(card);
                } else {
                    g.players[c.pi].hand.push(card);
                }
                Ok(())
            }),
        ),
    );
    r.add(
        "Clocktower Guardian",
        sc().on(Play, Eff::Predict(N::C(3))).on(Hold, Eff::Predict(N::C(3))).on(Die, custom(clocktower_dk)),
    );
    r.add("Zero Point Inflection", sc().on(YouPlayAny, draw(2)));
}
