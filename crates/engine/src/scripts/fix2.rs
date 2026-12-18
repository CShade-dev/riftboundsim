//! Partial cards finished, batch 2: hand and hiding tricks, banished-card zones, empower chains,
//! battlefield replacements, extra legends and the rest of the Radiance set.

use super::h::{self, t};
use super::unl1::{pet_tags, PETS};
use super::ven1::{has_dom, set_power};
use super::Reg;
use crate::cards::{def, defs, CType, Cid, Dom};
use crate::game::*;
use crate::script::*;
use When::*;

const E: Cond = Cond::Empowered;

// ---------------------------------------------------------------- helpers
fn yes(g: &mut Game, pi: usize, id: Cid, prompt: &str) -> R<bool> {
    Ok(matches!(g.ask(Req::YesNo { p: pi, prompt: prompt.into(), card: Some(id), ai: true })?, Ans::Bool(true)))
}
fn gold(g: &mut Game, pi: usize, who: &str) {
    g.token(pi, Cid::named("Gold"), Dest::Base, false, false);
    g.log(Some(pi), format!("{who}: play a Gold token"));
}
/// First time this turn for (player, source, key)?
fn first(g: &mut Game, pi: usize, src: u32, k: u32) -> bool {
    if g.players[pi].once.contains(&(src, k)) {
        false
    } else {
        g.players[pi].once.push((src, k));
        true
    }
}
fn is_ready(g: &Game, src: u32) -> bool {
    g.obj(src).is_some_and(|o| !o.2)
}
fn gear_here(g: &Game, c: &Ctx) -> bool {
    c.bf.is_some() && g.gear(c.src).and_then(|x| x.at) == c.bf
}
fn pick(g: &mut Game, pi: usize, options: Vec<u32>, optional: bool, prompt: &str, ai: PickAi) -> R<Option<u32>> {
    if options.is_empty() {
        return Ok(None);
    }
    Ok(match g.ask(Req::PickUnit { p: pi, options, optional, prompt: prompt.into(), ai })? {
        Ans::Uid(x) => x,
        _ => None,
    })
}
/// Take a unit off the board (not a death): attached gear stays behind unattached. Returns its card unless it was a token.
fn lift_unit(g: &mut Game, x: u32) -> Option<(Card, usize, Loc)> {
    let (u, loc) = g.take_unit(x)?;
    for p in g.players.iter_mut() {
        for e in p.gear.iter_mut() {
            if e.attached == Some(x) {
                e.attached = None;
                e.at = None;
            }
        }
    }
    if u.is_token() {
        g.log(Some(u.ctrl), format!("{} ceases to exist", def(u.id).name));
        return None;
    }
    Some((Card { uid: u.uid, id: u.orig_id.unwrap_or(u.id) }, u.owner, loc))
}
fn take_gear(g: &mut Game, x: u32) -> Option<Gear> {
    for p in 0..g.players.len() {
        if let Some(i) = g.players[p].gear.iter().position(|e| e.uid == x) {
            return Some(g.players[p].gear.remove(i));
        }
    }
    None
}
fn banish_card(g: &mut Game, by: usize, owner: usize, card: Card) {
    g.log(Some(by), format!("{} is banished", def(card.id).name));
    let uid = card.uid;
    g.players[owner].banished.push(card);
    if owner == by {
        g.fire(When::YouBanish, by, Some(uid), None, 0);
    }
}
fn empower_self(g: &mut Game, c: &mut Ctx) -> R<()> {
    if !g.is_empowered(c.src) {
        set_power(g, c.src, true);
        let n = g.name_of(c.src);
        g.log(Some(c.pi), format!("{n} is empowered"));
    }
    Ok(())
}
fn can_empower(g: &Game, x: u32) -> bool {
    g.obj(x).is_some_and(|o| def(o.0).kw.empower.is_some()) && !g.is_empowered(x)
}
fn all_objs(g: &Game) -> Vec<u32> {
    let mut v: Vec<u32> = g.unit_uids();
    for p in &g.players {
        v.push(p.legend.uid);
        v.extend(p.extra_legends.iter().map(|l| l.uid));
        v.extend(p.gear.iter().map(|e| e.uid));
    }
    v
}

// ---------------------------------------------------------------- Origins
fn guerilla(g: &mut Game, c: &mut Ctx) -> R<()> {
    for _ in 0..2 {
        let opts: Vec<u32> = g.players[c.pi].trash.iter().filter(|x| def(x.id).hidden).map(|x| x.uid).collect();
        let Ans::Uid(Some(x)) =
            g.ask_card(c.pi, opts, true, "Guerilla Warfare: return a Hidden card to your hand", &[])?
        else {
            break;
        };
        if let Some(i) = g.players[c.pi].trash.iter().position(|y| y.uid == x) {
            let card = g.players[c.pi].trash.remove(i);
            g.players[c.pi].hand.push(card);
        }
    }
    g.players[c.pi].free_hide = true;
    g.log(Some(c.pi), "Guerilla Warfare: hiding is free this turn");
    Ok(())
}
fn reversal(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let Some(item) = g.chain.iter_mut().find(|i| i.id == x) else { return Ok(()) };
    item.pi = c.pi;
    let (n, kind) = (item.name.clone(), item.kind.clone());
    g.log(Some(c.pi), format!("Mystic Reversal takes control of {n}"));
    let ChainKind::Spell { card, .. } = kind else { return Ok(()) };
    let d = def(card.id);
    if d.script.targets.is_empty() || !yes(g, c.pi, c.id, "Mystic Reversal: make new choices for the spell?")? {
        return Ok(());
    }
    let cc = Ctx { pi: c.pi, src: card.uid, id: card.id, ..Default::default() };
    let mut nt = vec![];
    for slot in d.script.targets.clone() {
        let opts: Vec<u32> = g.options_for(&slot, &cc).into_iter().filter(|&o| o != x).collect();
        let ai = if slot.harm { PickAi::Theirs } else { PickAi::Mine };
        nt.push(pick(g, c.pi, opts, slot.optional, &format!("{}: {}", d.name, slot.prompt), ai)?.unwrap_or(0));
    }
    if let Some(item) = g.chain.iter_mut().find(|i| i.id == x) {
        item.targets = nt.clone();
        if let ChainKind::Spell { ctx, .. } = &mut item.kind {
            ctx.targets = nt;
        }
    }
    Ok(())
}
fn promising(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mut picks: Vec<(usize, Card)> = vec![];
    for k in 0..2 {
        let p = (c.pi + 1 + k) % 2;
        g.peek_hooks(p)?;
        let n = g.players[p].deck.len().min(5);
        let mut top: Vec<Card> = g.players[p].deck.drain(..n).collect();
        let opts: Vec<u32> = top.iter().map(|x| x.uid).collect();
        if let Ans::Uid(Some(x)) =
            g.ask_card(p, opts, false, "Promising Future: banish one (you'll play it, paying only its Power)", &top)?
        {
            if let Some(i) = top.iter().position(|y| y.uid == x) {
                let card = top.remove(i);
                g.log(Some(p), format!("{} is banished", def(card.id).name));
                g.players[p].banished.push(card.clone());
                picks.push((p, card));
            }
        }
        if !top.is_empty() {
            g.players[p].deck.extend(top);
            g.fire(When::YouRecycleCard, p, None, None, 0);
        }
    }
    for (p, card) in picks {
        let d = def(card.id);
        if !matches!(d.ctype, CType::Unit | CType::Gear | CType::Spell) {
            continue;
        }
        let cost = Cost { power: d.power, dom: d.domain, dom2: d.domains[1], ..Default::default() };
        let ok = d.power <= 0
            || (g.pay_plan(p, &cost).is_some()
                && yes(g, p, card.id, &format!("Promising Future: pay {} Power to play {}?", d.power, d.name))?);
        if !ok {
            g.log(Some(p), format!("{} stays banished", d.name));
            continue;
        }
        if d.power > 0 {
            let plan = g.pay_plan(p, &cost).unwrap();
            g.apply_pay(p, &plan);
        }
        g.players[p].banished.retain(|x| x.uid != card.uid);
        h::play_free(g, p, card)?;
    }
    Ok(())
}
fn reckoner(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(bi) = c.bf else { return Ok(()) };
    let us: Vec<u32> = g.bfs[bi].units.iter().filter(|u| u.ctrl == c.pi).map(|u| u.uid).collect();
    if !us.is_empty() {
        g.log(Some(c.pi), "Reckoner's Arena: conquer effects of units here activate");
    }
    for u in us {
        g.fire(When::Conquer, c.pi, Some(u), Some(bi), 0);
    }
    Ok(())
}
fn teemo_ok(g: &Game, c: &Ctx) -> bool {
    g.players[c.pi].champion.as_ref().is_some_and(|x| def(x.id).has_tag("Teemo"))
        || g.units().iter().any(|u| u.owner == c.pi && def(u.id).has_tag("Teemo"))
}
fn teemo_hand(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let champ: Vec<Card> = g.players[pi].champion.iter().filter(|x| def(x.id).has_tag("Teemo")).cloned().collect();
    let mut opts: Vec<u32> = champ.iter().map(|x| x.uid).collect();
    opts.extend(g.units().iter().filter(|u| u.owner == pi && def(u.id).has_tag("Teemo")).map(|u| u.uid));
    let Ans::Uid(Some(x)) = g.ask_card(pi, opts, false, "Teemo: put a Teemo unit into your hand", &champ)? else {
        return Ok(());
    };
    if g.players[pi].champion.as_ref().is_some_and(|y| y.uid == x) {
        let card = g.players[pi].champion.take().unwrap();
        g.log(Some(pi), format!("{} goes from the Champion Zone to hand", def(card.id).name));
        g.players[pi].hand.push(card);
    } else {
        g.bounce(x);
    }
    Ok(())
}
fn armory(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.run_eff(&discard(1), c)?;
    let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi).map(|u| u.uid).collect();
    if let Some(x) = pick(g, c.pi, opts, false, "Unlicensed Armory: protect which unit this turn?", PickAi::Best)? {
        g.players[c.pi].armory.push(x);
    }
    Ok(())
}

