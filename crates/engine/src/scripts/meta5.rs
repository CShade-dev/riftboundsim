//! Meta-cycle cards, batch 5: items 161–198 of `--example metaplan --cards` (Kai'Sa, Ezreal, Rek'Sai, Viktor).

use super::h::{self, t};
use super::Reg;
use crate::cards::{def, CType, Cid};
use crate::game::*;
use crate::script::*;
use When::*;

fn same_loc_unchosen(g: &Game, c: &Ctx, x: u32) -> bool {
    let Some(&a) = c.targets.first() else { return true };
    !c.targets.contains(&x) && a != 0 && g.loc_of(a) == g.loc_of(x)
}
fn frozen(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(bi) = g.bfs.iter().position(|b| b.uid == c.src) else { return Ok(()) };
    let us = h::units_at(g, bi);
    if us.is_empty() {
        return Ok(());
    }
    g.log(Some(c.pi), format!("Frozen Fortress deals 1 to each unit at {}", g.bf_name(bi)));
    for u in us {
        let k = 1 + g.bonus_dmg(u);
        g.deal_damage(u, k);
    }
    Ok(())
}
fn sigil(g: &mut Game, c: &mut Ctx) -> R<()> {
    let p = &mut g.players[c.pi];
    let i = p.runes.iter().position(|r| r.exhausted).or(if p.runes.is_empty() { None } else { Some(0) });
    if let Some(i) = i {
        let r = p.runes.remove(i);
        p.rune_deck.push(r);
        g.log(Some(c.pi), "Sigil of the Storm: a rune is recycled");
    }
    Ok(())
}
fn flourish(g: &mut Game, c: &mut Ctx) -> R<()> {
    if let Some(x) = t(c, 0) {
        g.players[c.pi].death_gold.push(x);
    }
    Ok(())
}
fn the_list_name(g: &mut Game, c: &mut Ctx) -> R<()> {
    // tags from the opponent closest to winning
    let o = g.leader_foe(c.pi);
    let p = &g.players[o];
    let mut tags: Vec<String> = vec![];
    let mut add = |id: Cid| {
        for t in &def(id).tags {
            if !tags.contains(t) {
                tags.push(t.clone());
            }
        }
    };
    for x in p.deck.iter().chain(p.hand.iter()).chain(p.trash.iter()) {
        add(x.id);
    }
    for u in g.units() {
        if u.ctrl == o {
            add(u.id);
        }
    }
    add(p.legend.id);
    if tags.is_empty() {
        return Ok(());
    }
    // the legend's champion tag first: it's the likeliest to matter
    let lt = def(p.legend.id).tags.first().cloned();
    if let Some(lt) = lt {
        if let Some(i) = tags.iter().position(|t| *t == lt) {
            let x = tags.remove(i);
            tags.insert(0, x);
        }
    }
    tags.truncate(12);
    let Ans::Mode(i) = g.ask(Req::Mode { p: c.pi, options: tags.clone(), prompt: "The List: name a tag".into() })?
    else {
        return Ok(());
    };
    let tag = tags[i.min(tags.len() - 1)].clone();
    g.log(Some(c.pi), format!("The List names {tag}"));
    g.named_tag.insert(c.src, tag);
    Ok(())
}
fn has_named_tag(g: &Game, c: &Ctx, x: u32) -> bool {
    let Some(tag) = g.named_tag.get(&c.src) else { return false };
    g.unit(x).is_some_and(|u| def(u.id).has_tag(tag))
}
fn bilgewater(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mut hit = vec![];
    for _ in 0..2 {
        let opts: Vec<u32> =
            g.units().iter().map(|u| u.uid).filter(|&u| !hit.contains(&u) && g.can_choose(c.pi, u)).collect();
        let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p: c.pi,
            options: opts,
            optional: true,
            prompt: "Bilgewater Tracker: deal 1 to a unit (skip when done)".into(),
            ai: PickAi::Theirs,
        })?
        else {
            break;
        };
        hit.push(x);
    }
    for x in hit {
        let k = 1 + g.bonus_dmg(x);
        g.log(Some(c.pi), format!("Bilgewater Tracker deals {k} to {}", g.name_of(x)));
        g.deal_damage(x, k);
    }
    Ok(())
}
fn highest_might(g: &Game, c: &Ctx) -> i32 {
    g.units().iter().filter(|u| u.ctrl == c.pi).map(|u| g.might(u).max(0)).max().unwrap_or(0)
}
fn time_warp(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.players[c.pi].extra_turns += 1;
    let s = g.sv(c.pi, "take");
    g.log(Some(c.pi), format!("Time Warp: {s} a turn after this one"));
    Ok(())
}
fn breach(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let Some((u, loc)) = g.take_unit(x) else { return Ok(()) };
    g.log(Some(c.pi), format!("Temporal Breach banishes {}", def(u.id).name));
    if u.is_token() {
        return Ok(());
    }
    for p in g.players.iter_mut() {
        for gg in p.gear.iter_mut() {
            if gg.attached == Some(x) {
                gg.attached = None;
                gg.at = None;
            }
        }
    }
    let dest = match loc {
        Loc::Bf(i) => Dest::Bf(i),
        _ => Dest::Base,
    };
    g.play_unit_from_effect(u.owner, &Card { uid: u.uid, id: u.orig_id.unwrap_or(u.id) }, dest);
    Ok(())
}
fn empyrean(g: &mut Game, c: &mut Ctx) -> R<()> {
    // Show Off is automatic: the engine reveals the highest-Power card you could show.
    let n = g.players[c.pi].hand.iter().map(|x| def(x.id).power).max().unwrap_or(0).max(0) as usize;
    if n > 0 {
        g.predict(c.pi, n)?;
    }
    g.draw(c.pi, 2);
    Ok(())
}
fn poster(g: &mut Game, c: &mut Ctx) -> R<()> {
    if h::pay_opt(g, c, 1, 0, 0, "pay 1 to play a Recruit to your base")? {
        g.token(c.pi, Cid::named("Recruit"), Dest::Base, false, false);
    }
    Ok(())
}
fn gear_here(g: &Game, c: &Ctx) -> bool {
    c.bf.is_some() && g.gear(c.src).and_then(|x| x.at) == c.bf
}
fn reksai(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    if g.players[pi].legend.exhausted || g.players[pi].deck.is_empty() {
        return Ok(());
    }
    let yes = matches!(
        g.ask(Req::YesNo {
            p: pi,
            prompt: "Rek'Sai: exhaust to reveal the top 2 cards?".into(),
            card: Some(c.id),
            ai: true
        })?,
        Ans::Bool(true)
    );
    if !yes {
        return Ok(());
    }
    g.peek_hooks(pi)?;
    g.set_exhausted(c.src, true);
    let n = g.players[pi].deck.len().min(2);
    let mut top: Vec<Card> = g.players[pi].deck.drain(..n).collect();
    let names: Vec<&str> = top.iter().map(|x| def(x.id).name).collect();
    g.log(Some(pi), format!("Rek'Sai reveals {}", names.join(", ")));
    g.revealed(pi, &top.clone());
    // banish one, then play it (its cost is paid; see RULINGS.md)
    let opts: Vec<u32> = top
        .iter()
        .filter(|x| {
            let d = def(x.id);
            matches!(d.ctype, CType::Unit | CType::Gear | CType::Spell)
                && g.pay_plan(pi, &g.base_cost(pi, x.id, false, false)).is_some()
        })
        .map(|x| x.uid)
        .collect();
    if !opts.is_empty() {
        if let Ans::Uid(Some(x)) =
            g.ask_card(pi, opts, true, "Rek'Sai: you may banish one and play it (paying its cost)", &top)?
        {
            if let Some(i) = top.iter().position(|y| y.uid == x) {
                let card = top.remove(i);
                let cost = g.base_cost(pi, card.id, false, false);
                if let Some(plan) = g.pay_plan(pi, &cost) {
                    g.apply_pay(pi, &plan);
                }
                h::play_free(g, pi, card)?;
            }
        }
    }
    g.players[pi].deck.extend(top);
    Ok(())
}
fn swimmer(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mut opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi && u.uid != c.src).map(|u| u.uid).collect();
    opts.extend(g.players[c.pi].gear.iter().filter(|x| x.ctrl == c.pi).map(|x| x.uid));
    if opts.is_empty() {
        return Ok(());
    }
    let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Shimmering Swimmer: you may kill a friendly unit or gear to deal 2 to a unit".into(),
        ai: PickAi::Worst,
    })?
    else {
        return Ok(());
    };
    let mut cc = c.clone();
    cc.prev = vec![x];
    g.run_eff(&Eff::Kill(O::Prev), &mut cc)?;
    g.run_eff(&Eff::Dmg(O::Pick(unit()), N::C(2)), c)
}
fn decree(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.players[c.pi].decree = true;
    g.log(Some(c.pi), "Imperial Decree: units that take damage this turn are killed");
    Ok(())
}
fn not_recruit(_: &Game, c: &Ctx) -> bool {
    def(Cid(c.x as u16)).name != "Recruit"
}

