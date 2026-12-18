//! Meta-cycle cards, batch 3: items 84–120 of `--example metaplan --cards`.

use super::h::{self, t};
use super::Reg;
use crate::cards::{def, CType};
use crate::game::*;
use crate::script::*;
use When::*;

/// Play a card from your trash ignoring its Energy cost (Power still paid). `q` filters what qualifies.
pub(super) fn play_from_trash_power_only(
    g: &mut Game,
    pi: usize,
    q: fn(&crate::cards::CardDef) -> bool,
    prompt: &str,
) -> R<Option<u32>> {
    let opts: Vec<u32> = g.players[pi].trash.iter().filter(|x| q(def(x.id))).map(|x| x.uid).collect();
    let opts: Vec<u32> = opts
        .into_iter()
        .filter(|&u| {
            let d = def(g.players[pi].trash.iter().find(|x| x.uid == u).unwrap().id);
            g.pay_plan(pi, &Cost { power: d.power, dom: d.domain, dom2: d.domains[1], ..Default::default() }).is_some()
        })
        .collect();
    if opts.is_empty() {
        return Ok(None);
    }
    let Ans::Uid(Some(x)) = g.ask_card(pi, opts, true, prompt, &[])? else { return Ok(None) };
    let Some((_, card)) = h::take_from_trash(g, x) else { return Ok(None) };
    let d = def(card.id);
    if let Some(plan) =
        g.pay_plan(pi, &Cost { power: d.power, dom: d.domain, dom2: d.domains[1], ..Default::default() })
    {
        g.apply_pay(pi, &plan);
    }
    h::play_free(g, pi, card)?;
    Ok(Some(x))
}