// ---------------------------------------------------------------- Spiritforged
fn akshan(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> =
        g.opps(c.pi).iter().flat_map(|&o| g.players[o].gear.iter().map(|x| x.uid).collect::<Vec<_>>()).collect();
    let Some(x) = pick(g, c.pi, opts, false, "Akshan: take an enemy gear", PickAi::Theirs)? else { return Ok(()) };
    let Some(mut e) = take_gear(g, x) else { return Ok(()) };
    e.ctrl = c.pi;
    e.attached = None;
    e.at = None;
    let eq = def(e.id).equipment;
    g.players[c.pi].gear.push(e);
    g.borrowed_gear.push((c.src, x));
    if eq {
        g.attach(x, c.src);
    }
    let n = g.name_of(x);
    g.log(Some(c.pi), format!("Akshan takes {n} until he leaves the board"));
    Ok(())
}
fn rig(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let opts: Vec<u32> = g.players[pi].trash.iter().filter(|x| def(x.id).ctype == CType::Unit).map(|x| x.uid).collect();
    let Ans::Uid(Some(x)) = g.ask_card(pi, opts, false, "Assembly Rig: recycle a unit from your trash", &[])? else {
        return Ok(());
    };
    if let Some(i) = g.players[pi].trash.iter().position(|y| y.uid == x) {
        let card = g.players[pi].trash.remove(i);
        g.players[pi].deck.push(card);
        g.fire(When::YouRecycleCard, pi, None, None, 0);
    }
    g.run_eff(&token(Tok::Mech, 1, To::Base), c)
}
fn fae_buffs(g: &mut Game, c: &mut Ctx) -> R<()> {
    for _ in 0..4 {
        let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi && !u.buff).map(|u| u.uid).collect();
        let Some(x) = pick(g, c.pi, opts, true, "Fae Dragon: buff a friendly unit", PickAi::Best)? else { break };
        g.buff_unit(c.pi, x);
    }
    Ok(())
}
pub fn renata_near(g: &Game, pi: usize) -> bool {
    def(g.players[pi].legend.id).name == "Renata Glasc, Chem-Baroness" && g.players[pi].points >= g.victory() - 3
}
fn renata_hold(g: &mut Game, c: &mut Ctx) -> R<()> {
    if !is_ready(g, c.src) {
        return Ok(());
    }
    if yes(g, c.pi, c.id, "Renata: exhaust to play a Gold token?")? {
        g.set_exhausted(c.src, true);
        gold(g, c.pi, "Renata");
    }
    Ok(())
}
fn rumble(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    if !g.players[pi].trash.iter().any(|x| def(x.id).name == "Mech" || def(x.id).has_tag("Mech")) {
        return Ok(());
    }
    let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == pi && u.uid != c.src).map(|u| u.uid).collect();
    let Some(x) = pick(
        g,
        pi,
        opts,
        true,
        "Rumble: recycle another friendly unit to play a Mech from your trash?",
        PickAi::Worst,
    )?
    else {
        return Ok(());
    };
    let m = g.unit(x).map(|u| g.might(u)).unwrap_or(0);
    if let Some((card, owner, _)) = lift_unit(g, x) {
        g.log(Some(pi), format!("{} is recycled", def(card.id).name));
        g.players[owner].deck.push(card);
        g.fire(When::YouRecycleCard, owner, None, None, 0);
    }
    let mechs: Vec<u32> = g.players[pi]
        .trash
        .iter()
        .filter(|y| def(y.id).ctype == CType::Unit && (def(y.id).name == "Mech" || def(y.id).has_tag("Mech")))
        .map(|y| y.uid)
        .collect();
    let Ans::Uid(Some(y)) =
        g.ask_card(pi, mechs, true, format!("Rumble: play a Mech from your trash ({m} Energy less)"), &[])?
    else {
        return Ok(());
    };
    let Some(card) = g.players[pi].trash.iter().find(|z| z.uid == y).cloned() else { return Ok(()) };
    let d = def(card.id);
    let cost = Cost { energy: (d.energy - m).max(0), power: d.power, dom: d.domain, dom2: d.domains[1], rainbow: 0 };
    let Some(plan) = g.pay_plan(pi, &cost) else {
        g.log(Some(pi), format!("Rumble: can't pay for {}", d.name));
        return Ok(());
    };
    g.apply_pay(pi, &plan);
    g.players[pi].trash.retain(|z| z.uid != y);
    let o = g.loc_options(pi);
    let dest = g.pick_loc(pi, o, &format!("Play {} where?", d.name))?;
    g.log(Some(pi), format!("Rumble plays {} from the trash", d.name));
    g.play_unit_from_effect(pi, &card, dest);
    Ok(())
}
fn sivir_gold(g: &mut Game, c: &mut Ctx) -> R<()> {
    if !is_ready(g, c.src) {
        return Ok(());
    }
    if yes(g, c.pi, c.id, "Sivir: exhaust to play a Gold token?")? {
        g.set_exhausted(c.src, true);
        gold(g, c.pi, "Sivir");
    }
    Ok(())
}
fn zero_drive(g: &mut Game, c: &mut Ctx) -> R<()> {
    if let Some(x) = take_gear(g, c.src) {
        let o = x.owner;
        banish_card(g, c.pi, o, Card { uid: x.uid, id: x.id });
    }
    for card in g.held.remove(&c.src).unwrap_or_default() {
        h::play_free(g, c.pi, card)?;
    }
    Ok(())
}

