//! Origins, part 2: Mind, Body and Chaos (OGN-100 – OGN-205 not already scripted).

use super::h::{self, t};
use super::Reg;
use crate::cards::{def, CType, Dom};
use crate::game::*;
use crate::script::*;
use When::*;

fn replay_to_base(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let Some((u, _)) = g.take_unit(x) else { return Ok(()) };
    for p in g.players.iter_mut() {
        for gg in p.gear.iter_mut() {
            if gg.attached == Some(x) {
                gg.attached = None;
                gg.at = None;
            }
        }
    }
    g.log(Some(c.pi), format!("{} is banished and played again", def(u.id).name));
    if u.is_token() {
        return Ok(());
    }
    g.play_unit_from_effect(u.owner, &Card { uid: u.uid, id: u.orig_id.unwrap_or(u.id) }, Dest::Base);
    Ok(())
}
fn retreat_rune(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let owner = g.unit(x).map(|u| u.owner).unwrap_or(c.pi);
    g.bounce(x);
    g.channel(owner, 1, true);
    Ok(())
}
fn ava(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> = g.players[c.pi].hand.iter().filter(|x| def(x.id).hidden).map(|x| x.uid).collect();
    if opts.is_empty() || !h::pay_opt(g, c, 0, 1, 0, "pay 1 Power to play a Hidden card from hand for free")? {
        return Ok(());
    }
    if let Ans::Uid(Some(x)) = g.ask_card(c.pi, opts, false, "Ava Achiever: play which Hidden card?", &[])? {
        if let Some(i) = g.players[c.pi].hand.iter().position(|y| y.uid == x) {
            let card = g.players[c.pi].hand.remove(i);
            if def(card.id).ctype == CType::Unit {
                let dest = match g.loc_of(c.src) {
                    Some(Loc::Bf(b)) => Dest::Bf(b),
                    _ => Dest::Base,
                };
                g.log(Some(c.pi), format!("Ava Achiever plays {} here", def(card.id).name));
                g.play_unit_from_effect(c.pi, &card, dest);
            } else {
                h::play_free(g, c.pi, card)?;
            }
        }
    }
    Ok(())
}
fn convergent(g: &mut Game, c: &mut Ctx) -> R<()> {
    let (Some(a), Some(b)) = (t(c, 0), t(c, 1)) else { return Ok(()) };
    let (Some(ua), Some(ub)) = (g.unit(a), g.unit(b)) else { return Ok(()) };
    let d = g.might(ub) - g.might(ua);
    if d > 0 {
        if let Some(u) = g.unit_mut(a) {
            u.temp += d;
        }
    }
    Ok(())
}
fn recycle_trash(g: &mut Game, pi: usize, n: usize) {
    for _ in 0..n {
        if g.players[pi].trash.is_empty() {
            break;
        }
        let c = g.players[pi].trash.remove(0);
        g.players[pi].deck.push(c);
    }
}
fn mundo(g: &mut Game, c: &mut Ctx) -> R<()> {
    recycle_trash(g, c.pi, 3);
    g.log(Some(c.pi), "Dr. Mundo recycles 3 from the trash");
    Ok(())
}
fn ekko(g: &mut Game, c: &mut Ctx) -> R<()> {
    if let Some(i) = g.players[c.pi].trash.iter().position(|x| x.uid == c.src) {
        let card = g.players[c.pi].trash.remove(i);
        g.players[c.pi].deck.push(card);
    }
    for r in g.players[c.pi].runes.iter_mut() {
        r.exhausted = false;
    }
    g.log(Some(c.pi), "Ekko is recycled: runes ready");
    Ok(())
}
fn kaisa_evo(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let pts = g.players[pi].points;
    let opts: Vec<u32> = g.players[pi]
        .trash
        .iter()
        .filter(|x| {
            let d = def(x.id);
            d.ctype == CType::Spell
                && d.energy < pts
                && d.script.spell.is_some()
                && g.pay_plan(pi, &Cost { power: d.power, dom: d.domain, dom2: d.domains[1], ..Default::default() })
                    .is_some()
        })
        .map(|x| x.uid)
        .collect();
    if opts.is_empty() {
        return Ok(());
    }
    let Ans::Uid(Some(x)) =
        g.ask_card(pi, opts, true, "Kai'Sa: you may play a spell from your trash without paying its Energy", &[])?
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
    }
    Ok(())
}
fn malzahar(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mut opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi && u.uid != c.src).map(|u| u.uid).collect();
    opts.extend(g.players[c.pi].gear.iter().filter(|x| x.ctrl == c.pi).map(|x| x.uid));
    let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Malzahar: kill a friendly unit or gear".into(),
        ai: PickAi::Worst,
    })?
    else {
        return Ok(());
    };
    let mut cc = c.clone();
    cc.prev = vec![x];
    g.run_eff(&Eff::Kill(O::Prev), &mut cc)?;
    g.players[c.pi].pool_p += 2;
    Ok(())
}
fn teemo_def(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(l) = g.loc_of(c.src) else { return Ok(()) };
    let opts: Vec<u32> =
        g.units().iter().filter(|u| g.foe(c.pi, u.ctrl) && g.loc_of(u.uid) == Some(l)).map(|u| u.uid).collect();
    let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Teemo: choose an enemy unit here".into(),
        ai: PickAi::Theirs,
    })?
    else {
        return Ok(());
    };
    let n = g.players[c.pi].deck.len().min(5);
    let top: Vec<Card> = g.players[c.pi].deck.drain(..n).collect();
    let k = top.iter().filter(|y| def(y.id).hidden).count() as i32;
    g.log(Some(c.pi), format!("Teemo reveals {} Hidden card(s)", k));
    g.revealed(c.pi, &top.clone());
    g.players[c.pi].deck.extend(top);
    if k > 0 {
        let k = k + g.bonus_dmg(x);
        g.deal_damage(x, k);
    }
    Ok(())
}
fn in_combat(g: &Game, _: &Ctx, x: u32) -> bool {
    g.unit(x).is_some_and(|u| g.role_of(u, None).is_some())
}
fn mobilize(g: &mut Game, c: &mut Ctx) -> R<()> {
    if g.channel(c.pi, 1, true) == 0 {
        g.draw(c.pi, 1);
    }
    Ok(())
}
fn catalyst(g: &mut Game, c: &mut Ctx) -> R<()> {
    if g.channel(c.pi, 2, true) < 2 {
        g.draw(c.pi, 1);
    }
    Ok(())
}
fn kinkou_monk(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mut done = vec![];
    for _ in 0..2 {
        let opts: Vec<u32> = g
            .units()
            .iter()
            .filter(|u| u.ctrl == c.pi && u.uid != c.src && !done.contains(&u.uid))
            .map(|u| u.uid)
            .collect();
        let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p: c.pi,
            options: opts,
            optional: true,
            prompt: "Kinkou Monk: buff another friendly unit".into(),
            ai: PickAi::Mine,
        })?
        else {
            break;
        };
        done.push(x);
        g.buff_unit(c.pi, x);
    }
    Ok(())
}
fn spend_any_buff(g: &mut Game, pi: usize, prompt: &str) -> R<bool> {
    let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == pi && u.buff).map(|u| u.uid).collect();
    if opts.is_empty() {
        return Ok(false);
    }
    if let Ans::Uid(Some(x)) =
        g.ask(Req::PickUnit { p: pi, options: opts, optional: true, prompt: prompt.into(), ai: PickAi::Worst })?
    {
        if let Some(u) = g.unit_mut(x) {
            u.buff = false;
        }
        return Ok(true);
    }
    Ok(false)
}
fn wildclaw(g: &mut Game, c: &mut Ctx) -> R<()> {
    if spend_any_buff(g, c.pi, "Wildclaw Shaman: you may spend a buff to buff and ready me")? {
        g.buff_unit(c.pi, c.src);
        g.set_exhausted(c.src, false);
    }
    Ok(())
}
fn snapvine(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| g.foe(c.pi, u.ctrl) && matches!(g.loc_of(u.uid), Some(Loc::Bf(_))))
        .map(|u| u.uid)
        .filter(|&u| g.can_choose(c.pi, u))
        .collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Carnivorous Snapvine: choose an enemy unit at a battlefield".into(),
        ai: PickAi::Theirs,
    })? {
        h::fight(g, c.src, x);
    }
    Ok(())
}
fn buffed_unit(g: &Game, _: &Ctx, x: u32) -> bool {
    g.unit(x).is_some_and(|u| u.buff)
}
fn mistfall(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = c.it else { return Ok(()) };
    if g.gear(c.src).is_none_or(|m| m.exhausted) || g.unit(x).is_none_or(|u| !u.exhausted) {
        return Ok(());
    }
    if h::pay_opt(g, c, 0, 1, 0, &format!("pay 1 Power and exhaust Mistfall to ready {}", g.name_of(x)))? {
        g.set_exhausted(c.src, true);
        g.set_exhausted(x, false);
    }
    Ok(())
}
fn overt(g: &mut Game, c: &mut Ctx) -> R<()> {
    let us: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi).map(|u| u.uid).collect();
    for &x in &us {
        if g.unit(x).is_some_and(|u| u.buff && u.exhausted) {
            let yes = matches!(
                g.ask(Req::YesNo {
                    p: c.pi,
                    prompt: format!("Overt Operation: spend {}'s buff to ready it?", g.name_of(x)),
                    card: Some(c.id),
                    ai: true
                })?,
                Ans::Bool(true)
            );
            if yes {
                if let Some(u) = g.unit_mut(x) {
                    u.buff = false;
                }
                g.set_exhausted(x, false);
            }
        }
    }
    for x in us {
        g.buff_unit(c.pi, x);
    }
    Ok(())
}
fn aurora(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    g.peek_hooks(pi)?;
    let mut seen = vec![];
    while let Some(card) = (!g.players[pi].deck.is_empty()).then(|| g.players[pi].deck.remove(0)) {
        g.revealed(pi, std::slice::from_ref(&card));
        if def(card.id).ctype == CType::Unit {
            g.players[pi].deck.extend(seen);
            g.log(Some(pi), format!("Dazzling Aurora reveals {}", def(card.id).name));
            return h::play_free(g, pi, card);
        }
        seen.push(card);
    }
    g.players[pi].deck.extend(seen);
    Ok(())
}
fn mf_ready(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mut opts: Vec<u32> =
        g.units().iter().filter(|u| u.ctrl == c.pi && u.exhausted && u.uid != c.src).map(|u| u.uid).collect();
    opts.extend(g.players[c.pi].gear.iter().filter(|x| x.exhausted).map(|x| x.uid));
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Miss Fortune: you may ready something else that's exhausted".into(),
        ai: PickAi::Best,
    })? {
        g.set_exhausted(x, false);
    }
    Ok(())
}
fn sett_spend(g: &mut Game, c: &mut Ctx) -> R<()> {
    if let Some(u) = g.unit_mut(c.src) {
        u.buff = false;
        u.temp += 4;
    }
    Ok(())
}
fn whirlwind(g: &mut Game, c: &mut Ctx) -> R<()> {
    for k in 0..2 {
        let p = (c.pi + 1 + k) % 2;
        let opts: Vec<u32> = g.units().iter().map(|u| u.uid).filter(|&u| g.can_choose(p, u)).collect();
        if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p,
            options: opts,
            optional: true,
            prompt: "Whirlwind: you may return a unit to its owner's hand".into(),
            ai: PickAi::Theirs,
        })? {
            g.bounce(x);
        }
    }
    Ok(())
}
fn kogmaw(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(bi) = c.bf else { return Ok(()) };
    for x in h::units_at(g, bi) {
        let k = 4 + g.bonus_dmg(x);
        g.deal_damage(x, k);
    }
    g.log(Some(c.pi), format!("Kog'Maw deals 4 to all units at {}", g.bf_name(bi)));
    Ok(())
}
fn mindsplitter(g: &mut Game, c: &mut Ctx) -> R<()> {
    let o = g.pick_opp(c.pi, "to reveal their hand (Mindsplitter)")?;
    let names: Vec<&str> = g.players[o].hand.iter().map(|x| def(x.id).name).collect();
    g.log(
        Some(c.pi),
        format!(
            "Mindsplitter: {} hand is {}",
            g.poss(o),
            if names.is_empty() { "empty".into() } else { names.join(", ") }
        ),
    );
    let opts: Vec<u32> = g.players[o].hand.iter().map(|x| x.uid).collect();
    if let Ans::Uid(Some(x)) = g.ask_card(c.pi, opts, false, "Mindsplitter: choose a card for them to discard", &[])? {
        g.discard_specific(o, &[x]);
    }
    Ok(())
}
fn twisted_fate(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    if g.players[pi].rune_deck.is_empty() {
        return Ok(());
    }
    let r = g.players[pi].rune_deck.remove(0);
    let dom = r.dom;
    g.players[pi].rune_deck.push(r);
    g.log(Some(pi), format!("Twisted Fate reveals a {dom:?} rune"));
    match dom {
        Dom::Fury => {
            let Some(l) = g.loc_of(c.src) else { return Ok(()) };
            let en: Vec<u32> =
                g.units().iter().filter(|u| g.foe(pi, u.ctrl) && g.loc_of(u.uid) == Some(l)).map(|u| u.uid).collect();
            if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
                p: pi,
                options: en.clone(),
                optional: false,
                prompt: "Twisted Fate: deal 2 to an enemy unit here (1 to the others)".into(),
                ai: PickAi::Theirs,
            })? {
                for e in en {
                    let k = if e == x { 2 } else { 1 } + g.bonus_dmg(e);
                    g.deal_damage(e, k);
                }
            }
        }
        Dom::Mind => g.draw(pi, 1),
        Dom::Order => g.run_eff(&Eff::Stun(O::Pick(unit().enemy())), c)?,
        _ => {}
    }
    Ok(())
}
fn invert(g: &mut Game, _c: &mut Ctx) -> R<()> {
    for p in 0..g.players.len() {
        let all: Vec<u32> = g.players[p].hand.iter().map(|x| x.uid).collect();
        g.discard_specific(p, &all);
        g.draw(p, 4);
    }
    Ok(())
}
fn possession(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    g.run_eff(&Eff::Control(O::T(0)), c)?;
    g.recall(x);
    Ok(())
}
fn windrider(g: &mut Game, c: &mut Ctx) -> R<()> {
    if g.unit(c.src).is_some_and(|u| u.moves == 3) {
        g.run_eff(&Eff::Score(N::C(1)), c)?;
    }
    Ok(())
}
fn ready_enemy_here(g: &Game, c: &Ctx) -> bool {
    let l = g.loc_of(c.src);
    g.units().iter().any(|u| g.foe(c.pi, u.ctrl) && !u.exhausted && g.loc_of(u.uid) == l)
}

