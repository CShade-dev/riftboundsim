//! Meta-cycle cards, batch 1: the first 49 cards of `--example metaplan --cards`
//! (the Riven deck plus the cards most decks share).

use super::h::{self, t};
use super::Reg;
use crate::cards::{def, CType};
use crate::game::*;
use crate::script::*;
use When::*;

fn switcheroo(g: &mut Game, c: &mut Ctx) -> R<()> {
    let (Some(a), Some(b)) = (t(c, 0), t(c, 1)) else { return Ok(()) };
    let (Some(ua), Some(ub)) = (g.unit(a), g.unit(b)) else { return Ok(()) };
    let (ma, mb) = (g.might(ua), g.might(ub));
    if let Some(u) = g.unit_mut(a) {
        u.temp += mb - ma;
    }
    if let Some(u) = g.unit_mut(b) {
        u.temp += ma - mb;
    }
    g.log(Some(c.pi), format!("Switcheroo: {} and {} swap Mights ({ma} ↔ {mb})", g.name_of(a), g.name_of(b)));
    Ok(())
}
fn scuttle(g: &mut Game, c: &mut Ctx) -> R<()> {
    let o = g.pick_opp(c.pi, "to reveal their hand (Scuttle Crab)")?;
    let names: Vec<&str> = g.players[o].hand.iter().map(|x| def(x.id).name).collect();
    let s = g.poss(o);
    g.log(
        Some(c.pi),
        format!("Scuttle Crab: {s} hand is {}", if names.is_empty() { "empty".to_string() } else { names.join(", ") }),
    );
    g.reveal_facedown[c.pi] = true;
    Ok(())
}
fn reckless_draw(g: &mut Game, c: &mut Ctx) -> R<()> {
    if h::pay_opt(g, c, 0, 1, 0, "pay 1 Chaos power to draw 1")? {
        g.draw(c.pi, 1);
    }
    Ok(())
}
fn en_garde(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let Some(loc) = g.loc_of(x) else { return Ok(()) };
    let alone = g.units().iter().filter(|u| u.ctrl == c.pi && g.loc_of(u.uid) == Some(loc)).count() == 1;
    if alone {
        if let Some(u) = g.unit_mut(x) {
            u.temp += 1;
        }
    }
    Ok(())
}
fn baron(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pit = crate::cards::Cid::named("Baron Pit");
    let bi = match g.bfs.iter().position(|b| b.id == pit) {
        Some(i) => i,
        None => {
            let uid = g.uid();
            g.bfs.push(Battlefield {
                uid,
                id: pit,
                ctrl: None,
                contested: None,
                units: vec![],
                facedown: None,
                facedown2: None,
            });
            g.log(Some(c.pi), "Baron Nashor: the Baron Pit is added to the board");
            g.bfs.len() - 1
        }
    };
    if let Some((u, _)) = g.take_unit(c.src) {
        g.put_unit(u, Dest::Bf(bi));
        g.contest(c.pi, bi);
    }
    Ok(())
}
fn bedeviling(g: &mut Game, c: &mut Ctx) -> R<()> {
    let bi = h::pick_bf(g, c.pi, "Bedeviling Stranger: choose a battlefield")?;
    if g.bfs[bi].units.len() < 4 {
        return Ok(());
    }
    let opts: Vec<u32> = g.bfs[bi]
        .units
        .iter()
        .filter(|u| g.foe(c.pi, u.ctrl))
        .map(|u| u.uid)
        .filter(|&u| g.can_choose(c.pi, u))
        .collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Bedeviling Stranger: you may return an enemy unit there to its owner's hand".into(),
        ai: PickAi::Theirs,
    })? {
        g.bounce(x);
    }
    Ok(())
}
fn vex_stun(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = c.it else { return Ok(()) };
    if let Some(u) = g.unit_mut(x) {
        u.stunned = true;
        u.no_move = true;
    }
    g.log(Some(c.pi), format!("Vex, Apathetic stuns {} (it can't move this turn)", g.name_of(x)));
    Ok(())
}
fn tideturner(g: &mut Game, c: &mut Ctx) -> R<()> {
    let here = g.loc_of(c.src);
    let opts: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| u.ctrl == c.pi && u.uid != c.src && g.loc_of(u.uid) != here)
        .map(|u| u.uid)
        .collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Tideturner: you may swap places with a unit you control at another location".into(),
        ai: PickAi::None,
    })? {
        h::swap_places(g, c.src, x);
    }
    Ok(())
}
fn rampage(g: &mut Game, c: &mut Ctx) -> R<()> {
    if let (Some(a), Some(b)) = (t(c, 0), t(c, 1)) {
        h::fight(g, a, b);
    }
    Ok(())
}
fn edge_of_night(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| u.ctrl == c.pi && c.bf.is_none_or(|b| g.loc_of(u.uid) == Some(Loc::Bf(b))))
        .map(|u| u.uid)
        .collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Edge of Night: attach to a unit you control here".into(),
        ai: PickAi::Mine,
    })? {
        g.attach(c.src, x);
    }
    Ok(())
}
fn emperors_divide(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mut bf: Option<usize> = None;
    // (each unit once: one that can't go to base, e.g. next to a Minotaur Reckoner, stays put and
    // would otherwise be offered forever)
    let mut done: Vec<u32> = vec![];
    loop {
        let opts: Vec<u32> = g
            .units()
            .iter()
            .filter(|u| {
                u.ctrl == c.pi
                    && !done.contains(&u.uid)
                    && match (h::bf_of(g, u.uid), bf) {
                        (Some(b), Some(x)) => b == x,
                        (Some(_), None) => true,
                        _ => false,
                    }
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
            prompt: "Emperor's Divide: move a friendly unit at that battlefield to base (skip when done)".into(),
            ai: PickAi::Mine,
        })?
        else {
            break;
        };
        bf = h::bf_of(g, x);
        done.push(x);
        g.move_unit(x, Dest::Base);
    }
    Ok(())
}
fn abandon(g: &mut Game, c: &mut Ctx) -> R<()> {
    if let Some(x) = t(c, 0) {
        if let Some(i) = g.chain.iter().position(|it| it.id == x) {
            let item = g.chain.remove(i);
            g.log(Some(c.pi), format!("Abandon counters {}: it returns to its owner's hand", item.name));
            if let ChainKind::Spell { card, .. } = item.kind {
                g.players[item.pi].hand.push(card);
            }
        }
    }
    g.predict(c.pi, 1)
}
fn vex_legend(g: &mut Game, c: &mut Ctx) -> R<()> {
    if g.obj(c.src).is_none_or(|o| o.2) {
        return Ok(());
    }
    let yes = matches!(
        g.ask(Req::YesNo { p: c.pi, prompt: "Vex, Gloomist: exhaust to draw 1?".into(), card: Some(c.id), ai: true })?,
        Ans::Bool(true)
    );
    if yes {
        g.set_exhausted(c.src, true);
        g.draw(c.pi, 1);
        let s = g.sv(c.pi, "draw");
        g.log(Some(c.pi), format!("Vex, Gloomist: {s} 1"));
    }
    Ok(())
}
fn heron(g: &mut Game, c: &mut Ctx) -> R<()> {
    let p = &mut g.players[c.pi];
    p.next_less = p.next_less.max(2);
    p.next_less_a = p.next_less_a.max(2);
    g.log(Some(c.pi), "Astral Heron: the next card costs [2][A][A] less");
    Ok(())
}
fn kharox(g: &mut Game, c: &mut Ctx) -> R<()> {
    // the opponent chosen for the Burn just before (Eff::Burn asked); the one closest to winning otherwise
    let o = g.last_opp.filter(|&o| g.foe(c.pi, o)).unwrap_or_else(|| g.leader_foe(c.pi));
    let opts: Vec<u32> = g.players[o].trash.iter().filter(|x| def(x.id).ctype == CType::Unit).map(|x| x.uid).collect();
    if opts.is_empty() {
        return Ok(());
    }
    let yes = matches!(
        g.ask(Req::YesNo {
            p: c.pi,
            prompt: "Kharox: play a unit from their trash, ignoring its cost?".into(),
            card: Some(c.id),
            ai: true
        })?,
        Ans::Bool(true)
    );
    if !yes {
        return Ok(());
    }
    if let Ans::Uid(Some(x)) = g.ask_card(c.pi, opts, false, "Kharox: choose a unit in their trash to play", &[])? {
        if let Some((_, card)) = h::take_from_trash(g, x) {
            h::play_free(g, c.pi, card)?;
        }
    }
    Ok(())
}
fn seat_of_power(g: &Game, c: &Ctx) -> i32 {
    g.bfs.iter().enumerate().filter(|(i, b)| Some(*i) != c.bf && b.ctrl == Some(c.pi)).count() as i32
}
fn sabotage(g: &mut Game, c: &mut Ctx) -> R<()> {
    let o = g.pick_opp(c.pi, "to reveal their hand (Sabotage)")?;
    let names: Vec<&str> = g.players[o].hand.iter().map(|x| def(x.id).name).collect();
    g.log(
        Some(c.pi),
        format!(
            "Sabotage: {} hand is {}",
            g.poss(o),
            if names.is_empty() { "empty".to_string() } else { names.join(", ") }
        ),
    );
    let opts: Vec<u32> = g.players[o].hand.iter().filter(|x| def(x.id).ctype != CType::Unit).map(|x| x.uid).collect();
    if let Ans::Uid(Some(x)) = g.ask_card(c.pi, opts, false, "Sabotage: choose a non-unit card to recycle", &[])? {
        if let Some(i) = g.players[o].hand.iter().position(|y| y.uid == x) {
            let card = g.players[o].hand.remove(i);
            g.log(Some(c.pi), format!("Sabotage recycles {}", def(card.id).name));
            g.players[o].deck.push(card);
        }
    }
    Ok(())
}
fn tornado(g: &mut Game, c: &mut Ctx) -> R<()> {
    let here = g.loc_of(c.src);
    let opts: Vec<u32> = g
        .all_objects()
        .into_iter()
        .filter(|&o| {
            o != c.src
                && g.loc_of(o) == here
                && g.obj(o).is_some_and(|(id, ctrl, _)| ctrl == c.pi && def(id).kw.empower.is_some())
                && !g.is_empowered(o)
        })
        .collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Tornado Warrior: you may empower something here (until end of turn)".into(),
        ai: PickAi::Mine,
    })? {
        let mut cc = c.clone();
        g.run_eff(&Eff::Empower(O::Prev), &mut Ctx { prev: vec![x], ..cc.clone() })?;
        g.players[c.pi].disempower.push(x);
        cc.prev = vec![x];
    }
    Ok(())
}
fn good_stuff_here(g: &Game, c: &Ctx) -> bool {
    g.gear(c.src).and_then(|x| x.at) == c.bf && c.bf.is_some()
}