// ---------------------------------------------------------------- Unleashed
fn ashe(g: &mut Game, c: &mut Ctx) -> R<()> {
    let o = g.pick_opp(c.pi, "to reveal their hand (Ashe)")?;
    let names: Vec<&str> = g.players[o].hand.iter().map(|x| def(x.id).name).collect();
    g.log(
        Some(c.pi),
        format!("Ashe: {} hand is {}", g.poss(o), if names.is_empty() { "empty".into() } else { names.join(", ") }),
    );
    let opts: Vec<u32> = g.players[o].hand.iter().map(|x| x.uid).collect();
    if let Ans::Uid(Some(x)) = g.ask_card(c.pi, opts, false, "Ashe: banish a card from their hand", &[])? {
        if let Some(i) = g.players[o].hand.iter().position(|y| y.uid == x) {
            let card = g.players[o].hand.remove(i);
            g.log(Some(c.pi), format!("Ashe banishes {} until they hold", def(card.id).name));
            g.players[o].ashe_return.push(card.clone());
            g.players[o].banished.push(card);
        }
    }
    Ok(())
}
fn blast_cone(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = c.it else { return Ok(()) };
    if !is_ready(g, c.src) || g.unit(x).is_none() {
        return Ok(());
    }
    let n = g.name_of(x);
    if yes(g, c.pi, c.id, &format!("Blast Cone: exhaust to stun {n}?"))? {
        g.set_exhausted(c.src, true);
        g.run_eff(&Eff::Stun(O::It), c)?;
    }
    Ok(())
}
fn sarc_banish(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let (us, rest): (Vec<Card>, Vec<Card>) =
        std::mem::take(&mut g.players[pi].trash).into_iter().partition(|x| def(x.id).ctype == CType::Unit);
    g.players[pi].trash = rest;
    g.log(Some(pi), format!("Cursed Sarcophagus banishes {} unit(s) from the trash", us.len()));
    for x in &us {
        g.fire(When::YouBanish, pi, Some(x.uid), None, 0);
    }
    g.held.entry(c.src).or_default().extend(us);
    Ok(())
}
fn sarc_play(g: &mut Game, c: &mut Ctx) -> R<()> {
    let cards = g.held.get(&c.src).cloned().unwrap_or_default();
    let opts: Vec<u32> = cards.iter().map(|x| x.uid).collect();
    let Ans::Uid(Some(x)) =
        g.ask_card(c.pi, opts, false, "Cursed Sarcophagus: play a unit banished with it", &cards)?
    else {
        return Ok(());
    };
    let Some(v) = g.held.get_mut(&c.src) else { return Ok(()) };
    let Some(i) = v.iter().position(|y| y.uid == x) else { return Ok(()) };
    let card = v.remove(i);
    h::play_free(g, c.pi, card)
}
fn held_any(g: &Game, c: &Ctx) -> bool {
    g.held.get(&c.src).is_some_and(|v| !v.is_empty())
}
fn ivern_tag(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<String> = PETS.iter().map(|s| s.to_string()).collect();
    // the AI takes a tag its units don't have yet
    let missing = PETS
        .iter()
        .position(|t| !g.units().iter().any(|u| u.ctrl == c.pi && u.uid != c.src && def(u.id).has_tag(t)))
        .unwrap_or(0);
    let i = if g.is_you(c.pi) {
        match g.ask(Req::Mode { p: c.pi, options: opts, prompt: "Ivern: choose a tag for him".into() })? {
            Ans::Mode(i) => i,
            _ => 0,
        }
    } else {
        missing
    };
    let tag = PETS[i.min(3)];
    g.extra_tags.insert(c.src, tag.to_string());
    g.log(Some(c.pi), format!("Ivern becomes a {tag}"));
    Ok(())
}
fn ivern_score(g: &mut Game, c: &mut Ctx) -> R<()> {
    if pet_tags(g, c.pi) >= 4 {
        g.run_eff(&Eff::Score(N::C(1)), c)?;
    }
    Ok(())
}
fn brush_it(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(bi) = c.bf else { return Ok(()) };
    if !is_ready(g, c.src) || def(g.bfs[bi].id).name == "Brush" {
        return Ok(());
    }
    let n = g.bf_name(bi);
    if !yes(g, c.pi, c.id, &format!("Ivern: exhaust to replace {n} with a Brush?"))? {
        return Ok(());
    }
    g.set_exhausted(c.src, true);
    let (uid, old) = (g.bfs[bi].uid, g.bfs[bi].id);
    g.brush.push((uid, old));
    g.bfs[bi].id = Cid::named("Brush");
    g.log(Some(c.pi), format!("Ivern replaces {n} with a Brush"));
    Ok(())
}
fn brush_aura(g: &Game, u: u32, src: u32) -> i32 {
    let Some(Loc::Bf(i)) = g.loc_of(u) else { return 0 };
    if g.bfs[i].uid != src {
        return 0;
    }
    let Some(x) = g.unit(u) else { return 0 };
    let d = def(x.id);
    let pet = PETS.iter().any(|t| d.has_tag(t)) || d.has_tag("Ivern") || g.extra_tags.contains_key(&u);
    pet as i32
}
fn unbrush(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(bi) = c.bf else { return Ok(()) };
    let uid = g.bfs[bi].uid;
    let Some(i) = g.brush.iter().position(|b| b.0 == uid) else { return Ok(()) };
    let old = g.brush[i].1;
    if !yes(g, c.pi, Cid::named("Brush"), &format!("Brush: replace it with {} again?", def(old).name))? {
        return Ok(());
    }
    g.brush.remove(i);
    g.bfs[bi].id = old;
    g.log(Some(c.pi), format!("The Brush becomes {} again", def(old).name));
    Ok(())
}
fn jhin(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = c.it else { return Ok(()) };
    if g.players[c.pi].last_spell_energy < 4 {
        return Ok(());
    }
    if yes(g, c.pi, c.id, "Jhin: banish this spell with him once it resolves?")? {
        g.jhin.push(x);
    }
    Ok(())
}
/// A spell Jhin marked has resolved: bank it with him, and cash in four.
pub fn jhin_bank(g: &mut Game, pi: usize, card: Card) {
    let l = g.players[pi].legend.uid;
    g.log(Some(pi), format!("{} is banished with Jhin", def(card.id).name));
    let v = g.held.entry(l).or_default();
    v.push(card);
    if v.len() >= 4 {
        let all = g.held.remove(&l).unwrap_or_default();
        g.players[pi].trash.extend(all);
        g.log(Some(pi), "Jhin: four spells. They go to the trash; channel 4 runes and draw 1");
        g.channel(pi, 4, false);
        g.draw(pi, 1);
    }
}
fn nami_hold(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.players[c.pi].next_unit_ready = true;
    g.players[c.pi].next_buff = true;
    g.log(Some(c.pi), "Nami: the next unit played this turn enters ready and buffed");
    Ok(())
}
fn ripper(g: &mut Game, c: &mut Ctx) -> R<()> {
    if h::pay_opt(g, c, 1, 0, 0, "pay 1 to channel 1 rune exhausted")? {
        g.channel(c.pi, 1, true);
    }
    Ok(())
}
fn star_spring(g: &mut Game, c: &mut Ctx) -> R<()> {
    let (Some(x), Some(bi)) = (c.it, c.bf) else { return Ok(()) };
    if g.unit(x).is_none_or(|u| u.is_token()) || !first(g, c.pi, c.src, 7003) {
        return Ok(());
    }
    let opts: Vec<u32> = g.bfs[bi].units.iter().filter(|u| u.ctrl == c.pi && u.uid != x).map(|u| u.uid).collect();
    if let Some(y) = pick(g, c.pi, opts, true, "Star Spring: move another unit here to your base?", PickAi::Worst)? {
        g.move_unit(y, Dest::Base);
    }
    Ok(())
}
fn loyal_ok(d: &crate::cards::CardDef) -> bool {
    d.ctype == CType::Unit && d.energy <= 2 && d.power <= 1
}
fn loyal_pet(d: &crate::cards::CardDef) -> bool {
    loyal_ok(d) && PETS.iter().any(|t| d.has_tag(t))
}
fn loyal_avail(g: &Game, pi: usize, _: Cid) -> bool {
    g.players[pi].trash.iter().any(|x| loyal_pet(def(x.id)))
}
fn loyal_best(_: &Game, _: usize, _: Cid, c: &mut Cost) {
    c.energy = (c.energy - 2).max(0);
}
fn loyal_pay(g: &mut Game, pi: usize, _: Cid) -> R<(i32, i32)> {
    let opts: Vec<u32> = g.players[pi].trash.iter().filter(|x| loyal_pet(def(x.id))).map(|x| x.uid).collect();
    let Ans::Uid(Some(x)) =
        g.ask_card(pi, opts, false, "Undying Loyalty: choose a Bird, Cat, Dog or Poro to play", &[])?
    else {
        return Ok((0, 0));
    };
    g.players[pi].chosen_card = Some(x);
    Ok((-2, 0))
}
fn loyalty(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let chosen =
        g.players[pi].chosen_card.take().filter(|_| c.paid).filter(|x| g.players[pi].trash.iter().any(|y| y.uid == *x));
    let x = match chosen {
        Some(x) => x,
        None => {
            let opts: Vec<u32> = g.players[pi].trash.iter().filter(|y| loyal_ok(def(y.id))).map(|y| y.uid).collect();
            let Ans::Uid(Some(x)) =
                g.ask_card(pi, opts, false, "Undying Loyalty: play a unit (cost 2 or less) from your trash", &[])?
            else {
                return Ok(());
            };
            x
        }
    };
    let Some(card) = h::take_from_trash(g, x).map(|z| z.1) else { return Ok(()) };
    h::play_free(g, pi, card)
}

