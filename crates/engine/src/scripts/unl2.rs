//! Unleashed, part 2: Mind, Body, Chaos, Order, legends and battlefields (UNL-061 – UNL-219).

use super::h::{self, t};
use super::unl1::{pet_tags, PETS};
use super::Reg;
use crate::cards::{def, CType, Cid};
use crate::game::*;
use crate::script::*;
use When::*;

fn lvl(n: i32) -> Cond {
    Cond::Level(n)
}
fn pay_then(g: &mut Game, c: &mut Ctx, e: i32, prompt: &str, eff: Eff) -> R<()> {
    if h::pay_opt(g, c, e, 0, 0, prompt)? {
        g.run_eff(&eff, c)?;
    }
    Ok(())
}
fn crescent(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<Dest> =
        (0..g.bfs.len()).filter(|&i| g.bfs[i].units.iter().any(|u| g.foe(c.pi, u.ctrl))).map(Dest::Bf).collect();
    if opts.is_empty() {
        return Ok(());
    }
    let Dest::Bf(bi) = g.pick_loc(c.pi, opts, "Crescent Strike: choose a battlefield")? else { return Ok(()) };
    let en: Vec<u32> = g.bfs[bi].units.iter().filter(|u| g.foe(c.pi, u.ctrl)).map(|u| u.uid).collect();
    let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: en.clone(),
        optional: false,
        prompt: "Crescent Strike: deal 4 to which enemy unit (1 to the others)?".into(),
        ai: PickAi::Theirs,
    })?
    else {
        return Ok(());
    };
    for e in en {
        let k = if e == x { 4 } else { 1 } + g.bonus_dmg(e);
        g.deal_damage(e, k);
    }
    Ok(())
}
fn pixie(g: &Game, me: u32, _: u32) -> i32 {
    let (Some(u), Some(l)) = (g.unit(me), g.loc_of(me)) else { return 0 };
    g.units().iter().filter(|v| v.ctrl == u.ctrl && v.temporary && g.loc_of(v.uid) == Some(l)).count() as i32
}
fn my_token(g: &Game, c: &Ctx, x: u32) -> bool {
    g.unit(x).is_some_and(|u| u.ctrl == c.pi && u.is_token())
}
fn masks(g: &mut Game, c: &mut Ctx) -> R<()> {
    let dest = match g.loc_of(c.src) {
        Some(Loc::Bf(b)) => Dest::Bf(b),
        _ => Dest::Base,
    };
    for _ in 0..2 {
        let r = g.token(c.pi, Cid::named("Reflection"), dest, false, true);
        if let Some(u) = g.unit_mut(r) {
            u.id = c.id;
            u.copy = true;
            u.temporary = true;
        }
    }
    Ok(())
}
fn palace_win(g: &mut Game, c: &mut Ctx) -> R<()> {
    let at_bf = g.units().iter().filter(|u| u.ctrl == c.pi && matches!(g.loc_of(u.uid), Some(Loc::Bf(_)))).count();
    if g.players[c.pi].hand.len() == 4 && at_bf == 4 {
        g.set_win(c.pi, "Gutter Palace: exactly 4 cards in hand and 4 units at battlefields".into())?;
    }
    Ok(())
}
fn call_to_battle(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mine: Vec<usize> = (0..g.bfs.len()).filter(|&i| g.bfs[i].ctrl == Some(c.pi)).collect();
    if mine.is_empty() {
        return Ok(());
    }
    let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi && !u.no_move).map(|u| u.uid).collect();
    let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Call to Battle: move a unit you control".into(),
        ai: PickAi::Best,
    })?
    else {
        return Ok(());
    };
    let Dest::Bf(bi) = g.pick_loc(
        c.pi,
        mine.into_iter().map(Dest::Bf).collect(),
        "Call to Battle: to which battlefield you control?",
    )?
    else {
        return Ok(());
    };
    g.move_unit(x, Dest::Bf(bi));
    let o = g.pick_opp(c.pi, "to move a unit there (Call to Battle)")?;
    let theirs: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| u.ctrl == o && g.loc_of(u.uid) != Some(Loc::Bf(bi)) && !u.no_move)
        .map(|u| u.uid)
        .collect();
    if let Ans::Uid(Some(y)) = g.ask(Req::PickUnit {
        p: o,
        options: theirs,
        optional: false,
        prompt: "Call to Battle: move one of your units there".into(),
        ai: PickAi::Best,
    })? {
        g.move_unit(y, Dest::Bf(bi));
    }
    Ok(())
}
fn disposal(g: &mut Game, c: &mut Ctx) -> R<()> {
    // up to 3 cards from opponents' trashes; their owners recycle them
    for _ in 0..3 {
        let opts: Vec<u32> =
            g.opps(c.pi).iter().flat_map(|&o| g.players[o].trash.iter().map(|x| x.uid).collect::<Vec<_>>()).collect();
        let Ans::Uid(Some(x)) =
            g.ask_card(c.pi, opts, true, "Disposal Order: recycle a card from their trash (skip when done)", &[])?
        else {
            break;
        };
        for o in g.opps(c.pi) {
            if let Some(i) = g.players[o].trash.iter().position(|y| y.uid == x) {
                let card = g.players[o].trash.remove(i);
                g.players[o].deck.push(card);
            }
        }
    }
    Ok(())
}
fn challenger(g: &mut Game, c: &mut Ctx) -> R<()> {
    if !super::h::ai_repeat_ok(g, c.pi, c.src) {
        return Ok(());
    }
    let (Some(me), Some(l)) = (g.unit(c.src).map(|u| g.might(u)), g.loc_of(c.src)) else { return Ok(()) };
    let opts: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| g.foe(c.pi, u.ctrl) && g.loc_of(u.uid) == Some(l) && g.might(u) < me)
        .map(|u| u.uid)
        .filter(|&u| g.can_choose(c.pi, u))
        .collect();
    let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Imposing Challenger: you may move a weaker enemy unit here to another battlefield".into(),
        ai: PickAi::Theirs,
    })?
    else {
        return Ok(());
    };
    let opts: Vec<Dest> = (0..g.bfs.len()).filter(|&i| Some(Loc::Bf(i)) != Some(l)).map(Dest::Bf).collect();
    if opts.is_empty() {
        return Ok(());
    }
    let d = g.pick_loc(c.pi, opts, "Move it to which battlefield?")?;
    g.move_unit(x, d);
    Ok(())
}
fn repulse_f(g: &Game, c: &Ctx, x: u32) -> bool {
    g.chain.iter().find(|i| i.id == x).is_some_and(|i| {
        i.pi != c.pi && i.targets.iter().filter(|&&t| g.unit(t).is_some_and(|u| u.ctrl == c.pi)).count() == 1
    })
}
fn stare_down(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let m = g.unit(x).map(|u| g.might(u)).unwrap_or(0);
    let bi = h::pick_bf(g, c.pi, "Stare Down: choose a battlefield")?;
    let en: Vec<u32> =
        g.bfs[bi].units.iter().filter(|u| g.foe(c.pi, u.ctrl) && g.might(u) < m).map(|u| u.uid).collect();
    for e in en {
        g.move_unit(e, Dest::Base);
    }
    g.run_eff(&Eff::Xp(N::C(1)), c)
}
fn elder_dragon(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mut locs: Vec<Loc> = (0..g.bfs.len()).map(Loc::Bf).collect();
    for o in g.opps(c.pi) {
        locs.push(Loc::Base(o));
    }
    for l in locs {
        let opts: Vec<u32> = g
            .units()
            .iter()
            .filter(|u| g.foe(c.pi, u.ctrl) && g.loc_of(u.uid) == Some(l))
            .map(|u| u.uid)
            .filter(|&u| g.can_choose(c.pi, u))
            .collect();
        if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p: c.pi,
            options: opts,
            optional: true,
            prompt: "Elder Dragon: deal 1 to an enemy unit there".into(),
            ai: PickAi::Theirs,
        })? {
            let k = 1 + g.bonus_dmg(x);
            g.deal_damage(x, k);
        }
    }
    Ok(())
}
fn khazix_evo(g: &mut Game, c: &mut Ctx) -> R<()> {
    if g.players[c.pi].xp < 3 {
        return Ok(());
    }
    let Some(l) = g.loc_of(c.src) else { return Ok(()) };
    let opts: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| g.foe(c.pi, u.ctrl) && g.loc_of(u.uid) == Some(l))
        .map(|u| u.uid)
        .filter(|&u| g.can_choose(c.pi, u))
        .collect();
    let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Kha'Zix: you may spend 3 XP to deal my Might to an enemy unit here".into(),
        ai: PickAi::Theirs,
    })?
    else {
        return Ok(());
    };
    if !g.spend_xp(c.pi, 3, "Kha'Zix, Evolving Hunter") {
        return Ok(());
    }
    let m = g.unit(c.src).map(|u| g.might(u).max(0)).unwrap_or(0) + g.bonus_dmg(x);
    g.deal_damage(x, m);
    Ok(())
}
fn isolate(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let Some(Loc::Bf(bi)) = g.loc_of(x) else { return Ok(()) };
    g.move_unit(x, Dest::Base);
    if g.bfs[bi].units.iter().filter(|u| g.foe(c.pi, u.ctrl)).count() == 1 {
        g.draw(c.pi, 1);
    }
    Ok(())
}
fn dread(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    if g.unit(x).is_some_and(|u| u.stunned) {
        g.bounce(x);
        Ok(())
    } else {
        g.run_eff(&Eff::Stun(O::T(0)), c)
    }
}
fn attacking_enemy(g: &Game, c: &Ctx, x: u32) -> bool {
    g.unit(x).is_some_and(|u| g.foe(c.pi, u.ctrl) && g.role_of(u, None) == Some(Role::Att))
}
fn investigator(g: &mut Game, c: &mut Ctx) -> R<()> {
    let o = g.pick_opp(c.pi, "to reveal their hand (Insightful Investigator)")?;
    let names: Vec<&str> = g.players[o].hand.iter().map(|x| def(x.id).name).collect();
    g.log(
        Some(c.pi),
        format!(
            "Insightful Investigator: {} hand is {}",
            g.poss(o),
            if names.is_empty() { "empty".into() } else { names.join(", ") }
        ),
    );
    if g.players[c.pi].xp < 2 {
        return Ok(());
    }
    let opts: Vec<u32> = g.players[o].hand.iter().map(|x| x.uid).collect();
    if let Ans::Uid(Some(x)) =
        g.ask_card(c.pi, opts, true, "Spend 2 XP to make them discard a card (they draw 1)?", &[])?
    {
        if g.spend_xp(c.pi, 2, "Insightful Investigator") {
            g.discard_specific(o, &[x]);
            g.draw(o, 1);
        }
    }
    Ok(())
}
fn sinister(g: &mut Game, c: &mut Ctx) -> R<()> {
    let l = g.loc_of(c.src);
    let opts: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| g.foe(c.pi, u.ctrl) && g.loc_of(u.uid) == l)
        .map(|u| u.uid)
        .filter(|&u| g.can_choose(c.pi, u))
        .collect();
    if opts.is_empty() || !h::pay_opt(g, c, 1, 0, 0, "pay 1 to move an enemy unit here to its base")? {
        return Ok(());
    }
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Sinister Poro: move which unit?".into(),
        ai: PickAi::Theirs,
    })? {
        g.move_unit(x, Dest::Base);
    }
    Ok(())
}
fn skewer(g: &mut Game, c: &mut Ctx) -> R<()> {
    let bi = h::pick_bf(g, c.pi, "Bone Skewer: choose a battlefield")?;
    let o = g.pick_opp(c.pi, "to reveal their hand (Bone Skewer)")?;
    let opts: Vec<u32> = g.players[o].hand.iter().filter(|x| def(x.id).ctype == CType::Unit).map(|x| x.uid).collect();
    let Ans::Uid(Some(x)) = g.ask_card(c.pi, opts, true, "Bone Skewer: choose a unit from their hand", &[])? else {
        return Ok(());
    };
    let Some(i) = g.players[o].hand.iter().position(|y| y.uid == x) else { return Ok(()) };
    let card = g.players[o].hand.remove(i);
    g.play_unit_from_effect(o, &card, Dest::Bf(bi));
    let mut cc = c.clone();
    cc.prev = vec![x];
    g.run_eff(&Eff::Stun(O::Prev), &mut cc)
}
fn heedless(g: &mut Game, c: &mut Ctx) -> R<()> {
    let killed = g.players[c.pi]
        .trash
        .iter()
        .rev()
        .find(|x| def(x.id).ctype == CType::Unit)
        .map(|x| (def(x.id).energy, def(x.id).power, x.uid));
    let Some((e, p, ku)) = killed else { return Ok(()) };
    let opts: Vec<u32> = g.players[c.pi]
        .trash
        .iter()
        .filter(|x| x.uid != ku && def(x.id).ctype == CType::Unit && def(x.id).energy <= e && def(x.id).power <= p)
        .map(|x| x.uid)
        .collect();
    if let Ans::Uid(Some(x)) =
        g.ask_card(c.pi, opts, true, "Heedless Resurrection: play a unit from your trash", &[])?
    {
        if let Some((_, card)) = h::take_from_trash(g, x) {
            h::play_free(g, c.pi, card)?;
        }
    }
    Ok(())
}
fn maduli(g: &mut Game, c: &mut Ctx) -> R<()> {
    let me = g.unit(c.src).map(|u| g.might(u)).unwrap_or(0);
    let opts: Vec<Dest> = (0..g.bfs.len())
        .filter(|&i| {
            let en: Vec<&Unit> = g.bfs[i].units.iter().filter(|u| g.foe(c.pi, u.ctrl)).collect();
            !en.is_empty() && en.iter().map(|u| g.might(u)).sum::<i32>() < me && g.loc_of(c.src) != Some(Loc::Bf(i))
        })
        .map(Dest::Bf)
        .collect();
    if opts.is_empty() {
        return Ok(());
    }
    let d = g.pick_loc(c.pi, opts, "Maduli: move to which battlefield?")?;
    g.move_unit(c.src, d);
    Ok(())
}
fn pigeons(g: &Game, c: &Ctx) -> bool {
    let Some(u) = g.unit(c.src) else { return false };
    if g.role_of(u, None) != Some(Role::Att) {
        return false;
    }
    let l = g.loc_of(c.src);
    g.units().iter().any(|v| v.ctrl == c.pi && v.uid != c.src && g.loc_of(v.uid) == l)
}
fn heroic(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    if let Some(u) = g.unit_mut(x) {
        u.temp += 1;
    }
    let l = g.loc_of(x);
    let opts: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| g.foe(c.pi, u.ctrl) && g.loc_of(u.uid) == l)
        .map(|u| u.uid)
        .filter(|&u| g.can_choose(c.pi, u))
        .collect();
    if let Ans::Uid(Some(e)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Heroic Charge: stun an enemy unit there".into(),
        ai: PickAi::Theirs,
    })? {
        let mut cc = c.clone();
        cc.prev = vec![e];
        g.run_eff(&Eff::Stun(O::Prev), &mut cc)?;
    }
    Ok(())
}
fn not_alone(g: &Game, c: &Ctx) -> bool {
    let at = c.bf.map(Loc::Bf);
    g.units().iter().any(|u| {
        u.ctrl == c.pi
            && u.uid != c.src
            && match at {
                Some(l) => g.loc_of(u.uid) == Some(l),
                None => matches!(g.loc_of(u.uid), Some(Loc::Base(_))),
            }
    })
}
/// "Each player must kill one of their units": every player still in, starting after you and
/// ending with you (a 3–4 player table too). `skip_me`: you don't (Safety Inspector's XP paid).
fn each_kills_one(g: &mut Game, c: &mut Ctx, skip_me: bool) -> R<()> {
    let n = g.players.len();
    for k in 1..=n {
        let p = (c.pi + k) % n;
        if (p == c.pi && skip_me) || g.out.get(p).copied().unwrap_or(false) {
            continue;
        }
        let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == p).map(|u| u.uid).collect();
        if opts.is_empty() {
            continue;
        }
        if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p,
            options: opts,
            optional: false,
            prompt: "Kill one of your units".into(),
            ai: PickAi::Worst,
        })? {
            let mut cc = c.clone();
            cc.prev = vec![x];
            g.run_eff(&Eff::Kill(O::Prev), &mut cc)?;
        }
    }
    Ok(())
}
/// Safety Inspector: "You may spend 3 XP as an additional cost to play me" (paid as it's played,
/// so it's gone even if the Inspector is countered); with it paid, you don't kill a unit.
pub(crate) const INSPECTOR: ExtraCost = ExtraCost {
    label: "Spend 3 XP (you don't kill a unit)",
    required: false,
    avail: |g, pi, _| g.players[pi].xp >= 3,
    best: |_, _, _, _| {},
    pay: |g, pi, _| {
        g.spend_xp(pi, 3, "Safety Inspector");
        Ok((0, 0))
    },
};
fn inspector(g: &mut Game, c: &mut Ctx) -> R<()> {
    let paid = c.paid;
    each_kills_one(g, c, paid)
}
fn rift_herald_dk(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let opts: Vec<u32> = g.players[pi]
        .hand
        .iter()
        .filter(|x| {
            let d = def(x.id);
            d.ctype == CType::Unit
                && g.pay_plan(pi, &Cost { power: d.power, dom: d.domain, dom2: d.domains[1], ..Default::default() })
                    .is_some()
        })
        .map(|x| x.uid)
        .collect();
    if let Ans::Uid(Some(x)) =
        g.ask_card(pi, opts, true, "Rift Herald: play a unit from hand to base, ignoring its Energy cost", &[])?
    {
        if let Some(i) = g.players[pi].hand.iter().position(|y| y.uid == x) {
            let card = g.players[pi].hand.remove(i);
            let d = def(card.id);
            if let Some(plan) =
                g.pay_plan(pi, &Cost { power: d.power, dom: d.domain, dom2: d.domains[1], ..Default::default() })
            {
                g.apply_pay(pi, &plan);
            }
            g.play_unit_from_effect(pi, &card, Dest::Base);
        }
    }
    Ok(())
}
fn lullaby(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let o = g.chain.iter().find(|i| i.id == x).map(|i| i.pi);
    g.run_eff(&Eff::Counter(O::T(0)), c)?;
    if let Some(o) = o {
        g.players[o].locked = true;
    }
    Ok(())
}
fn yi_aura(g: &Game, u: u32, src: u32) -> i32 {
    let (Some(x), Some((_, ctrl, _))) = (g.unit(u), g.obj(src)) else { return 0 };
    if x.ctrl == ctrl && g.players[ctrl].xp >= 6 {
        1
    } else {
        0
    }
}
fn alpha_strike(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let m = g.unit(x).map(|u| g.might(u).max(0)).unwrap_or(0);
    let mut hits: Vec<u32> = vec![];
    for k in 0..m {
        let opts: Vec<u32> = g
            .units()
            .iter()
            .filter(|u| g.foe(c.pi, u.ctrl) && matches!(g.loc_of(u.uid), Some(Loc::Bf(_))))
            .map(|u| u.uid)
            .filter(|&u| g.can_choose(c.pi, u))
            .collect();
        let Ans::Uid(Some(e)) = g.ask(Req::PickUnit {
            p: c.pi,
            options: opts,
            optional: false,
            prompt: format!("Alpha Strike: assign damage {} of {m}", k + 1),
            ai: PickAi::Theirs,
        })?
        else {
            break;
        };
        hits.push(e);
    }
    let mut seen = vec![];
    for &e in &hits {
        if !seen.contains(&e) {
            seen.push(e);
            let n = hits.iter().filter(|&&y| y == e).count() as i32 + g.bonus_dmg(e);
            g.deal_damage(e, n);
        }
    }
    let kills = seen.iter().filter(|&&e| g.unit(e).is_none_or(|u| u.damage >= g.might(u).max(1))).count() as i32;
    if kills > 0 {
        g.run_eff(&Eff::Xp(N::C(kills)), c)?;
    }
    Ok(())
}
fn verdict(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let Some((u, _)) = g.take_unit(x) else { return Ok(()) };
    for p in g.players.iter_mut() {
        for e in p.gear.iter_mut() {
            if e.attached == Some(x) {
                e.attached = None;
                e.at = None;
            }
        }
    }
    if u.is_token() {
        return Ok(());
    }
    let top = matches!(
        g.ask(Req::YesNo {
            p: u.owner,
            prompt: format!("Keeper's Verdict: put {} on top of your deck (otherwise the bottom)?", def(u.id).name),
            card: None,
            ai: true
        })?,
        Ans::Bool(true)
    );
    let card = Card { uid: u.uid, id: u.orig_id.unwrap_or(u.id) };
    if top {
        g.players[u.owner].deck.insert(0, card);
    } else {
        g.players[u.owner].deck.push(card);
    }
    Ok(())
}
fn bf_temp(g: &Game, c: &Ctx, x: u32) -> bool {
    g.bfs
        .iter()
        .position(|b| b.uid == c.src)
        .is_some_and(|i| g.loc_of(x) == Some(Loc::Bf(i)) && g.unit(x).is_some_and(|u| u.temporary))
}