fn thrill(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let Some((u, _)) = g.take_unit(x) else { return Ok(()) };
    let owner = u.owner;
    g.log(Some(c.pi), format!("Thrill of the Hunt banishes {}", def(u.id).name));
    let bi = h::pick_bf(g, owner, "Thrill of the Hunt: play it to which battlefield?")?;
    let card = Card { uid: u.uid, id: u.orig_id.unwrap_or(u.id) };
    g.play_unit_from_effect(owner, &card, Dest::Bf(bi));
    g.contest(owner, bi);
    Ok(())
}
fn recycle_me_if_hidden(g: &mut Game, c: &mut Ctx) -> R<()> {
    if !c.from_hidden {
        return Ok(());
    }
    if let Some((u, _)) = g.take_unit(c.src) {
        g.log(Some(c.pi), format!("{} is recycled", def(u.id).name));
        g.players[u.owner].deck.push(Card { uid: u.uid, id: u.orig_id.unwrap_or(u.id) });
    }
    Ok(())
}
fn hard_bargain(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let Some(o) = g.chain.iter().find(|it| it.id == x).map(|it| it.pi) else { return Ok(()) };
    let cost = Cost { energy: 2, ..Default::default() };
    if g.pay_plan(o, &cost).is_some() {
        let yes = matches!(
            g.ask(Req::YesNo {
                p: o,
                prompt: "Hard Bargain: pay 2 to keep your spell?".into(),
                card: Some(c.id),
                ai: true
            })?,
            Ans::Bool(true)
        );
        if yes {
            let plan = g.pay_plan(o, &cost).unwrap();
            g.apply_pay(o, &plan);
            let s = g.sv(o, "pay");
            g.log(Some(o), format!("{s} 2 for Hard Bargain"));
            return Ok(());
        }
    }
    g.run_eff(&Eff::Counter(O::T(0)), c)
}
fn harrowing(g: &mut Game, c: &mut Ctx) -> R<()> {
    play_from_trash_power_only(
        g,
        c.pi,
        |d| d.ctype == CType::Unit,
        "The Harrowing: play a unit from your trash (paying only its Power)",
    )
    .map(|_| ())
}
fn matriarch(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let opts: Vec<u32> = g.players[pi]
        .trash
        .iter()
        .filter(|x| {
            let d = def(x.id);
            d.ctype == CType::Unit && d.energy <= 3 && d.power <= 1
        })
        .map(|x| x.uid)
        .collect();
    if opts.is_empty() {
        return Ok(());
    }
    if let Ans::Uid(Some(x)) = g.ask_card(
        pi,
        opts,
        true,
        "Tail-Cloaked Matriarch: you may play a unit (cost 3 or less, 1 Power or less) from your trash to base",
        &[],
    )? {
        if let Some((_, card)) = h::take_from_trash(g, x) {
            g.log(Some(pi), format!("Tail-Cloaked Matriarch plays {} from the trash", def(card.id).name));
            g.play_unit_from_effect(pi, &card, Dest::Base);
        }
    }
    Ok(())
}
fn kennen_assault(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.players[c.pi].legend.empowered = false;
    let Some(x) = t(c, 0) else { return Ok(()) };
    g.run_eff(&Eff::Give(O::T(0), K::Assault(2), Dur::Turn), c)?;
    g.log(Some(c.pi), format!("Kennen disempowers to give {} Assault 2", g.name_of(x)));
    Ok(())
}
fn lightning_rush(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let n = g.players[pi].deck.len().min(3);
    let top: Vec<Card> = g.players[pi].deck.drain(..n).collect();
    let mut rest = top.clone();
    if !top.is_empty() {
        let opts: Vec<u32> = top.iter().map(|x| x.uid).collect();
        if let Ans::Uid(Some(x)) =
            g.ask_card(pi, opts, true, "Lightning Rush: choose a card to draw (the rest go to your trash)", &top)?
        {
            if let Some(i) = rest.iter().position(|y| y.uid == x) {
                let card = rest.remove(i);
                g.players[pi].hand.push(card);
            }
        }
    }
    let names: Vec<&str> = rest.iter().map(|x| def(x.id).name).collect();
    if !names.is_empty() {
        g.log(Some(pi), format!("Lightning Rush trashes {}", names.join(", ")));
    }
    g.players[pi].trash.extend(rest);
    Ok(())
}
/// Not So Fast: an enemy spell or ability that chooses a friendly unit or gear.
fn chooses_friendly(g: &Game, c: &Ctx, x: u32) -> bool {
    g.chain
        .iter()
        .find(|it| it.id == x)
        .is_some_and(|it| it.pi != c.pi && it.targets.iter().any(|&t| g.obj(t).is_some_and(|o| o.1 == c.pi)))
}
fn abandoned_hall(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(bi) = g.bfs.iter().position(|b| b.uid == c.src) else { return Ok(()) };
    let opts: Vec<u32> = g.bfs[bi].units.iter().filter(|u| u.ctrl == c.pi).map(|u| u.uid).collect();
    if opts.is_empty() {
        return Ok(());
    }
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Abandoned Hall: you may give a unit you control here +1 Might this turn".into(),
        ai: PickAi::Mine,
    })? {
        if let Some(u) = g.unit_mut(x) {
            u.temp += 1;
        }
    }
    Ok(())
}
fn in_combat(g: &Game, c: &Ctx) -> bool {
    g.unit(c.src).is_some_and(|u| g.role_of(u, None).is_some())
}
fn offer(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let Some(ctrl) = g.gear(x).map(|gg| gg.ctrl) else { return Ok(()) };
    g.kill_gear(x);
    let mut cc = c.clone();
    cc.pi = ctrl;
    g.run_eff(&Eff::Token(Tok::Gold, N::C(1), To::Base, false), &mut cc)
}
fn irelia_ready(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = c.it else { return Ok(()) };
    if g.players[c.pi].legend.exhausted || g.unit(x).is_none_or(|u| !u.exhausted) {
        return Ok(());
    }
    if h::pay_opt(g, c, 0, 0, 1, &format!("exhaust and pay 1 Power to ready {}", g.name_of(x)))? {
        g.set_exhausted(c.src, true);
        g.set_exhausted(x, false);
    }
    Ok(())
}
fn irelia_conquer(g: &mut Game, c: &mut Ctx) -> R<()> {
    if !g.players[c.pi].legend.exhausted {
        return Ok(());
    }
    if h::pay_opt(g, c, 1, 0, 0, "pay 1 to ready Irelia")? {
        g.set_exhausted(c.src, false);
    }
    Ok(())
}
fn three_gear(g: &Game, c: &Ctx) -> bool {
    g.players[c.pi].gear.len() >= 3
}
fn acceptable_losses(g: &mut Game, c: &mut Ctx) -> R<()> {
    for k in 0..2 {
        let p = (c.pi + k) % 2;
        let opts: Vec<u32> = g.players[p].gear.iter().filter(|x| x.ctrl == p).map(|x| x.uid).collect();
        if opts.is_empty() {
            continue;
        }
        if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p,
            options: opts,
            optional: false,
            prompt: "Acceptable Losses: kill one of your gear".into(),
            ai: PickAi::Worst,
        })? {
            let n = g.name_of(x);
            g.kill_gear(x);
            g.log(Some(p), format!("Acceptable Losses: {n} is killed"));
        }
    }
    Ok(())
}
fn diana(g: &mut Game, c: &mut Ctx) -> R<()> {
    if !h::pay_opt(g, c, 1, 0, 0, "pay 1 to Predict, then reveal the top card")? {
        return Ok(());
    }
    g.predict(c.pi, 1)?;
    let Some(top) = g.players[c.pi].deck.first().cloned() else { return Ok(()) };
    let d = def(top.id);
    g.log(Some(c.pi), format!("Diana reveals {}", d.name));
    g.revealed(c.pi, std::slice::from_ref(&top));
    if d.ctype == CType::Spell {
        g.draw(c.pi, 1);
    }
    Ok(())
}
fn hwei(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    g.draw(pi, 1);
    let before: Vec<u32> = g.players[pi].trash.iter().map(|x| x.uid).collect();
    g.run_eff(&discard(1), c)?;
    let Some(card) = g.players[pi].trash.iter().find(|x| !before.contains(&x.uid)).cloned() else { return Ok(()) };
    match def(card.id).ctype {
        CType::Spell => g.draw(pi, 1),
        CType::Gear => g.run_eff(&Eff::ReadyRunes(N::C(2)), c)?,
        CType::Unit => {
            if let Some(u) = g.unit_mut(c.src) {
                u.temp += 3;
            }
        }
        _ => {}
    }
    Ok(())
}