// ---------------------------------------------------------------- Vendetta
fn dame(g: &mut Game, c: &mut Ctx) -> R<()> {
    let l = g.loc_of(c.src);
    let opts: Vec<u32> = g.units().iter().filter(|u| g.loc_of(u.uid) == l).map(|u| u.uid).collect();
    let Some(x) = pick(g, c.pi, opts, false, "Dame the Despoiler: choose a unit here", PickAi::Theirs)? else {
        return Ok(());
    };
    let tm = g.unit(x).map(|u| g.might(u)).unwrap_or(0);
    let my = g.unit(c.src).map(|u| g.might(u)).unwrap_or(0);
    if let Some(u) = g.unit_mut(c.src) {
        u.temp += (tm - my).max(0) + 1;
    }
    let m = g.unit(c.src).map(|u| g.might(u)).unwrap_or(0);
    g.log(Some(c.pi), format!("Dame the Despoiler becomes {m} Might this turn"));
    Ok(())
}
fn focus_ok(g: &Game, _: &Ctx, x: u32) -> bool {
    let Some(u) = g.unit(x) else { return false };
    let combat = g.showdown.as_ref().is_some_and(|s| {
        s.combat
            && g.loc_of(x) == Some(Loc::Bf(s.bf))
            && g.bfs[s.bf].units.iter().any(|e| g.foe(u.ctrl, e.ctrl) && has_dom(g, e.uid, Dom::Fury))
    });
    let chosen = g.chain.iter().any(|it| {
        it.pi != u.ctrl
            && it.targets.contains(&x)
            && matches!(&it.kind, ChainKind::Spell { card, .. } if def(card.id).domains.contains(&Some(Dom::Fury)))
    });
    combat || chosen
}
fn dominus(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let m = g.unit(x).map(|u| g.might(u).max(0)).unwrap_or(0);
    if let Some(u) = g.unit_mut(x) {
        u.temp += m;
    }
    g.granted_acts.push((x, Cid::named("Dominus"), 0));
    Ok(())
}
fn endless(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let hand = std::mem::take(&mut g.players[pi].hand);
    let trash = std::mem::take(&mut g.players[pi].trash);
    g.log(Some(pi), format!("Endless Riches banishes {} cards from hand and trash", hand.len() + trash.len()));
    g.players[pi].banished.extend(hand.into_iter().chain(trash));
    g.players[pi].endless = true;
    g.run_eff(&Eff::Burn(P::You, N::C(7)), c)
}
fn feline(g: &mut Game, c: &mut Ctx) -> R<()> {
    // spells your opponents could play
    let mut names: Vec<&'static str> = g
        .opps(c.pi)
        .iter()
        .flat_map(|&o| {
            let p = &g.players[o];
            p.deck
                .iter()
                .chain(p.hand.iter())
                .chain(p.trash.iter())
                .chain(p.banished.iter())
                .map(|x| def(x.id))
                .filter(|d| d.ctype == CType::Spell)
                .map(|d| d.name)
                .collect::<Vec<_>>()
        })
        .collect();
    names.sort();
    names.dedup();
    if names.is_empty() {
        return Ok(());
    }
    let i = match g.ask(Req::Mode {
        p: c.pi,
        options: names.iter().map(|s| s.to_string()).collect(),
        prompt: "Fallen Feline: name a spell".into(),
    })? {
        Ans::Mode(i) => i.min(names.len() - 1),
        _ => 0,
    };
    g.named_tag.insert(c.src, names[i].to_string());
    g.log(Some(c.pi), format!("Fallen Feline names {}", names[i]));
    Ok(())
}
fn glow_give(g: &mut Game, c: &mut Ctx) -> R<()> {
    set_power(g, c.src, false);
    // choose a player: you first, then the others in turn order
    let n = g.players.len();
    let seats: Vec<usize> =
        std::iter::once(c.pi).chain((1..n).map(|k| (c.pi + k) % n).filter(|&p| !g.out[p])).collect();
    let options: Vec<String> =
        seats.iter().map(|&p| if p == c.pi { "Me".to_string() } else { g.players[p].name.clone() }).collect();
    let i = match g.ask(Req::Mode { p: c.pi, options, prompt: "Glowstone: who gains control of it?".into() })? {
        Ans::Mode(i) => i,
        _ => 1,
    };
    let to = seats[i.min(seats.len() - 1)];
    let Some(mut e) = take_gear(g, c.src) else { return Ok(()) };
    e.ctrl = to;
    e.attached = None;
    e.at = None;
    g.players[to].gear.push(e);
    let who = g.players[to].name.clone();
    g.log(Some(c.pi), format!("Glowstone goes to {who}'s base"));
    Ok(())
}
fn glow_end(g: &mut Game, c: &mut Ctx) -> R<()> {
    if g.gear(c.src).is_none() {
        return Ok(());
    }
    g.kill_gear(c.src);
    g.log(Some(c.pi), "Glowstone: deal 5 to all units you control");
    g.run_eff(&Eff::Dmg(O::Each(unit().friendly()), N::C(5)), c)
}
fn kayle_m(g: &Game, u: u32, _: u32) -> i32 {
    g.unit(u).map_or(0, |x| if x.empowered { 2 * (x.emp_n.max(1) as i32) } else { 0 })
}
fn kayle3(g: &Game, c: &Ctx) -> bool {
    g.unit(c.src).is_some_and(|x| x.empowered && x.emp_n >= 3)
}
fn nasus(g: &mut Game, c: &mut Ctx) -> R<()> {
    if !is_ready(g, c.src) {
        return Ok(());
    }
    if yes(g, c.pi, c.id, "Nasus: exhaust to ready up to 2 runes?")? {
        g.set_exhausted(c.src, true);
        g.run_eff(&Eff::ReadyRunes(N::C(2)), c)?;
    }
    Ok(())
}
fn nasus_play(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = c.it else { return Ok(()) };
    let Some((id, _, _)) = g.obj(x) else { return Ok(()) };
    if matches!(def(id).ctype, CType::Unit | CType::Gear) && def(id).energy >= 7 {
        nasus(g, c)
    } else {
        Ok(())
    }
}
fn profiteer(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let mine: Vec<u32> =
        all_objs(g).into_iter().filter(|&x| g.obj(x).is_some_and(|o| o.1 == pi) && g.is_empowered(x)).collect();
    let Some(x) = pick(g, pi, mine, true, "Profiteer: disempower something you control?", PickAi::Worst)? else {
        return Ok(());
    };
    set_power(g, x, false);
    let opts: Vec<u32> = all_objs(g).into_iter().filter(|&y| y != x && can_empower(g, y)).collect();
    if let Some(y) = pick(g, pi, opts, false, "Profiteer: empower a legend, unit or gear", PickAi::Mine)? {
        let mut cc = c.clone();
        cc.prev = vec![y];
        g.run_eff(&Eff::Empower(O::Prev), &mut cc)?;
    }
    Ok(())
}
fn ravenbloom(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = c.it else { return Ok(()) };
    let Some(gn) = g.gear(x).map(|e| def(e.id).name) else { return Ok(()) };
    if !yes(g, c.pi, c.id, &format!("Ravenbloom Prefect: banish it to banish {gn}?"))? {
        return Ok(());
    }
    if let Some((card, owner, _)) = lift_unit(g, c.src) {
        banish_card(g, c.pi, owner, card);
    }
    if let Some(e) = take_gear(g, x) {
        if !def(e.id).token {
            banish_card(g, c.pi, e.owner, Card { uid: e.uid, id: e.id });
        }
    }
    Ok(())
}
fn sanction(g: &mut Game, c: &mut Ctx) -> R<()> {
    let modes = vec![
        (
            "Empower a unit until end of turn",
            custom(|g, c| {
                let opts: Vec<u32> = g.units().iter().map(|u| u.uid).filter(|&u| can_empower(g, u)).collect();
                if let Some(x) = pick(g, c.pi, opts, false, "Sanction: empower which unit?", PickAi::Mine)? {
                    let mut cc = c.clone();
                    cc.prev = vec![x];
                    g.run_eff(&Eff::Empower(O::Prev), &mut cc)?;
                    g.players[c.pi].disempower.push(x);
                }
                Ok(())
            }),
        ),
        (
            "Disempower an Empowered unit until end of turn",
            custom(|g, c| {
                let opts: Vec<u32> = g.units().iter().map(|u| u.uid).filter(|&u| g.is_empowered(u)).collect();
                if let Some(x) = pick(g, c.pi, opts, false, "Sanction: disempower which unit?", PickAi::Theirs)? {
                    set_power(g, x, false);
                    g.players[c.pi].reempower.push(x);
                }
                Ok(())
            }),
        ),
    ];
    g.run_eff(&Eff::Choose(modes), c)
}
fn spectacles(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(holder) = c.it else { return Ok(()) };
    let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi && u.uid != holder).map(|u| u.uid).collect();
    let Some(y) =
        pick(g, c.pi, opts, false, "Shady Spectacles: the equipped unit becomes a copy of which unit?", PickAi::Best)?
    else {
        return Ok(());
    };
    let Some(id) = g.unit(y).map(|u| u.id) else { return Ok(()) };
    let from = g.name_of(holder);
    if let Some(u) = g.unit_mut(holder) {
        if u.orig_id.is_none() {
            u.orig_id = Some(u.id);
        }
        u.id = id;
    }
    g.log(Some(c.pi), format!("{from} becomes a copy of {}", def(id).name));
    Ok(())
}