pub fn add(r: &mut Reg) {
    r.add("Downstage Dramatics", sc().spell(draw(1)).ai(AiKind::Draw));
    r.add("Dramatic Visionary", sc().on(Die, Eff::Predict(N::C(2))));
    r.add(
        "Fate Weaver",
        sc().on(
            Play,
            custom(|g, c| {
                super::meta4::look_draw_recycle(
                    g,
                    c.pi,
                    4,
                    |d| d.ctype == CType::Spell && d.energy >= 4,
                    "Fate Weaver",
                    "a spell costing 4 or more",
                )
            }),
        ),
    );
    r.add(
        "Icevale Archer",
        sc().on(
            Attack,
            custom(|g, c| {
                pay_then(
                    g,
                    c,
                    1,
                    "pay 1 to give a unit here -1 Might",
                    Eff::Might(O::Pick(unit().here().harm()), N::C(-1), Dur::Turn),
                )
            }),
        ),
    );
    r.add(
        "Moonlight Affliction",
        sc().target(tg(unit(), "Give a unit -10 Might", true)).spell(might(O::T(0), -10)).ai(AiKind::Debuff(10)),
    );
    r.add("Spectral Centaur", sc().on(FriendlyDies, might(O::Me, 2)));
    r.add("Turn to Dust", sc().target(tg(gear(), "Give a gear Temporary", true)).spell(Eff::Temporary(O::T(0))));
    r.add("Crescent Strike", sc().spell(custom(crescent)).ai(AiKind::Dmg(4)));
    r.add("Gustwalker", sc().stat(Stat::Might(1, lvl(3))).stat(Stat::Grant(K::Ganking, lvl(3))));
    r.add("Petal Pixie", sc().stat(Stat::MightFn(pixie)));
    r.add("Soul Shepherd", sc().stat(Stat::Aura(unit().when(my_token), 1)));
    r.add("Keeper of Masks", sc().on(Play, custom(masks)));
    let sprite = Eff::Token(Tok::Sprite, N::C(1), To::Base, true);
    r.add("Sprite Queen", sc().on(Play, sprite.clone()).on(Begin, sprite));
    r.add("Zilean, Time Mage", sc());
    r.add(
        "Gutter Palace",
        sc().on(Begin, custom(palace_win)).act_full(
            act("Discard 1: play a Bird", cost().t(), seq(vec![discard(1), token(Tok::Bird, 1, To::Base)]))
                .when(Cond::Custom(|g, c| !g.players[c.pi].hand.is_empty())),
        ),
    );
    r.add(
        "Concentrate",
        sc().stat(Stat::CostLess(N::Custom(|g, c| {
            let x = g.players[c.pi].xp;
            if x >= 11 {
                4
            } else if x >= 6 {
                2
            } else {
                0
            }
        })))
        .spell(draw(2))
        .ai(AiKind::Draw),
    );
    r.add("Demacian Diplomat", sc().on(Play, Eff::Xp(N::C(1))));
    r.add("Dragonsoul Sage", sc().act_full(act("Add 1 Energy", cost().t(), Eff::AddEnergy(N::C(1))).mana()));
    r.add("Gemhand Hunter", sc().stat(Stat::Might(1, lvl(6))));
    r.add("Hunter's Machete", sc());
    r.add("Targonian Visionary", sc().stat(Stat::Might(4, lvl(11))));
    r.add("Towering Combatant", sc());
    r.add("Voracious Gromp", sc());
    r.add("Call to Battle", sc().spell(custom(call_to_battle)));
    r.add("Crowd Favorite", sc().act("Buff me", cost().xp(2), Eff::Buff(O::Me)));
    r.add(
        "Disposal Order",
        sc().spell(Eff::Choose(vec![
            ("Recycle up to 3 cards from their trash", custom(disposal)),
            ("Draw 1", draw(1)),
        ]))
        .ai(AiKind::Draw),
    );
    r.add(
        "Gentle Gemdragon",
        sc().on(Play, Eff::ReadyRunes(N::C(2))).on_if(
            YouPlayUnit,
            Cond::Custom(|g, c| c.it.and_then(|x| g.unit(x)).is_some_and(|u| def(u.id).has_tag("Dragon"))),
            Eff::ReadyRunes(N::C(2)),
        ),
    );
    r.add("Imposing Challenger", sc().on(Move, custom(challenger)));
    r.add(
        "Repulse",
        sc().target(tg(
            spell_or_ability().when(repulse_f),
            "Counter an enemy spell or ability that chooses only one of your units",
            true,
        ))
        .spell(Eff::Counter(O::T(0)))
        .ai(AiKind::Counter),
    );
    r.add("Stare Down", sc().target(tg(unit().friendly(), "Choose a friendly unit", false)).spell(custom(stare_down)));
    r.add(
        "Wily Newtfish",
        sc().stat(Stat::Might(1, Cond::Custom(|g, c| g.players[c.pi].xp_gained)))
            .stat(Stat::Grant(K::Ganking, Cond::Custom(|g, c| g.players[c.pi].xp_gained))),
    );
    r.add(
        "Blood Rose",
        sc().on(YouPlayUnit, custom(|g, c| pay_then(g, c, 1, "pay 1 to gain 1 XP", Eff::Xp(N::C(1))))).act_full(
            act("Ready a unit", cost().xp(3).t(), Eff::Ready(O::T(0))).target(tg(
                unit().friendly(),
                "Ready which unit?",
                false,
            )),
        ),
    );
    r.add(
        "Clash of Giants",
        sc().target(tg(unit(), "Choose a unit", false))
            .target(tg(unit().when(|_, c, x| c.targets.first() != Some(&x)), "Choose another unit", true))
            .spell(custom(|g, c| {
                if let (Some(a), Some(b)) = (t(c, 0), t(c, 1)) {
                    h::fight(g, a, b);
                }
                Ok(())
            }))
            .ai(AiKind::Dmg(5)),
    );
    r.add("Determined Sentry", sc());
    r.add("Nilah, Joyful Ascetic", sc().on(Move, Eff::Xp(N::C(1))));
    r.add("Elder Dragon", sc().on(Play, custom(elder_dragon)));
    r.add("Kha'Zix, Evolving Hunter", sc().on(Attack, custom(khazix_evo)));
    r.add("Evershade Stalker", sc().on(Play, seq(vec![discard(1), draw(1)])));
    r.add(
        "Isolate",
        sc().target(tg(unit().enemy().at_bf(), "Move an enemy unit to its base", true))
            .spell(custom(isolate))
            .ai(AiKind::Bounce),
    );
    r.add("Lunar Boon", sc().spell(seq(vec![discard(1), draw(2)])).ai(AiKind::Draw));
    r.add(
        "Megatusk",
        sc().act(
            "Your units here gain Ganking",
            cost().xp(3),
            Eff::Give(O::Each(unit().friendly().here()), K::Ganking, Dur::Turn),
        ),
    );
    r.add("Mister Root", sc().on(MoveToBf, Eff::Xp(N::C(2))));
    r.add("Vicious Snapjaws", sc().on(FriendlyDies, Eff::Xp(N::C(1))));
    r.add(
        "Walking Roost",
        sc().on(
            Play,
            custom(|g, c| {
                let o = g.pick_opp(c.pi, "to get the Bird (Walking Roost)")?;
                g.token(o, Cid::named("Bird"), Dest::Base, false, false);
                Ok(())
            }),
        ),
    );
    r.add("Angler Beast", sc().on(Play, Eff::Bounce(O::Each(unit().max(2)))));
    r.add(
        "Existential Dread",
        sc().target(tg(unit().when(attacking_enemy), "Choose an attacking enemy unit", true))
            .spell(custom(dread))
            .ai(AiKind::Stun),
    );
    r.add("Insightful Investigator", sc().on(Play, custom(investigator)));
    r.add(
        "Scryer's Bloom",
        sc().on(Play, Eff::Exhaust(O::Me)).act(
            "Predict 2, draw 1, gain 1 XP",
            cost().kill().e(1).t(),
            seq(vec![Eff::Predict(N::C(2)), draw(1), Eff::Xp(N::C(1))]),
        ),
    );
    r.add("Sinister Poro", sc().on(Attack, custom(sinister)));
    r.add("Bone Skewer", sc().spell(custom(skewer)));
    r.add(
        "Heedless Resurrection",
        sc().mods(PlayMods { kill_friendly: true, ..Default::default() }).spell(custom(heedless)),
    );
    r.add("Maduli the Gatekeeper", sc().act("Move me to a weaker enemy battlefield", cost().p(1), custom(maduli)));
    r.add("Syndra, Transcendent", sc());
    r.add("Diana, No Longer Human", sc().on(YouPlaySpell, might(O::Me, 2)));
    r.add("Bandle Soldier", sc().on_if(Play, lvl(3), Eff::Ready(O::Me)));
    r.add("Black Rose Dignitary", sc().on(Die, Eff::Channel(N::C(1), true)));
    r.add("Crimson Pigeons", sc().stat(Stat::Might(2, Cond::Custom(pigeons))));
    r.add(
        "Heroic Charge",
        sc().target(tg(unit().friendly(), "Give a friendly unit +1", false)).spell(custom(heroic)).ai(AiKind::Stun),
    );
    r.add("Loyal Poro", sc().on_if(Die, Cond::Custom(not_alone), draw(1)));
    r.add("Scrutinizing Sergeant", sc().on(Play, Eff::Xp(N::Count(unit().friendly()))));
    r.add("Shepherd's Heirloom", sc().on(Play, Eff::Xp(N::C(1))));
    r.add(
        "Soul Harvest",
        sc().target(tg(unit().at_bf().max(3), "Kill a unit (3 Might or less) at a battlefield", true))
            .spell(Eff::Kill(O::T(0)))
            .ai(AiKind::Kill),
    );
    r.add(
        "Ultrasoft Poro",
        sc().act_full(act("Play two Birds", cost().t(), token(Tok::Bird, 2, To::Base)).when(Cond::AtBf)),
    );
    r.add(
        "Divining Shells",
        sc().act_full(act("Give a unit +2 Might", cost().kill().t(), might(O::T(0), 2)).action().target(tg(
            unit(),
            "Give which unit +2?",
            false,
        ))),
    );
    r.add("Enthralling Protector", sc().act("Buff me", cost().xp(2), Eff::Buff(O::Me)));
    r.add("Mageseeker Investigator", sc());
    r.add(
        "Safety Inspector",
        sc().mods(PlayMods { extra: Some(INSPECTOR), ..Default::default() }).on(Play, custom(inspector)),
    );
    r.add(
        "Starhound",
        sc().on(
            Play,
            Eff::TrashToHand(|d| PETS.iter().any(|t| d.has_tag(t)), "return a Bird, Cat, Dog or Poro to your hand"),
        ),
    );
    r.add("Galio, Indefatigable", sc().stat(Stat::NoCombatDamage));
    r.add(
        "Rift Herald",
        sc().on(
            MoveToBf,
            custom(|g, c| {
                super::meta4::look_draw_recycle(g, c.pi, 3, |d| d.ctype == CType::Unit, "Rift Herald", "a unit")
            }),
        )
        .on(Die, custom(rift_herald_dk)),
    );
    r.add("The Ruination", sc().spell(Eff::Kill(O::Each(unit()))));
    r.add(
        "Pyke, Bloodharbor Ripper",
        sc().act_full(
            act(
                "Return a friendly unit, play a Gold token",
                cost().e(1).t(),
                seq(vec![Eff::Bounce(O::T(0)), Eff::Token(Tok::Gold, N::C(1), To::Base, false)]),
            )
            .target(tg(unit().friendly().at_bf(), "Return which unit?", false)),
        ),
    );
    r.add(
        "Lilting Lullaby",
        sc().target(tg(spell(), "Counter a spell", true)).spell(custom(lullaby)).ai(AiKind::Counter),
    );
    r.add(
        "Master Yi, Wuju Master",
        sc().stat(Stat::AuraFn(yi_aura))
            .stat(Stat::EnterReady(unit().friendly().when(|g, c, _| g.players[c.pi].xp >= 11))),
    );
    r.add(
        "Alpha Strike",
        sc().target(tg(unit().friendly(), "Choose a friendly unit", false))
            .spell(custom(alpha_strike))
            .ai(AiKind::Dmg(3)),
    );
    r.add(
        "Shadow",
        sc().on(PlayToBf, Eff::Ready(O::Me)).act_full(
            act("Stun an enemy unit attacking here", cost().e(1).p(1).t(), Eff::Stun(O::T(0))).action().target(tg(
                unit().here().when(attacking_enemy),
                "Stun which attacker?",
                true,
            )),
        ),
    );
    r.add(
        "Daisy!",
        sc().stat(Stat::EnterReadySelf).stat(Stat::CostLess(N::Custom(|g, c| pet_tags(g, c.pi)))).on_if(
            Attack,
            Cond::Custom(|g, c| pet_tags(g, c.pi) >= 4),
            Eff::Stun(O::Pick(unit().enemy().here())),
        ),
    );
    r.add("Poppy, Keeper of the Hammer", sc().on(YouHold, Eff::Xp(N::C(1))).act("Draw 1", cost().xp(3).t(), draw(1)));
    r.add(
        "Keeper's Verdict",
        sc().target(tg(unit().enemy().at_bf(), "Choose an enemy unit at a battlefield", true))
            .spell(custom(verdict))
            .ai(AiKind::Kill),
    );
    r.add("Altar of Blood", sc());
    r.add("Amateur Recital", sc().on(HoldHere, Eff::Move(O::MayPick(unit().at_bf()), To::Base)));
    r.add("Black Flame Altar", sc().stat(Stat::AuraKw(unit().when(bf_temp), K::Shield(1))));
    r.add(
        "Forgotten Library",
        sc().on_if(
            YouPlaySpell,
            Cond::Custom(|g, c| {
                g.bfs.iter().any(|b| b.uid == c.src && b.ctrl == Some(c.pi)) && g.players[c.pi].last_spell_energy >= 4
            }),
            Eff::Predict(N::C(1)),
        ),
    );
}