pub fn add(r: &mut Reg) {
    r.add("Inferna", sc());
    r.add("Grim Apothecary", sc().on(Play, Eff::Bounce(O::MayPick(unit().friendly().at_bf()))));
    r.add(
        "Pyke, Dockside Butcher",
        sc().mods(PlayMods { extra_power: 1, ..Default::default() }).on_if(
            Play,
            Cond::Paid,
            seq(vec![Eff::Ready(O::Me), might(O::Me, 2)]),
        ),
    );
    r.add("Nidalee, Cat Form", sc().on(WinCombat, draw(1)));
    r.add("Rengar, Pridestalker", sc().on(YouPlayUnit, might(O::Pick(unit()), 1)));
    r.add(
        "Thrill of the Hunt",
        sc().target(tg(unit().friendly(), "Choose a friendly unit to banish and replay", false)).spell(custom(thrill)),
    );
    r.add("Elnuk Herd", sc().on(Play, seq(vec![might(O::Pick(unit().friendly()), 3), custom(recycle_me_if_hidden)])));
    r.add(
        "Hard Bargain",
        sc().target(tg(spell(), "Choose a spell to counter unless its controller pays 2", true))
            .spell(custom(hard_bargain))
            .ai(AiKind::Counter),
    );
    r.add(
        "Ride the Wind",
        sc().target(tg(unit().friendly(), "Choose a friendly unit", false))
            .spell(seq(vec![Eff::Move(O::T(0), To::ChooseLoc), Eff::Ready(O::T(0))])),
    );
    r.add("Ezreal, Prodigy", sc().on(Play, seq(vec![discard(1), draw(2)])));
    r.add("The Harrowing", sc().spell(custom(harrowing)));
    r.add(
        "Seal of Discord",
        sc().act_full(
            act(
                "Add 1 Chaos Power",
                cost().t(),
                custom(|g, c| {
                    g.players[c.pi].pool_dom.push(crate::cards::Dom::Chaos);
                    Ok(())
                }),
            )
            .mana(),
        ),
    );
    r.add("Last Rites", sc());
    r.add("Minefield", sc().on(ConquerHere, Eff::Burn(P::You, N::C(2))));
    r.add("Tail-Cloaked Matriarch", sc().on(Empowered, custom(matriarch)));
    r.add(
        "Kennen, Heart of the Tempest",
        sc().on(YouPlayNotFromHand, Eff::Empower(O::Me)).act_full(
            act("Disempower: give a unit Assault 2", cost().t(), custom(kennen_assault))
                .action()
                .when(Cond::Empowered)
                .target(tg(unit(), "Give which unit Assault 2?", false)),
        ),
    );
    r.add("Lightning Rush", sc().spell(custom(lightning_rush)).ai(AiKind::Draw));
    r.add("Shadow Temple", sc().on(HoldHere, Eff::Burn(P::You, N::C(3))));
    r.add(
        "Not So Fast",
        sc().target(tg(
            spell_or_ability().when(chooses_friendly),
            "Choose an enemy spell or ability that chooses your unit or gear",
            true,
        ))
        .spell(Eff::Counter(O::T(0)))
        .ai(AiKind::Counter),
    );
    r.add("Guardian Angel", sc());
    r.add("Abandoned Hall", sc().on(YouPlaySpell, custom(abandoned_hall)));
    r.add("Akali, Silent", sc().stat(Stat::UntargetableUnless(Cond::Custom(in_combat))).on(MoveToBf, might(O::Me, 2)));
    r.add("An Offer You Can't Refuse", sc().target(tg(gear(), "Choose a gear to kill", true)).spell(custom(offer)));
    r.add(
        "Rebuke",
        sc().target(tg(unit().at_bf(), "Choose a unit at a battlefield", true))
            .spell(Eff::Bounce(O::T(0)))
            .ai(AiKind::Bounce),
    );
    r.add("Irelia, Fervent", sc().on(Chosen, might(O::Me, 1)).on(Readied, might(O::Me, 1)));
    r.add("Treasure Hunter", sc().on(Move, Eff::Token(Tok::Gold, N::C(1), To::Base, false)));
    r.add(
        "Irelia, Blade Dancer",
        sc().on(YouChooseFriendly, custom(irelia_ready)).on(YouConquer, custom(irelia_conquer)),
    );
    r.add(
        "Defiant Dance",
        sc().target(tg(unit(), "Choose a unit to get +2", false))
            .target(tg(unit().when(|_, c, x| c.targets.first() != Some(&x)), "Choose another unit to get -2", true))
            .spell(seq(vec![might(O::T(0), 2), might(O::T(1), -2)]))
            .ai(AiKind::Pump(2)),
    );
    r.add("Rockfall Path", sc().stat(Stat::NoPlayHere));
    r.add("Patched Porobot", sc().on_if(Play, Cond::Custom(three_gear), draw(1)));
    r.add(
        "Eclipse",
        sc().target(tg(unit(), "Choose a unit to get -4", true))
            .spell(seq(vec![might(O::T(0), -4), Eff::Predict(N::C(1))]))
            .ai(AiKind::Debuff(4)),
    );
    r.add("Dredge Up", sc().spell(draw(1)).ai(AiKind::Draw));
    r.add("Acceptable Losses", sc().spell(custom(acceptable_losses)));
    let flee = Eff::Move(O::MayPick(unit().friendly().at_bf()), To::Base);
    r.add("Flash", sc().spell(seq(vec![flee.clone(), flee])).ai(AiKind::Flee));
    r.add("Diana, Lunari", sc().on(ShowdownHere, custom(diana)));
    r.add("Hwei, Brooding Painter", sc().on(Move, custom(hwei)));
}