// ---------------------------------------------------------------- Radiance
fn akali(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    if first(g, pi, c.src, 7301) {
        return g.run_eff(&seq(vec![Eff::AddEnergy(N::C(1)), Eff::AddPower(N::C(1))]), c);
    }
    if first(g, pi, c.src, 7302) && !g.players[pi].deck.is_empty() {
        let card = g.players[pi].deck.remove(0);
        g.log(Some(pi), format!("Akali banishes {}: playable until your next Ending Phase", def(card.id).name));
        g.players[pi].from_banish.push(card.uid);
        g.players[pi].banished.push(card.clone());
        g.fire(When::YouBanish, pi, Some(card.uid), None, 0);
    }
    Ok(())
}
fn anvil(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    if g.players[pi].deck.is_empty() {
        return Ok(());
    }
    let card = g.players[pi].deck.remove(0);
    g.log(Some(pi), format!("Runeblade Anvil banishes {}: playable until your next Ending Phase", def(card.id).name));
    g.players[pi].from_banish.push(card.uid);
    g.players[pi].banished.push(card.clone());
    g.fire(When::YouBanish, pi, Some(card.uid), None, 0);
    Ok(())
}
fn chrono_pay(g: &mut Game, pi: usize, id: Cid) -> R<(i32, i32)> {
    let units = g.units().iter().filter(|u| u.ctrl == pi).count() as i32;
    let base = g.base_cost(pi, id, false, false);
    let mut max = 0;
    for n in 1..=units {
        let mut c = base.clone();
        c.power += n;
        if g.pay_plan(pi, &c).is_some() {
            max = n;
        } else {
            break;
        }
    }
    let n = if max == 0 {
        0
    } else {
        match g.ask(Req::Mode {
            p: pi,
            options: (0..=max).map(|k| format!("Pay {k} Power")).collect(),
            prompt: "Chronobreak: pay how much Power?".into(),
        })? {
            Ans::Mode(i) => (i as i32).min(max),
            _ => 0,
        }
    };
    g.players[pi].chosen_n = n;
    Ok((0, n))
}
fn chronobreak(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let n = if c.paid { std::mem::take(&mut g.players[pi].chosen_n) } else { 0 };
    let mut picked: Vec<u32> = vec![];
    for k in 0..n {
        let opts: Vec<u32> =
            g.units().iter().filter(|u| u.ctrl == pi && !picked.contains(&u.uid)).map(|u| u.uid).collect();
        let Some(x) = pick(
            g,
            pi,
            opts,
            false,
            &format!("Chronobreak: banish and replay a unit ({} left)", n - k),
            PickAi::Worst,
        )?
        else {
            break;
        };
        picked.push(x);
    }
    for x in picked {
        let Some((card, owner, loc)) = lift_unit(g, x) else { continue };
        g.log(Some(pi), format!("{} is banished and played again", def(card.id).name));
        if owner == pi {
            g.fire(When::YouBanish, pi, Some(card.uid), None, 0);
        }
        let mut opts = vec![Dest::Base];
        if let Loc::Bf(i) = loc {
            opts.insert(0, Dest::Bf(i));
        }
        let dest = g.pick_loc(owner, opts, &format!("Play {} back where?", def(card.id).name))?;
        g.play_unit_from_effect(owner, &card, dest);
    }
    Ok(())
}
fn standard(g: &mut Game, c: &mut Ctx) -> R<()> {
    let (Some(at), Some(x)) = (g.gear(c.src).and_then(|e| e.at), c.it) else { return Ok(()) };
    if g.loc_of(x) != Some(Loc::Bf(at)) || !first(g, c.pi, c.src, 7400 + at as u32) {
        return Ok(());
    }
    let opts: Vec<u32> = g.bfs[at].units.iter().filter(|u| u.ctrl == c.pi).map(|u| u.uid).collect();
    if let Some(y) = pick(g, c.pi, opts, false, "Demacian Standard: give an attacker +2 this turn", PickAi::Best)? {
        let mut cc = c.clone();
        cc.prev = vec![y];
        g.run_eff(&might(O::Prev, 2), &mut cc)?;
    }
    Ok(())
}
fn lockup(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(at) = g.gear(c.src).and_then(|e| e.at) else { return Ok(()) };
    let opts: Vec<u32> = g.bfs[at].units.iter().map(|u| u.uid).collect();
    let Some(x) = pick(g, c.pi, opts, false, "Dockside Lock-Up: banish a unit here", PickAi::Theirs)? else {
        return Ok(());
    };
    if let Some((card, owner, _)) = lift_unit(g, x) {
        g.log(Some(c.pi), format!("{} is locked up", def(card.id).name));
        if owner == c.pi {
            g.fire(When::YouBanish, c.pi, Some(card.uid), None, 0);
        }
        g.held.entry(c.src).or_default().push(card);
    }
    Ok(())
}
fn lockup_hold(g: &mut Game, c: &mut Ctx) -> R<()> {
    if !held_any(g, c) {
        return Ok(());
    }
    let cards = g.held.remove(&c.src).unwrap_or_default();
    g.kill_gear(c.src);
    for card in cards {
        h::play_free(g, c.pi, card)?;
    }
    Ok(())
}
fn encore() -> Eff {
    Eff::ChooseN(
        2,
        vec![
            ("Deal 2 to a unit", dmg(O::Pick(unit().harm()), 2)),
            ("Play two Recruits", token(Tok::Recruit, 2, To::Base)),
            (
                "Give up to two units +1",
                seq(vec![might(O::MayPick(unit().friendly()), 1), might(O::MayPick(unit().friendly()), 1)]),
            ),
            (
                "Look at the top 2, draw 1, recycle the other",
                custom(|g, c| super::meta4::look_draw_recycle(g, c.pi, 2, |_| true, "Encore", "a card")),
            ),
        ],
    )
}
fn minefield(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mut n = 0;
    let mut done: Vec<u32> = vec![];
    loop {
        let opts: Vec<u32> = g
            .units()
            .iter()
            .filter(|u| u.ctrl == c.pi && !done.contains(&u.uid) && def(u.id).name == "Bomb")
            .map(|u| u.uid)
            .collect();
        let Some(x) = pick(g, c.pi, opts, true, "Hexplosive Minefield: kill a friendly Bomb", PickAi::Worst)? else {
            break;
        };
        done.push(x);
        let mut cc = c.clone();
        cc.prev = vec![x];
        g.run_eff(&Eff::Kill(O::Prev), &mut cc)?;
        n += 1;
    }
    g.players[c.pi].end_bombs += n;
    if n > 0 {
        g.log(Some(c.pi), format!("Hexplosive Minefield: {n} Bomb(s) will be played at end of turn"));
    }
    Ok(())
}
fn jarvan_ex(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = c.it else { return Ok(()) };
    let Some((id, at)) = g.gear(x).map(|e| (e.id, e.at)) else { return Ok(()) };
    let (true, Some(at)) = (def(id).kw.deploy, at) else { return Ok(()) };
    if !is_ready(g, c.src) {
        return Ok(());
    }
    let opts: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| u.ctrl == c.pi && g.loc_of(u.uid) != Some(Loc::Bf(at)) && g.can_move_to(u.uid, Dest::Bf(at)))
        .map(|u| u.uid)
        .collect();
    if opts.is_empty()
        || !h::pay_opt(g, c, 0, 0, 1, "exhaust and pay 1 Power to move a friendly unit to that battlefield")?
    {
        return Ok(());
    }
    g.set_exhausted(c.src, true);
    if let Some(u) = pick(g, c.pi, opts, false, "Jarvan IV: move which unit?", PickAi::Best)? {
        g.move_unit(u, Dest::Bf(at));
    }
    Ok(())
}
fn ksante(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi).map(|u| u.uid).collect();
    if let Some(x) =
        pick(g, c.pi, opts, false, "K'Sante: give a unit Assault equal to its Shield this turn", PickAi::Best)?
    {
        g.ksante.push(x);
        let n = g.name_of(x);
        g.log(Some(c.pi), format!("{n} has Assault equal to its Shield this turn"));
    }
    Ok(())
}
fn neeko(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let have: Vec<Cid> =
        std::iter::once(g.players[pi].legend.id).chain(g.players[pi].extra_legends.iter().map(|l| l.id)).collect();
    let mut ls: Vec<Cid> = defs()
        .iter()
        .enumerate()
        .filter(|(_, d)| d.ctype == CType::Legend && !d.token)
        .map(|(i, _)| Cid(i as u16))
        .filter(|id| !have.contains(id))
        .collect();
    ls.sort_by_key(|id| def(*id).name);
    ls.dedup_by_key(|id| def(*id).name);
    if ls.is_empty() {
        return Ok(());
    }
    let i = match g.ask(Req::Mode {
        p: pi,
        options: ls.iter().map(|id| def(*id).name.to_string()).collect(),
        prompt: "Neeko: add which legend to your Legend Zone?".into(),
    })? {
        Ans::Mode(i) => i.min(ls.len() - 1),
        _ => 0,
    };
    let uid = g.uid();
    g.players[pi].extra_legends.push(LegendObj { uid, id: ls[i], exhausted: false, ctrl: pi, empowered: false });
    g.log(Some(pi), format!("Neeko adds {} to the Legend Zone", def(ls[i]).name));
    Ok(())
}
fn riven_modes() -> Eff {
    Eff::ChooseFresh(vec![
        ("Buff me", Eff::Buff(O::Me)),
        (
            "Spend my buff to stun an enemy unit",
            custom(|g, c| {
                if g.unit(c.src).is_some_and(|u| u.buff) {
                    if let Some(u) = g.unit_mut(c.src) {
                        u.buff = false;
                    }
                    g.run_eff(&Eff::Stun(O::Pick(unit().enemy())), c)?;
                }
                Ok(())
            }),
        ),
        (
            "Spend my buff to ready me",
            custom(|g, c| {
                if g.unit(c.src).is_some_and(|u| u.buff) {
                    if let Some(u) = g.unit_mut(c.src) {
                        u.buff = false;
                    }
                    g.set_exhausted(c.src, false);
                }
                Ok(())
            }),
        ),
    ])
}
fn sera_ok(g: &Game, c: &Ctx) -> bool {
    g.units().iter().filter(|u| u.ctrl == c.pi && !u.exhausted).count() >= 3
}
fn sera(g: &mut Game, c: &mut Ctx) -> R<()> {
    let mut picked: Vec<u32> = vec![];
    for k in 0..3 {
        let opts: Vec<u32> = g
            .units()
            .iter()
            .filter(|u| u.ctrl == c.pi && !u.exhausted && !picked.contains(&u.uid))
            .map(|u| u.uid)
            .collect();
        let Some(x) =
            pick(g, c.pi, opts, false, &format!("Seraphine: exhaust a friendly unit ({} left)", 3 - k), PickAi::Worst)?
        else {
            break;
        };
        picked.push(x);
    }
    if picked.len() < 3 {
        return Ok(());
    }
    for &x in &picked {
        g.set_exhausted(x, true);
    }
    g.fire(When::YouExhaustThree, c.pi, None, None, 3);
    g.players[c.pi].next_spell_less += 2;
    g.log(Some(c.pi), "Seraphine: your next spell this turn costs 2 less");
    Ok(())
}
fn ball() -> Eff {
    Eff::Choose(vec![
        ("Draw 1", draw(1)),
        ("Deal 2 to enemy units here", Eff::Dmg(O::Each(unit().enemy().here()), N::C(2))),
    ])
}