pub fn add(r: &mut Reg) {
    r.add(
        "Defy",
        sc().target(tg(
            spell().cost_max(4).power_max(1),
            "Choose a spell to counter (cost 4 or less, 1 Power or less)",
            true,
        ))
        .spell(Eff::Counter(O::T(0))),
    );
    r.add("Discipline", sc().target(tg(unit(), "Choose a unit", false)).spell(seq(vec![might(O::T(0), 2), draw(1)])));
    r.add(
        "Star-Crossed",
        sc().target(tg(unit().friendly(), "Choose a friendly unit", false))
            .target(tg(unit().enemy(), "Choose an enemy unit", true))
            .spell(seq(vec![Eff::Bounce(O::T(0)), Eff::Bounce(O::T(1))]))
            .ai(AiKind::Bounce),
    );
    r.add(
        "Switcheroo",
        sc().target(tg(unit().at_bf(), "Choose a unit at a battlefield", false))
            .target(tg(unit().same_as_t0(), "Choose another unit at the same battlefield", false))
            .spell(custom(switcheroo)),
    );
    r.add("Scuttle Crab", sc().on(Play, draw(1)).on(Die, seq(vec![custom(scuttle), Eff::Xp(N::C(1))])));
    r.add(
        "Battle Preparations",
        sc().mods(PlayMods { show_off: true, show_off_q: Some(|d| d.ctype == CType::Gear), ..Default::default() })
            .target(tg(unit(), "Choose a unit", false))
            .spell(seq(vec![might(O::T(0), 2), iff(Cond::ShowedOff, Eff::ReadyRunes(N::C(2)))]))
            .ai(AiKind::Pump(2)),
    );
    r.add(
        "Reckless Innovator",
        sc().on(
            Exhausted,
            Eff::Choose(vec![
                ("Play an exhausted Gold token", token(Tok::Gold, 1, To::Base)),
                ("Pay 1 Chaos power to draw 1", custom(reckless_draw)),
            ]),
        ),
    );
    r.add("Hunters' Circle", sc()); // cost reduction: Game::circle_discount
    r.add(
        "En Garde",
        sc().target(tg(unit().friendly(), "Choose a friendly unit", false))
            .spell(seq(vec![might(O::T(0), 1), custom(en_garde)]))
            .ai(AiKind::Pump(2)),
    );
    r.add(
        "Baron Nashor",
        sc().on(Play, custom(baron)).stat(Stat::Untargetable).stat(Stat::Aura(unit().friendly().other(), 2)),
    );
    r.add("Bedeviling Stranger", sc().on(Play, custom(bedeviling)));
    r.add("Sneaky Deckhand", sc().stat(Stat::PlayToOpenBf));
    r.add("Rakelstake", sc().tr(trig(PlayHere, Eff::Predict(N::C(1))).once()));
    r.add("Up from the Deep", sc().spell(token(Tok::Tentacle, 2, To::Base)).ai(AiKind::Token));
    r.add(
        "Ki Burst",
        sc().mods(PlayMods { exhaust_friendly: true, ..Default::default() })
            .target(tg(unit(), "Choose a unit to stun", true))
            .spell(Eff::Stun(O::T(0))),
    );
    r.add(
        "Riven, Deserter",
        sc().on(OtherFriendlyExhausted, might(O::Me, 1)).act_full(
            act("Ready a unit", cost().exf(), Eff::Ready(O::T(0))).once().target(tg(
                unit().friendly(),
                "Ready which unit?",
                false,
            )),
        ),
    );
    r.add("Riven, The Exile", sc().stat(Stat::EnterReady(unit().friendly().at_bf())));
    r.add("Blade of the Exile", sc());
    r.add("Vex, Apathetic", sc().on_if(OppPlaysUnit, Cond::AtBf, custom(vex_stun)));
    r.add("Tideturner", sc().on(Play, custom(tideturner)));
    r.add("Rengar, Trophy Hunter", sc());
    r.add(
        "Rampage",
        sc().mods(PlayMods { extra_power: 1, ..Default::default() })
            .target(tg(unit().friendly(), "Choose a friendly unit", false))
            .target(tg(unit().enemy(), "Choose an enemy unit", true))
            .spell(seq(vec![iff(Cond::Paid, might(O::T(0), 2)), custom(rampage)]))
            .ai(AiKind::Dmg(3)),
    );
    r.add("Edge of Night", sc().on(PlayFromHidden, custom(edge_of_night)));
    r.add("Boots of Swiftness", sc());
    r.add(
        "Evelynn, Entrancing",
        sc().on_if(PlayFromHidden, Cond::MyTurn, Eff::Move(O::MayPick(unit().enemy().not_here()), To::Here)),
    );
    r.add("Startipped Peak", sc().on(HoldHere, may("Channel 1 rune exhausted", Eff::Channel(N::C(1), true))));
    r.add(
        "Pyke, Returned",
        sc().tr(trig(EnemyDies, Eff::Token(Tok::Gold, N::C(1), To::Base, false)).once().cond(Cond::AtBf)),
    );
    r.add("Bandle Scouts' Academy", sc().on(HideHere, Eff::Token(Tok::Gold, N::C(1), To::Base, false)));
    r.add("Ember Monk", sc().on(YouPlayHidden, might(O::Me, 2)));
    r.add(
        "Ocean Drake",
        sc().stat(Stat::PlayToOpenBf).on(
            Play,
            Eff::Bounce(O::MayPick(unit().when(|g, _, id| g.unit(id).is_some_and(|u| !def(u.id).has_tag("Dragon"))))),
        ),
    );
    r.add(
        "Hold 'Em",
        sc().stat(Stat::CostLess(N::Custom(|g, c| if g.players[c.pi].bf_plays > 0 { 2 } else { 0 })))
            .target(tg(unit(), "Choose a unit", false))
            .spell(might(O::T(0), 3))
            .ai(AiKind::Pump(3)),
    );
    r.add(
        "Gutter Guardian",
        sc().mods(PlayMods { show_off: true, show_off_q: Some(|d| d.hidden), ..Default::default() }).on_if(
            Play,
            Cond::ShowedOff,
            Eff::AddPower(N::C(1)),
        ),
    );
    r.add(
        "Evelynn, Agony's Embrace",
        sc().tr(trig(YouPlayHidden, seq(vec![draw(1), iff(Cond::NotMyTurn, discard(1))])).once()),
    );
    r.add(
        "Back Off",
        sc().target(tg(unit(), "Choose a unit to stun", true))
            .spell(seq(vec![Eff::Stun(O::T(0)), iff(Cond::FromHand, draw(1))]))
            .ai(AiKind::Stun),
    );
    r.add("Tornado Warrior", sc().on(PlayFromHidden, custom(tornado)));
    r.add(
        "The Good Stuff",
        sc().on(Play, seq(vec![discard(1), draw(3)])).on_if(YouHold, Cond::Custom(good_stuff_here), Eff::Bounce(O::Me)),
    );
    r.add(
        "Blitzcrank, Impassive",
        sc().on(PlayToBf, Eff::Move(O::MayPick(unit().enemy().not_here()), To::Here)).on(Hold, Eff::Bounce(O::Me)),
    );
    r.add("Emperor's Divide", sc().spell(custom(emperors_divide)).ai(AiKind::Flee));
    r.add(
        "Janna, Savior",
        sc().on(
            Play,
            seq(vec![
                Eff::Heal(O::Each(unit().friendly().here())),
                Eff::Move(O::MayPick(unit().enemy().here()), To::Base),
            ]),
        ),
    );
    r.add(
        "Abandon",
        sc().target(tg(spell(), "Choose a spell to counter", true)).spell(custom(abandon)).ai(AiKind::Counter),
    );
    r.add("Vex, Gloomist", sc().on(YouHold, custom(vex_legend)));
    r.add("Steel Paws", sc().stat(Stat::Might(7, Cond::Empowered)));
    r.add(
        "Astral Heron",
        sc().on_if(YouPlayAny, Cond::Custom(|g, c| g.players[c.pi].played == 1 && g.at_bf_pub(c.src)), custom(heron)),
    );
    r.add("Kharox", sc().on(Empowered, seq(vec![Eff::Burn(P::Opp, N::C(3)), custom(kharox)])));
    r.add(
        "Charm",
        sc().target(tg(unit().enemy(), "Choose an enemy unit to move", true)).spell(Eff::Move(O::T(0), To::ChooseLoc)),
    );
    r.add("Punch First", sc().target(tg(unit(), "Choose a unit", false)).spell(might(O::T(0), 5)).ai(AiKind::Pump(5)));
    r.add("Seat of Power", sc().on(ConquerHere, Eff::Draw(P::You, N::Custom(seat_of_power))));
    r.add("First Mate", sc().on(Play, Eff::Ready(O::Pick(unit().friendly().other()))));
    r.add("Sabotage", sc().spell(custom(sabotage)));
}
