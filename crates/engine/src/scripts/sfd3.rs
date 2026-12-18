//! Spiritforged, part 3: Order, legends, signature cards and battlefields (SFD-164 – SFD-219).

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
fn altar(g: &mut Game, c: &mut Ctx) -> R<()> {
    if g.gear(c.src).is_none_or(|x| x.exhausted) {
        return Ok(());
    }
    let yes = matches!(
        g.ask(Req::YesNo {
            p: c.pi,
            prompt: "Altar of Memories: exhaust to draw 1, then put a card from hand on top of your deck?".into(),
            card: Some(c.id),
            ai: true
        })?,
        Ans::Bool(true)
    );
    if !yes {
        return Ok(());
    }
    g.set_exhausted(c.src, true);
    g.draw(c.pi, 1);
    let opts: Vec<u32> = g.players[c.pi].hand.iter().map(|x| x.uid).collect();
    if let Ans::Uid(Some(x)) =
        g.ask_card(c.pi, opts, false, "Altar of Memories: put a card from your hand on top of your deck", &[])?
    {
        if let Some(i) = g.players[c.pi].hand.iter().position(|y| y.uid == x) {
            let card = g.players[c.pi].hand.remove(i);
            g.players[c.pi].deck.insert(0, card);
        }
    }
    Ok(())
}
/// Reveal the top 2; you may banish one and play it for `less` Energy less. `rest_to_hand`: draw the others (else recycle).
fn reveal_two_play(g: &mut Game, c: &mut Ctx, who: &str, less: i32, rest_to_hand: bool, here: bool) -> R<()> {
    let pi = c.pi;
    g.peek_hooks(pi)?;
    let n = g.players[pi].deck.len().min(2);
    let mut top: Vec<Card> = g.players[pi].deck.drain(..n).collect();
    let names: Vec<&str> = top.iter().map(|x| def(x.id).name).collect();
    g.log(Some(pi), format!("{who} reveals {}", names.join(", ")));
    g.revealed(pi, &top.clone());
    let cost_of = |g: &Game, id| {
        let mut k = g.base_cost(pi, id, false, false);
        k.energy = (k.energy - less).max(0);
        k
    };
    let opts: Vec<u32> = top
        .iter()
        .filter(|x| {
            matches!(def(x.id).ctype, CType::Unit | CType::Gear | CType::Spell)
                && g.pay_plan(pi, &cost_of(g, x.id)).is_some()
        })
        .map(|x| x.uid)
        .collect();
    if let Ans::Uid(Some(x)) = g.ask_card(pi, opts, true, format!("{who}: you may banish one and play it"), &top)? {
        if let Some(i) = top.iter().position(|y| y.uid == x) {
            let card = top.remove(i);
            let k = cost_of(g, card.id);
            if let Some(plan) = g.pay_plan(pi, &k) {
                g.apply_pay(pi, &plan);
            }
            match (here, g.loc_of(c.src), def(card.id).ctype) {
                (true, Some(Loc::Bf(b)), CType::Unit) => g.play_unit_from_effect(pi, &card, Dest::Bf(b)),
                _ => h::play_free(g, pi, card)?,
            }
        }
    }
    if rest_to_hand {
        g.players[pi].hand.extend(top);
    } else {
        g.players[pi].deck.extend(top);
    }
    Ok(())
}
fn jax_attach(g: &mut Game, c: &mut Ctx, attached: bool) -> R<()> {
    let opts: Vec<u32> = g.players[c.pi]
        .gear
        .iter()
        .filter(|e| e.ctrl == c.pi && def(e.id).equipment && e.attached.is_some() == attached)
        .map(|e| e.uid)
        .collect();
    let Ans::Uid(Some(e)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Jax: choose an Equipment".into(),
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
        prompt: "Jax: attach it to which unit?".into(),
        ai: PickAi::Best,
    })? {
        g.attach(e, u);
    }
    Ok(())
}
fn has_equip(g: &Game, c: &Ctx, attached: bool) -> bool {
    g.players[c.pi].gear.iter().any(|e| e.ctrl == c.pi && def(e.id).equipment && e.attached.is_some() == attached)
}
fn arcane_shift(g: &mut Game, c: &mut Ctx) -> R<()> {
    if let Some(x) = t(c, 0) {
        if let Some((u, _)) = g.take_unit(x) {
            for p in g.players.iter_mut() {
                for e in p.gear.iter_mut() {
                    if e.attached == Some(x) {
                        e.attached = None;
                        e.at = None;
                    }
                }
            }
            if !u.is_token() {
                h::play_free(g, u.owner, Card { uid: u.uid, id: u.orig_id.unwrap_or(u.id) })?;
            }
        }
    }
    g.run_eff(&dmg(O::Pick(unit().enemy().at_bf()), 3), c)
}
fn takeover(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    g.run_eff(&Eff::Control(O::T(0)), c)?;
    g.set_exhausted(x, false);
    g.players[c.pi].borrowed.push(x);
    Ok(())
}
fn riposte(g: &mut Game, c: &mut Ctx) -> R<()> {
    let (Some(u), Some(s)) = (t(c, 0), t(c, 1)) else { return Ok(()) };
    let e = g
        .chain
        .iter()
        .find(|i| i.id == s)
        .and_then(|i| match &i.kind {
            ChainKind::Spell { card, .. } => Some(def(card.id).energy),
            _ => None,
        })
        .unwrap_or(0);
    g.run_eff(&Eff::Counter(O::T(1)), c)?;
    if let Some(x) = g.unit_mut(u) {
        x.temp += e;
    }
    Ok(())
}
fn dais(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(bi) = g.bfs.iter().position(|b| b.uid == c.src) else { return Ok(()) };
    let opts: Vec<u32> = g.bfs[bi].units.iter().filter(|u| u.ctrl == c.pi).map(|u| u.uid).collect();
    if opts.is_empty() || !h::pay_opt(g, c, 1, 0, 0, "pay 1 and return a unit here to play a Sand Soldier")? {
        return Ok(());
    }
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Emperor's Dais: return which unit to hand?".into(),
        ai: PickAi::Worst,
    })? {
        g.bounce(x);
        g.token(c.pi, crate::cards::Cid::named("Sand Soldier"), Dest::Bf(bi), false, false);
    }
    Ok(())
}
fn ravenbloom(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.peek_hooks(c.pi)?;
    if g.players[c.pi].deck.is_empty() {
        return Ok(());
    }
    let card = g.players[c.pi].deck.remove(0);
    g.log(Some(c.pi), format!("Ravenbloom Conservatory reveals {}", def(card.id).name));
    g.revealed(c.pi, std::slice::from_ref(&card));
    if def(card.id).ctype == CType::Spell {
        g.players[c.pi].hand.push(card);
    } else {
        g.players[c.pi].deck.push(card);
    }
    Ok(())
}
fn papertree(g: &mut Game, _c: &mut Ctx) -> R<()> {
    for p in 0..g.players.len() {
        g.channel(p, 1, true);
    }
    Ok(())
}