pub fn add(r: &mut Reg) {
    // Origins
    // the AI casts it like card draw: it brings Hidden cards back (and makes hiding free)
    r.add("Guerilla Warfare", sc().spell(custom(guerilla)).ai(AiKind::Draw));
    r.add("Karma, Channeler", sc().on(YouRecycleCard, Eff::Buff(O::Pick(unit().friendly()))));
    r.add(
        "Mystic Reversal",
        sc().target(tg(spell(), "Take control of a spell", true)).spell(custom(reversal)).ai(AiKind::Counter),
    );
    r.add("Promising Future", sc().spell(custom(promising)));
    r.add("Reckoner's Arena", sc().on(HoldHere, custom(reckoner)));
    r.add(
        "Teemo, Swift Scout",
        sc().act_full(
            act("Put a Teemo unit into your hand", cost().e(1).t(), custom(teemo_hand)).when(Cond::Custom(teemo_ok)),
        ),
    );
    r.add(
        "The Dreaming Tree",
        sc().on(
            ChosenHere,
            custom(|g, c| {
                if first(g, c.pi, c.src, 7001) {
                    g.log(Some(c.pi), "The Dreaming Tree: draw 1");
                    g.draw(c.pi, 1);
                }
                Ok(())
            }),
        ),
    );
    r.add(
        "Unlicensed Armory",
        sc().act_full(
            act("Discard 1: protect a unit this turn", cost().t(), custom(armory))
                .when(Cond::Custom(|g, c| !g.players[c.pi].hand.is_empty())),
        ),
    );
    // Spiritforged
    r.add(
        "Akshan, Mischievous",
        sc().mods(PlayMods { extra_power: 2, ..Default::default() }).on_if(Play, Cond::Paid, custom(akshan)),
    );
    r.add(
        "Assembly Rig",
        sc().act_full(
            act("Recycle a unit from your trash: play a Mech", cost().e(1).p(1).t(), custom(rig))
                .when(Cond::Custom(|g, c| g.players[c.pi].trash.iter().any(|x| def(x.id).ctype == CType::Unit))),
        ),
    );
    r.add(
        "Fae Dragon",
        sc().on(Play, custom(fae_buffs)).on(
            YouSpendBuff,
            custom(|g, c| {
                gold(g, c.pi, "Fae Dragon");
                Ok(())
            }),
        ),
    );
    r.add("Renata Glasc, Chem-Baroness", sc().on(YouHold, custom(renata_hold)));
    r.add(
        "Gold",
        sc().act_full(
            act(
                "Add 1 Power",
                cost().t().kill(),
                seq(vec![
                    Eff::AddPower(N::C(1)),
                    iff(Cond::Custom(|g, c| renata_near(g, c.pi)), Eff::AddEnergy(N::C(1))),
                ]),
            )
            .mana(),
        ),
    );
    r.add(
        "Rumble, Hotheaded",
        sc().stat(Stat::AuraKw(unit().when(|g, _, x| super::sfd1::is_mech(g, x)), K::Assault(1)))
            .on(Conquer, custom(rumble)),
    );
    r.add(
        "Sivir, Battle Mistress",
        sc().on(YouRecycleRune, custom(sivir_gold)).on(
            EnemyDies,
            custom(|g, c| {
                g.set_exhausted(c.src, false);
                Ok(())
            }),
        ),
    );
    r.add(
        "Sivir, Mercenary",
        sc().stat(Stat::Might(2, Cond::Custom(|g, c| g.players[c.pi].power_spent >= 2)))
            .stat(Stat::Grant(K::Ganking, Cond::Custom(|g, c| g.players[c.pi].power_spent >= 2))),
    );
    r.add(
        "Temporal Portal",
        sc().act(
            "Your next spell this turn gets Repeat",
            cost().a(1).t(),
            custom(|g, c| {
                g.players[c.pi].repeat_next = true;
                g.log(Some(c.pi), "Temporal Portal: your next spell this turn has Repeat");
                Ok(())
            }),
        ),
    );
    r.add(
        "The Zero Drive",
        sc().act_full(
            act("Banish this: play the units banished with it", cost().e(3).p(1), custom(zero_drive))
                .when(Cond::Custom(held_any)),
        ),
    );
    r.add(
        "Yone, Blademaster",
        sc().on_if(
            Conquer,
            Cond::Custom(|_, c| c.x == 1),
            Eff::Dmg(O::Pick(unit().enemy().in_base()), N::Might(O::Me)),
        ),
    );
    // Unleashed
    r.add("Ashe, Focused", sc().on(Play, custom(ashe)));
    r.add(
        "Blast Cone",
        sc().on(Play, Eff::Move(O::MayPick(unit().enemy()), To::ChooseLoc)).on(YouMoveEnemy, custom(blast_cone)),
    );
    r.add(
        "Cursed Sarcophagus",
        sc().on(Play, custom(sarc_banish)).act_full(
            act("Play a unit banished with this", cost().t(), custom(sarc_play)).when(Cond::Custom(held_any)),
        ),
    );
    r.add(
        "Ivern, Friend to All",
        sc().on(Play, custom(ivern_tag)).on(Conquer, custom(ivern_score)).on(Hold, custom(ivern_score)),
    );
    r.add("Ivern, Green Father", sc().on(YouConquer, custom(brush_it)).on(YouHold, custom(brush_it)));
    r.add("Brush", sc().stat(Stat::AuraFn(brush_aura)).on(ScoreHere, custom(unbrush)));
    r.add("Jhin, Virtuoso", sc().on(YouPlaySpell, custom(jhin)));
    r.add(
        "Nami, Headstrong",
        sc().mods(PlayMods { extra_power: 1, ..Default::default() })
            .on_if(Play, Cond::Paid, Eff::Stun(O::Pick(unit().enemy())))
            .on(Hold, custom(nami_hold)),
    );
    r.add("Ripper's Bay", sc().on(BouncedHere, custom(ripper)));
    r.add(
        "Smite",
        sc().target(tg(unit().at_bf(), "Deal 3 to a unit at a battlefield", true))
            .spell(seq(vec![
                custom(|g, c| {
                    if let Some(x) = t(c, 0) {
                        g.players[c.pi].banish_on_death.push(x);
                    }
                    Ok(())
                }),
                dmg(O::T(0), 3),
            ]))
            .ai(AiKind::Dmg(3)),
    );
    r.add("Star Spring", sc().on(PlayHere, custom(star_spring)));
    r.add(
        "The Academy",
        sc().on(
            HoldHere,
            custom(|g, c| {
                g.players[c.pi].repeat_next = true;
                g.log(Some(c.pi), "The Academy: your next spell this turn has Repeat");
                Ok(())
            }),
        ),
    );
    r.add(
        "Undying Loyalty",
        sc().mods(PlayMods {
            extra: Some(ExtraCost {
                label: "Choose a Bird, Cat, Dog or Poro (2 less)",
                avail: loyal_avail,
                best: loyal_best,
                pay: loyal_pay,
                required: false,
            }),
            ..Default::default()
        })
        .spell(custom(loyalty)),
    );
    // Vendetta
    r.add(
        "Ambessa, Matriarch of War",
        sc().on(YouEmpower, custom(empower_self)).act_full(
            act(
                "Disempower: ready a unit",
                cost().a(1).t(),
                seq(vec![
                    custom(|g, c| {
                        set_power(g, c.src, false);
                        Ok(())
                    }),
                    Eff::Ready(O::T(0)),
                ]),
            )
            .when(E)
            .target(tg(unit().friendly(), "Ready which unit?", false)),
        ),
    );
    r.add(
        "Mel, Soul's Reflection",
        sc().on(YouEmpower, custom(empower_self)).act_full(
            act(
                "Disempower: -2 Might",
                cost().t(),
                seq(vec![
                    custom(|g, c| {
                        set_power(g, c.src, false);
                        Ok(())
                    }),
                    Eff::Might(O::T(0), N::C(-2), Dur::Turn),
                ]),
            )
            .when(E)
            .target(tg(unit().at_bf(), "Give which unit -2?", true)),
        ),
    );
    r.add("Dame the Despoiler", sc().on_if(Attack, E, custom(dame)).on_if(Defend, E, custom(dame)));
    r.add(
        "Decree of Focus",
        sc().target(tg(unit().friendly().when(focus_ok), "Give a friendly unit fighting Fury +4", false))
            .spell(might(O::T(0), 4))
            .ai(AiKind::Pump(4)),
    );
    r.add(
        "Decree of Rage",
        sc().stat(Stat::Uncounterable)
            .target(tg(unit().enemy().when(|g, _, x| has_dom(g, x, Dom::Calm)), "Deal 4 to an enemy Calm unit", true))
            .spell(dmg(O::T(0), 4))
            .ai(AiKind::Dmg(4)),
    );
    r.add(
        "Dominus",
        sc().target(tg(unit().friendly(), "Double a unit's Might", false))
            .spell(custom(dominus))
            .act("Ready me", cost().a(2), Eff::Ready(O::Me))
            .ai(AiKind::Pump(4)),
    );
    r.add("Endless Riches", sc().on(Play, custom(endless)));
    r.add("Fallen Feline", sc().on(Play, custom(feline)));
    r.add(
        "Glowstone",
        sc().act_full(act("Disempower this: give it to a player", cost().t(), custom(glow_give)).when(E))
            .on(EndTurn, custom(glow_end)),
    );
    r.add(
        "Jayce, Defender of Tomorrow",
        sc().act("Ready a gear", cost().e(1).t(), Eff::Ready(O::Pick(gear().friendly().exhausted()))).act_full(
            act(
                "Ready 2 gear",
                cost().e(1).t(),
                seq(vec![
                    Eff::Ready(O::Pick(gear().friendly().exhausted())),
                    Eff::Ready(O::MayPick(gear().friendly().exhausted())),
                ]),
            )
            .when(E),
        ),
    );
    r.add(
        "Kayle, Justified",
        sc().stat(Stat::MightFn(kayle_m))
            .stat(Stat::Grant(K::Deflect(3), Cond::Custom(kayle3)))
            .stat(Stat::Grant(K::Ganking, Cond::Custom(kayle3))),
    );
    r.add(
        "Nasus, Curator of the Sands",
        sc().on(YouPlayAny, custom(nasus_play))
            .on(YouUseAbility, custom(|g, c| if c.x >= 7 { nasus(g, c) } else { Ok(()) })),
    );
    r.add("Ol' Poro", sc().stat(Stat::PlayIf(|g, pi| g.players[pi].turns > 3)));
    r.add("Profiteer", sc().on(Play, custom(profiteer)));
    r.add("Ravenbloom Prefect", sc().on(OppPlaysGear, custom(ravenbloom)));
    r.add("Sanction", sc().spell(custom(sanction)));
    r.add("Shady Spectacles", sc().on(AttachedTo, custom(spectacles)));
    r.add(
        "Swain, Visionary",
        sc().on_if(Conquer, Cond::Custom(|g, c| g.players[c.pi].played_kinds & 7 == 7), Eff::Score(N::C(1))),
    );
    r.add(
        "Zed, Master of Shadows",
        sc().on(YouBanish, custom(empower_self)).act_full(
            act(
                "Disempower: discard 1, draw 1",
                cost().t(),
                seq(vec![
                    custom(|g, c| {
                        set_power(g, c.src, false);
                        Ok(())
                    }),
                    discard(1),
                    draw(1),
                ]),
            )
            .action()
            .when(E),
        ),
    );
    // Radiance
    r.add("Akali, Brash", sc().on(Move, custom(akali)));
    r.add(
        "Chronobreak",
        sc().mods(PlayMods {
            extra: Some(ExtraCost {
                label: "Pay Power to replay units",
                avail: |_, _, _| true,
                best: |_, _, _, _| {},
                pay: chrono_pay,
                required: false,
            }),
            ..Default::default()
        })
        .spell(custom(chronobreak)),
    );
    r.add(
        "Demacian Standard",
        sc().on(FriendlyAttacks, custom(standard)).on_if(
            YouHold,
            Cond::Custom(gear_here),
            may("Return Demacian Standard to hand", Eff::Bounce(O::Me)),
        ),
    );
    r.add(
        "Dockside Lock-Up",
        sc().on(Play, custom(lockup)).on_if(YouHold, Cond::Custom(gear_here), custom(lockup_hold)),
    );
    r.add(
        "Ekko, Boy Who Shattered Time",
        sc().act_full(
            act(
                "Disempower: next unit costs less and dies at end of turn",
                cost().t(),
                custom(|g, c| {
                    set_power(g, c.src, false);
                    g.players[c.pi].ekko = true;
                    g.log(
                        Some(c.pi),
                        "Ekko: your next unit this turn costs 2 Energy and 1 Power less, and dies at end of turn",
                    );
                    Ok(())
                }),
            )
            .when(E),
        ),
    );
    r.add("Encore", sc().spell(encore()).ai(AiKind::Dmg(2)));
    r.add(
        "Fanfare",
        sc().spell(custom(|g, c| {
            g.players[c.pi].fanfare = 3;
            g.log(Some(c.pi), "Fanfare: draw 1 for each of the next three units you play this turn");
            Ok(())
        }))
        .ai(AiKind::Draw),
    );
    r.add("Hexplosive Minefield", sc().spell(custom(minefield)));
    r.add("Jarvan IV, Exemplar of Demacia", sc().on(YouPlayAny, custom(jarvan_ex)));
    r.add(
        "K'Sante, Pride of Nazumah",
        sc().act("Give a unit Assault equal to its Shield", cost().e(1).t(), custom(ksante)),
    );
    r.add("Neeko, Blending In", sc().on(Play, custom(neeko)));
    r.add("Riven, Broken Blade", sc().on(Exhausted, riven_modes()));
    r.add(
        "Runeblade Anvil",
        sc().on(Play, custom(anvil)).on(Die, custom(anvil)).act("Kill this", cost().e(2).p(1).t().kill(), Eff::Nop),
    );
    r.add("Seraphine, Inspiring", sc().tr(trig(YouExhaustThree, may("Draw 1", draw(1))).once()));
    r.add(
        "Seraphine, Starry-Eyed Songstress",
        sc().act_full(
            act("Exhaust three friendly units: next spell costs 2 less", cost().t(), custom(sera))
                .when(Cond::Custom(sera_ok)),
        ),
    );
    r.add("The Ball", sc().on(Play, ball()).on(Move, ball()));
}