pub fn add(r: &mut Reg) {
    r.add("Gemcraft Seer", sc());
    r.add(
        "Portal Rescue",
        sc().target(tg(unit().friendly(), "Banish and replay a friendly unit", false)).spell(custom(replay_to_base)),
    );
    r.add(
        "Retreat",
        sc().target(tg(unit().friendly(), "Return a friendly unit to hand", false))
            .spell(custom(retreat_rune))
            .ai(AiKind::Flee),
    );
    r.add("Sprite Mother", sc().on(Play, Eff::Token(Tok::Sprite, N::C(1), To::Here, true)));
    r.add("Ava Achiever", sc().on(Attack, custom(ava)));
    r.add(
        "Convergent Mutation",
        sc().target(tg(unit().friendly(), "Choose a friendly unit", false))
            .target(tg(
                unit().friendly().when(|_, c, x| c.targets.first() != Some(&x)),
                "Match the Might of which other friendly unit?",
                false,
            ))
            .spell(custom(convergent))
            .ai(AiKind::Pump(2)),
    );
    r.add(
        "Dr. Mundo, Expert",
        sc().stat(Stat::MightFn(|g, me, _| g.unit(me).map_or(0, |u| g.players[u.ctrl].trash.len() as i32)))
            .on(Begin, custom(mundo)),
    );
    r.add("Ekko, Recurrent", sc().on(Die, custom(ekko)));
    r.add("Kai'Sa, Evolutionary", sc().on(Conquer, custom(kaisa_evo)));
    r.add(
        "Malzahar, Fanatic",
        sc().act_full(act("Kill a friendly unit or gear: add 2 Power", cost().t(), custom(malzahar)).action()),
    );
    r.add("Progress Day", sc().spell(draw(4)).ai(AiKind::Draw));
    r.add(
        "Ahri, Inquisitive",
        sc().on(Attack, Eff::MinusMight(O::Pick(unit().enemy().here()), N::C(2)))
            .on(Defend, Eff::MinusMight(O::Pick(unit().enemy().here()), N::C(2))),
    );
    r.add(
        "Seal of Insight",
        sc().act_full(
            act(
                "Add 1 Mind Power",
                cost().t(),
                custom(|g, c| {
                    g.players[c.pi].pool_dom.push(crate::cards::Dom::Mind);
                    Ok(())
                }),
            )
            .mana(),
        ),
    );
    r.add("Teemo, Strategist", sc().on(Defend, custom(teemo_def)));
    r.add(
        "Unchecked Power",
        sc().spell(seq(vec![Eff::Exhaust(O::Each(unit().friendly())), Eff::Dmg(O::Each(unit().at_bf()), N::C(12))])),
    );
    r.add(
        "Arena Bar",
        sc().act_full(act("Buff an exhausted friendly unit", cost().t(), Eff::Buff(O::T(0))).target(tg(
            unit().friendly().exhausted(),
            "Buff which exhausted unit?",
            false,
        ))),
    );
    r.add(
        "Bilgewater Bully",
        sc().stat(Stat::Grant(K::Ganking, Cond::Custom(|g, c| g.unit(c.src).is_some_and(|u| u.buff)))),
    );
    r.add("Cannon Barrage", sc().spell(Eff::Dmg(O::Each(unit().enemy().when(in_combat)), N::C(2))).ai(AiKind::Dmg(2)));
    r.add("Crackshot Corsair", sc().on(Attack, dmg(O::Pick(unit().enemy().here()), 1)));
    r.add("Dune Drake", sc().on_if(Attack, Cond::Custom(ready_enemy_here), might(O::Me, 2)));
    r.add("Flurry of Blades", sc().spell(Eff::Dmg(O::Each(unit().at_bf()), N::C(1))));
    r.add("Mobilize", sc().spell(custom(mobilize)));
    r.add("Pakaa Cub", sc());
    r.add("Stormclaw Ursine", sc().on(Play, Eff::Channel(N::C(1), true)));
    r.add("Catalyst of Aeons", sc().spell(custom(catalyst)));
    r.add("Cithria of Cloudfield", sc().on(YouPlayUnit, Eff::Buff(O::Me)));
    r.add("Kinkou Monk", sc().on(Play, custom(kinkou_monk)));
    r.add("Mountain Drake", sc());
    r.add("Pirate's Haven", sc().on(YouReadyUnit, might(O::It, 1)));
    r.add(
        "Spoils of War",
        sc().stat(Stat::CostLess(N::Custom(
            |g, c| if g.opps(c.pi).iter().any(|&o| g.players[o].deaths > 0) { 2 } else { 0 },
        )))
        .spell(draw(2))
        .ai(AiKind::Draw),
    );
    r.add(
        "Unyielding Spirit",
        sc().spell(custom(|g, c| {
            g.players[c.pi].prevent_dmg = true;
            g.log(Some(c.pi), "Unyielding Spirit: spell and ability damage is prevented this turn");
            Ok(())
        })),
    );
    r.add(
        "Wallop",
        sc().mods(PlayMods { spend_buff_free: true, ..Default::default() })
            .target(tg(unit(), "Ready a unit", false))
            .spell(Eff::Ready(O::T(0))),
    );
    r.add("Wildclaw Shaman", sc().on(Play, custom(wildclaw)));
    r.add("Anivia, Primal", sc().on(Attack, Eff::Dmg(O::Each(unit().enemy().here()), N::C(3))));
    r.add("Carnivorous Snapvine", sc().on(Play, custom(snapvine)));
    r.add("Lee Sin, Centered", sc().stat(Stat::Aura(unit().friendly().other().here().when(buffed_unit), 2)));
    r.add("Mistfall", sc().on(YouBuff, custom(mistfall)));
    r.add("Overt Operation", sc().spell(custom(overt)).ai(AiKind::PumpAll));
    r.add(
        "Primal Strength",
        sc().target(tg(unit(), "Give a unit +7 Might", false)).spell(might(O::T(0), 7)).ai(AiKind::Pump(7)),
    );
    r.add(
        "Qiyana, Victorious",
        sc().on(
            Conquer,
            Eff::Choose(vec![("Draw 1", draw(1)), ("Channel 1 rune exhausted", Eff::Channel(N::C(1), true))]),
        ),
    );
    r.add(
        "Warwick, Hunter",
        sc().stat(Stat::EnterReadySelf).on(Attack, Eff::Kill(O::Each(unit().enemy().here().damaged()))),
    );
    r.add("Dazzling Aurora", sc().on(EndTurn, custom(aurora)));
    r.add("Miss Fortune, Captain", sc().tr(trig(Move, custom(mf_ready)).once()));
    r.add(
        "Seal of Strength",
        sc().act_full(
            act(
                "Add 1 Body Power",
                cost().t(),
                custom(|g, c| {
                    g.players[c.pi].pool_dom.push(crate::cards::Dom::Body);
                    Ok(())
                }),
            )
            .mana(),
        ),
    );
    r.add(
        "Sett, Brawler",
        sc().on(Play, Eff::Buff(O::Me)).on(Conquer, Eff::Buff(O::Me)).act_full(
            act("Spend my buff: +4 Might", cost(), custom(sett_spend))
                .when(Cond::Custom(|g, c| g.unit(c.src).is_some_and(|u| u.buff))),
        ),
    );
    r.add("Morbid Return", sc().spell(Eff::TrashToHand(|d| d.ctype == CType::Unit, "return a unit to your hand")));
    r.add("Mystic Poro", sc());
    r.add("Sai Scout", sc().stat(Stat::PlayToOpenBf));
    r.add("Shipyard Skulker", sc());
    r.add(
        "Stacked Deck",
        sc().spell(custom(|g, c| super::meta4::look_draw_recycle(g, c.pi, 3, |_| true, "Stacked Deck", "a card")))
            .ai(AiKind::Draw),
    );
    r.add(
        "The Syren",
        sc().act_full(
            act("Move a friendly unit at a battlefield to base", cost().e(1).t(), Eff::Move(O::T(0), To::Base))
                .target(tg(unit().friendly().at_bf(), "Move which unit to base?", false)),
        ),
    );
    r.add("Whirlwind", sc().spell(custom(whirlwind)));
    r.add("Zaunite Bouncer", sc().on(Play, Eff::Bounce(O::Pick(unit().at_bf().other().harm()))));
    r.add("Kayn, Unleashed", sc());
    r.add("Kog'Maw, Caustic", sc().on(Die, custom(kogmaw)));
    r.add("Maddened Marauder", sc().on(Play, Eff::Move(O::Pick(unit().at_bf().harm()), To::Base)));
    r.add("Mindsplitter", sc().on(Play, custom(mindsplitter)));
    r.add("Nocturne, Horrifying", sc());
    r.add(
        "Soulgorger",
        sc().on(
            Play,
            custom(|g, c| {
                super::meta3::play_from_trash_power_only(
                    g,
                    c.pi,
                    |d| d.ctype == CType::Unit,
                    "Soulgorger: you may play a unit from your trash (paying only its Power)",
                )
                .map(|_| ())
            }),
        ),
    );
    r.add("Teemo, Scout", sc().on(Play, might(O::Me, 3)));
    r.add("Twisted Fate, Gambler", sc().on(Attack, custom(twisted_fate)));
    r.add("Invert Timelines", sc().spell(custom(invert)));
    r.add("Jinx, Rebel", sc().on(YouDiscard, seq(vec![Eff::Ready(O::Me), might(O::Me, 1)])));
    r.add(
        "Possession",
        sc().target(tg(unit().enemy().at_bf(), "Take control of an enemy unit", true))
            .spell(custom(possession))
            .ai(AiKind::Kill),
    );
    r.add("Yasuo, Windrider", sc().on(Move, custom(windrider)));
}