pub fn add(r: &mut Reg) {
    r.add("Thousand-Tailed Watcher", sc().on(Play, Eff::MinusMight(O::Each(unit().enemy()), N::C(3))));
    let up_to = |p| Tg { optional: true, ..tg(unit().when(same_loc_unchosen), p, true) };
    r.add(
        "Bellows Breath",
        sc().target(tg(unit(), "Deal 1 to a unit", true))
            .target(up_to("You may deal 1 to another unit at the same location"))
            .target(up_to("You may deal 1 to a third unit there"))
            .spell(seq(vec![dmg(O::T(0), 1), dmg(O::T(1), 1), dmg(O::T(2), 1)]))
            .ai(AiKind::Dmg(1)),
    );
    r.add("Void Gate", sc().stat(Stat::BonusDamageHere));
    r.add(
        "Wages of Pain",
        sc().target(tg(unit().at_bf(), "Deal 3 to a unit at a battlefield", true))
            .spell(seq(vec![dmg(O::T(0), 3), Eff::Token(Tok::Gold, N::C(1), To::Base, false)]))
            .ai(AiKind::Dmg(3)),
    );
    r.add("Frozen Fortress", sc().on(Begin, custom(frozen)));
    r.add(
        "Treasure Trove",
        sc().on(Die, seq(vec![draw(1), Eff::Channel(N::C(1), true)])).act(
            "Kill this",
            cost().p(1).t(),
            Eff::Kill(O::Me),
        ),
    );
    r.add("Sigil of the Storm", sc().on(ConquerHere, custom(sigil)));
    r.add(
        "Ezreal, Prodigal Explorer",
        sc().act_full(
            act("Draw 1", cost().t(), draw(1)).reaction().when(Cond::Custom(|g, c| g.players[c.pi].enemy_chosen >= 2)),
        ),
    );
    r.add(
        "Deadly Flourish",
        sc().target(tg(unit().enemy(), "Deal 3 to an enemy unit", true))
            .spell(seq(vec![custom(flourish), dmg(O::T(0), 3)]))
            .ai(AiKind::Dmg(3)),
    );
    r.add(
        "Bewitching Spirit",
        sc().on(
            Play,
            Eff::Choose(vec![
                ("Your opponent discards 1", Eff::Discard(P::Opp, N::C(1))),
                ("You discard 1", discard(1)),
            ]),
        ),
    );
    r.add(
        "The List",
        sc().on(Play, custom(the_list_name)).act_full(
            act("-2 Might to a unit with the named tag", cost().t(), might(O::T(0), -2)).target(tg(
                unit().when(has_named_tag),
                "Choose a unit with the named tag",
                true,
            )),
        ),
    );
    r.add("Falling Star", sc().target(tg(unit(), "Deal 3 to a unit", true)).spell(dmg(O::T(0), 3)).ai(AiKind::Dmg(3)));
    r.add("Bilgewater Tracker", sc().on(Play, custom(bilgewater)));
    r.add(
        "Hextech Ray",
        sc().target(tg(unit().at_bf(), "Deal 3 to a unit at a battlefield", true))
            .spell(dmg(O::T(0), 3))
            .ai(AiKind::Dmg(3)),
    );
    r.add(
        "Sky Splitter",
        sc().stat(Stat::CostLess(N::Custom(highest_might)))
            .target(tg(unit().at_bf(), "Deal 5 to a unit at a battlefield", true))
            .spell(dmg(O::T(0), 5))
            .ai(AiKind::Dmg(5)),
    );
    r.add("Lecturing Yordle", sc().on(Play, draw(1)));
    r.add("Time Warp", sc().stat(Stat::BanishSelf).spell(custom(time_warp)));
    r.add("Plundering Poro", sc().on(Conquer, Eff::Token(Tok::Gold, N::C(1), To::Base, false)));
    r.add("Brittle Steel", sc().target(tg(gear(), "Choose a gear to kill", true)).spell(Eff::Kill(O::T(0))));
    r.add(
        "Temporal Breach",
        sc().target(tg(unit(), "Choose a unit to banish and replay", false)).spell(custom(breach)),
    );
    r.add(
        "The Empyrean",
        sc().mods(PlayMods { show_off: true, ..Default::default() }).on_if(Play, Cond::ShowedOff, custom(empyrean)),
    );
    r.add("Long Sword", sc());
    let bird = token(Tok::Bird, 1, To::Base);
    r.add("Carrion Dredger", sc().on(Die, bird.clone()));
    r.add("Concert Poster", sc().on(Play, custom(poster)).on_if(YouConquer, Cond::Custom(gear_here), custom(poster)));
    r.add("Hunting Dog", sc().on(Die, bird));
    r.add("Faithful Manufactor", sc().on(Play, token(Tok::Recruit, 1, To::Here)));
    r.add("The Candlelit Sanctum", sc().on(ConquerHere, Eff::Predict(N::C(2))));
    r.add("Undertitan", sc().on(Play, Eff::Might(O::Each(unit().friendly().other()), N::C(2), Dur::Turn)));
    r.add("Rek'Sai, Void Burrower", sc().on(YouConquer, custom(reksai)));
    r.add("Shimmering Swimmer", sc().on(Play, custom(swimmer)));
    r.add(
        "Ruined Monastery",
        sc().on(
            ConquerHere,
            may("Discard 1 and channel 1 rune exhausted", seq(vec![discard(1), Eff::Channel(N::C(1), true)])),
        ),
    );
    r.add("Honest Broker", sc().on(Die, Eff::Token(Tok::Gold, N::C(1), To::Base, false)));
    r.add("Imperial Decree", sc().spell(custom(decree)));
    r.add("Viktor, Leader", sc().on_if(FriendlyDies, Cond::Custom(not_recruit), token(Tok::Recruit, 1, To::Base)));
}