pub fn add(r: &mut Reg) {
    r.add(
        "Rally the Troops",
        sc().spell(seq(vec![
            custom(|g, c| {
                g.players[c.pi].rally = true;
                Ok(())
            }),
            draw(1),
        ]))
        .ai(AiKind::Draw),
    );
    r.add("Vanguard Armory", sc().act("Play three Recruits", cost().t(), token(Tok::Recruit, 3, To::Base)));
    r.add("Altar of Memories", sc().on(FriendlyDies, custom(altar)));
    r.add("Rek'Sai, Swarm Queen", sc().on(Attack, custom(|g, c| reveal_two_play(g, c, "Rek'Sai", 0, false, true))));
    r.add("Renata Glasc, Industrialist", sc());
    r.add("Sacred Shears", sc());
    r.add("Soraka, Wanderer", sc().stat(Stat::Grant(K::Backline, Cond::Custom(|_, _| true))));
    r.add("Trove Golem", sc().on(Play, Eff::Token(Tok::Gold, N::C(4), To::Base, false)));
    r.add("Blade of the Ruined King", sc());
    r.add("Corina Veraza", sc().on(MoveToBf, token(Tok::Recruit, 3, To::Here)));
    r.add("Rumble, Mechanized Menace", sc().stat(Stat::AuraKw(unit().when(mech_f), K::Shield(1))));
    r.add("Danger Zone", sc().spell(Eff::Might(O::Each(unit().when(mech_f)), N::C(1), Dur::Turn)).ai(AiKind::PumpAll));
    r.add("Draven, Glorious Executioner", sc().on(YouWinCombat, draw(1)));
    r.add("Spinning Axe", sc());
    r.add("Void Rush", sc().spell(custom(|g, c| reveal_two_play(g, c, "Void Rush", 2, true, false))).ai(AiKind::Draw));
    r.add("Forgefire Cape", sc());
    r.add("Rabadon's Deathcrown", sc());
    r.add("Shurelya's Requiem", sc().on(Play, Eff::Ready(O::Each(unit().friendly()))));
    r.add(
        "Jax, Grandmaster at Arms",
        sc().act_full(
            act("Attach a detached Equipment", cost().e(1).t(), custom(|g, c| jax_attach(g, c, false)))
                .when(Cond::Custom(|g, c| has_equip(g, c, false))),
        )
        .act_full(
            act("Move an attached Equipment", cost().t(), custom(|g, c| jax_attach(g, c, true)))
                .when(Cond::Custom(|g, c| has_equip(g, c, true))),
        ),
    );
    r.add(
        "Counter Strike",
        sc().target(tg(unit(), "Prevent the next damage to a unit", false))
            .spell(seq(vec![
                custom(|g, c| {
                    if let Some(x) = t(c, 0) {
                        g.players[c.pi].ward.push((x, i32::MAX));
                    }
                    Ok(())
                }),
                draw(1),
            ]))
            .ai(AiKind::Draw),
    );
    r.add(
        "Arcane Shift",
        sc().stat(Stat::BanishSelf)
            .target(tg(unit().friendly(), "Banish and replay a friendly unit", false))
            .spell(custom(arcane_shift))
            .ai(AiKind::Dmg(3)),
    );
    r.add(
        "Hostile Takeover",
        sc().target(tg(unit().enemy().at_bf(), "Take control of an enemy unit at a battlefield", true))
            .spell(custom(takeover))
            .ai(AiKind::Kill),
    );
    r.add("On the Hunt", sc().spell(Eff::Ready(O::Each(unit().friendly()))));
    r.add(
        "Riposte",
        sc().target(tg(unit().friendly(), "Choose a friendly unit", false))
            .target(tg(spell(), "Counter which spell?", true))
            .spell(custom(riposte))
            .ai(AiKind::Counter),
    );
    r.add("Emperor's Dais", sc().on(ConquerHere, custom(dais)));
    r.add("Forgotten Monument", sc());
    r.add(
        "Power Nexus",
        sc().on(
            HoldHere,
            custom(|g, c| {
                if h::pay_opt(g, c, 0, 0, 4, "pay 4 Power to score 1 point")? {
                    g.run_eff(&Eff::Score(N::C(1)), c)?;
                }
                Ok(())
            }),
        ),
    );
    r.add("Ravenbloom Conservatory", sc().on(DefendHere, custom(ravenbloom)));
    r.add("The Papertree", sc().on(HoldHere, custom(papertree)));
}
