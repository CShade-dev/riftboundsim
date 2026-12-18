//! Origins, part 3: Order, legends, signature spells and battlefields (OGN-210 – OGN-297).

use super::h::{self, t};
use super::Reg;
use crate::cards::{def, CType};
use crate::game::*;
use crate::script::*;
use When::*;

fn forge_future(g: &mut Game, c: &mut Ctx) -> R<()> {
    for _ in 0..4 {
        let opts: Vec<u32> = g.players.iter().flat_map(|p| p.trash.iter().map(|x| x.uid)).collect();
        let Ans::Uid(Some(x)) =
            g.ask_card(c.pi, opts, true, "Forge of the Future: recycle a card from a trash (skip when done)", &[])?
        else {
            break;
        };
        for p in 0..g.players.len() {
            if let Some(i) = g.players[p].trash.iter().position(|y| y.uid == x) {
                let card = g.players[p].trash.remove(i);
                g.players[p].deck.push(card);
            }
        }
    }
    Ok(())
}
fn peak_guardian(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.buff_unit(c.pi, c.src);
    if let Some(l @ Loc::Bf(_)) = g.loc_of(c.src) {
        let others: Vec<u32> = g
            .units()
            .iter()
            .filter(|u| u.ctrl == c.pi && u.uid != c.src && g.loc_of(u.uid) == Some(l))
            .map(|u| u.uid)
            .collect();
        for x in others {
            g.buff_unit(c.pi, x);
        }
    }
    Ok(())
}
fn solari_chief(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> =
        g.units().iter().filter(|u| g.foe(c.pi, u.ctrl)).map(|u| u.uid).filter(|&u| g.can_choose(c.pi, u)).collect();
    let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Solari Chief: choose an enemy unit (killed if stunned, otherwise stunned)".into(),
        ai: PickAi::Theirs,
    })?
    else {
        return Ok(());
    };
    let mut cc = c.clone();
    cc.prev = vec![x];
    let e = if g.unit(x).is_some_and(|u| u.stunned) { Eff::Kill(O::Prev) } else { Eff::Stun(O::Prev) };
    g.run_eff(&e, &mut cc)
}
fn matron(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> = g.players[c.pi]
        .trash
        .iter()
        .filter(|x| {
            let d = def(x.id);
            d.ctype == CType::Unit && d.energy <= 3 && d.power <= 1
        })
        .map(|x| x.uid)
        .collect();
    if let Ans::Uid(Some(x)) = g.ask_card(
        c.pi,
        opts,
        true,
        "Spectral Matron: you may play a unit (cost 3 or less, 1 Power or less) from your trash",
        &[],
    )? {
        if let Some((_, card)) = h::take_from_trash(g, x) {
            h::play_free(g, c.pi, card)?;
        }
    }
    Ok(())
}
fn albus(g: &mut Game, c: &mut Ctx) -> R<()> {
    loop {
        let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi && u.buff).map(|u| u.uid).collect();
        if opts.is_empty() || g.players[c.pi].rune_deck.is_empty() {
            break;
        }
        let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p: c.pi,
            options: opts,
            optional: true,
            prompt: "Albus Ferros: spend a buff to channel 1 rune (skip when done)".into(),
            ai: PickAi::Worst,
        })?
        else {
            break;
        };
        if let Some(u) = g.unit_mut(x) {
            u.buff = false;
        }
        g.channel(c.pi, 1, true);
    }
    Ok(())
}
fn kings_edict(g: &mut Game, c: &mut Ctx) -> R<()> {
    // starting with the next player, each other player chooses a unit the caster doesn't control and nobody chose yet
    let n = g.players.len();
    let mut chosen: Vec<u32> = vec![];
    for k in 1..n {
        let o = (c.pi + k) % n;
        if g.out[o] {
            continue;
        }
        let opts: Vec<u32> =
            g.units().iter().filter(|u| u.ctrl != c.pi && !chosen.contains(&u.uid)).map(|u| u.uid).collect();
        if opts.is_empty() {
            break;
        }
        let (prompt, ai) = if n == 2 {
            ("King's Edict: choose one of your units to be killed", PickAi::Worst)
        } else {
            ("King's Edict: choose a unit to be killed (not the caster's)", PickAi::Theirs)
        };
        if let Ans::Uid(Some(x)) =
            g.ask(Req::PickUnit { p: o, options: opts, optional: false, prompt: prompt.into(), ai })?
        {
            chosen.push(x);
        }
    }
    if !chosen.is_empty() {
        let mut cc = c.clone();
        cc.prev = chosen;
        g.run_eff(&Eff::Kill(O::Prev), &mut cc)?;
    }
    Ok(())
}
fn baited_hook(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == pi).map(|u| u.uid).collect();
    let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: pi,
        options: opts,
        optional: false,
        prompt: "Baited Hook: kill a friendly unit".into(),
        ai: PickAi::Worst,
    })?
    else {
        return Ok(());
    };
    let m = g.unit(x).map(|u| g.might(u)).unwrap_or(0);
    let mut cc = c.clone();
    cc.prev = vec![x];
    g.run_eff(&Eff::Kill(O::Prev), &mut cc)?;
    let n = g.players[pi].deck.len().min(5);
    let mut top: Vec<Card> = g.players[pi].deck.drain(..n).collect();
    let opts: Vec<u32> =
        top.iter().filter(|y| def(y.id).ctype == CType::Unit && def(y.id).might <= m + 1).map(|y| y.uid).collect();
    if let Ans::Uid(Some(y)) =
        g.ask_card(pi, opts, true, format!("Baited Hook: you may play a unit with Might {} or less", m + 1), &top)?
    {
        if let Some(i) = top.iter().position(|z| z.uid == y) {
            let card = top.remove(i);
            h::play_free(g, pi, card)?;
        }
    }
    g.players[pi].deck.extend(top);
    Ok(())
}
/// Divine Judgment: a player keeps `n` of `items` and loses the rest.
fn keep(g: &mut Game, p: usize, items: Vec<u32>, n: usize, what: &str, extra: &[Card]) -> R<Vec<u32>> {
    let mut kept = vec![];
    while kept.len() < n && kept.len() < items.len() {
        let opts: Vec<u32> = items.iter().copied().filter(|x| !kept.contains(x)).collect();
        let a = if extra.is_empty() {
            g.ask(Req::PickUnit {
                p,
                options: opts.clone(),
                optional: false,
                prompt: format!("Divine Judgment: keep {what} ({} of {n})", kept.len() + 1),
                ai: PickAi::Best,
            })?
        } else {
            g.ask_card(
                p,
                opts.clone(),
                false,
                format!("Divine Judgment: keep {what} ({} of {n})", kept.len() + 1),
                extra,
            )?
        };
        match a {
            Ans::Uid(Some(x)) => kept.push(x),
            _ => kept.push(opts[0]),
        }
    }
    Ok(items.into_iter().filter(|x| !kept.contains(x)).collect())
}
fn divine_judgment(g: &mut Game, c: &mut Ctx) -> R<()> {
    for k in 0..2 {
        let p = (c.pi + k) % 2;
        let units: Vec<u32> = g.units().iter().filter(|u| u.ctrl == p).map(|u| u.uid).collect();
        for x in keep(g, p, units, 2, "a unit", &[])? {
            if let Some((u, _)) = g.take_unit(x) {
                for q in g.players.iter_mut() {
                    for e in q.gear.iter_mut() {
                        if e.attached == Some(x) {
                            e.attached = None;
                        }
                    }
                }
                if !u.is_token() {
                    g.players[u.owner].deck.push(Card { uid: u.uid, id: u.orig_id.unwrap_or(u.id) });
                }
            }
        }
        let gear: Vec<u32> = g.players[p].gear.iter().filter(|x| x.ctrl == p).map(|x| x.uid).collect();
        for x in keep(g, p, gear, 2, "a gear", &[])? {
            if let Some(i) = g.players[p].gear.iter().position(|y| y.uid == x) {
                let e = g.players[p].gear.remove(i);
                if !def(e.id).token {
                    g.players[e.owner].deck.push(Card { uid: e.uid, id: e.id });
                }
            }
        }
        while g.players[p].runes.len() > 2 {
            let r = g.players[p].runes.remove(0);
            g.players[p].rune_deck.push(r);
        }
        let hand: Vec<Card> = g.players[p].hand.clone();
        for x in keep(g, p, hand.iter().map(|y| y.uid).collect(), 2, "a card in hand", &hand)? {
            if let Some(i) = g.players[p].hand.iter().position(|y| y.uid == x) {
                let card = g.players[p].hand.remove(i);
                g.players[p].deck.push(card);
            }
        }
    }
    g.log(Some(c.pi), "Divine Judgment: each player keeps 2 units, 2 gear, 2 runes and 2 cards in hand");
    Ok(())
}
fn voli_legend(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = c.it else { return Ok(()) };
    if g.players[c.pi].legend.exhausted || !g.unit(x).is_some_and(|u| g.mighty(u)) {
        return Ok(());
    }
    let yes = matches!(
        g.ask(Req::YesNo {
            p: c.pi,
            prompt: "Volibear: exhaust to channel 1 rune exhausted?".into(),
            card: Some(c.id),
            ai: true
        })?,
        Ans::Bool(true)
    );
    if yes {
        g.set_exhausted(c.src, true);
        g.channel(c.pi, 1, true);
    }
    Ok(())
}
fn stormbringer(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    let bi = h::pick_bf(g, c.pi, "Stormbringer: choose a battlefield")?;
    let m = g.unit(x).map(|u| g.might(u).max(0)).unwrap_or(0);
    let en: Vec<u32> = g.bfs[bi].units.iter().filter(|u| g.foe(c.pi, u.ctrl)).map(|u| u.uid).collect();
    g.log(Some(c.pi), format!("Stormbringer deals {m} to each enemy unit at {}", g.bf_name(bi)));
    for e in en {
        let k = m + g.bonus_dmg(e);
        g.deal_damage(e, k);
    }
    g.move_unit(x, Dest::Bf(bi));
    Ok(())
}
fn guillotine(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    if c.legion || g.players[c.pi].played >= 2 {
        g.run_eff(&Eff::Kill(O::T(0)), c)
    } else {
        g.players[c.pi].guillotine.push(x);
        g.log(Some(c.pi), format!("Noxian Guillotine: {} dies the next time it takes damage this turn", g.name_of(x)));
        Ok(())
    }
}
fn bf_ctrl_is_me(g: &Game, c: &Ctx) -> bool {
    c.bf.is_some_and(|b| g.bfs[b].ctrl == Some(c.pi))
}
fn fox_fire(g: &mut Game, c: &mut Ctx) -> R<()> {
    let bi = h::pick_bf(g, c.pi, "Fox-Fire: choose a battlefield")?;
    let mut budget = 4;
    let mut done: Vec<u32> = vec![];
    loop {
        let opts: Vec<u32> = g.bfs[bi]
            .units
            .iter()
            .filter(|u| !done.contains(&u.uid) && g.might(u) <= budget)
            .map(|u| u.uid)
            .filter(|&u| g.can_choose(c.pi, u))
            .collect();
        if opts.is_empty() {
            break;
        }
        let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
            p: c.pi,
            options: opts,
            optional: true,
            prompt: format!("Fox-Fire: kill a unit there ({budget} Might left)"),
            ai: PickAi::Theirs,
        })?
        else {
            break;
        };
        done.push(x);
        budget -= g.unit(x).map(|u| g.might(u)).unwrap_or(0);
        let mut cc = c.clone();
        cc.prev = vec![x];
        g.run_eff(&Eff::Kill(O::Prev), &mut cc)?;
    }
    Ok(())
}
fn dragons_rage(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    g.run_eff(&Eff::Move(O::T(0), To::ChooseLoc), c)?;
    let Some(l) = g.loc_of(x) else { return Ok(()) };
    let opts: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| g.foe(c.pi, u.ctrl) && u.uid != x && g.loc_of(u.uid) == Some(l))
        .map(|u| u.uid)
        .collect();
    if let Ans::Uid(Some(y)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Dragon's Rage: choose another enemy unit there to fight it".into(),
        ai: PickAi::Theirs,
    })? {
        h::fight(g, x, y);
    }
    Ok(())
}
fn yasuo_legend(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    match g.loc_of(x) {
        Some(Loc::Base(_)) => {
            let bi = h::pick_bf(g, c.pi, "Yasuo: move it to which battlefield?")?;
            g.move_unit(x, Dest::Bf(bi));
        }
        _ => g.move_unit(x, Dest::Base),
    }
    Ok(())
}
fn last_breath(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    g.set_exhausted(x, false);
    let opts: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| g.foe(c.pi, u.ctrl) && matches!(g.loc_of(u.uid), Some(Loc::Bf(_))))
        .map(|u| u.uid)
        .filter(|&u| g.can_choose(c.pi, u))
        .collect();
    if let Ans::Uid(Some(e)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Last Breath: deal its Might to an enemy unit at a battlefield".into(),
        ai: PickAi::Theirs,
    })? {
        let m = g.unit(x).map(|u| g.might(u).max(0)).unwrap_or(0) + g.bonus_dmg(e);
        g.log(Some(c.pi), format!("{} deals {m} to {}", g.name_of(x), g.name_of(e)));
        g.deal_damage(e, m);
    }
    Ok(())
}
fn zenith(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(x) = t(c, 0) else { return Ok(()) };
    g.run_eff(&Eff::Stun(O::T(0)), c)?;
    let Some(Loc::Bf(bi)) = g.loc_of(x) else { return Ok(()) };
    let opts: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| u.ctrl == c.pi && g.loc_of(u.uid) != Some(Loc::Bf(bi)) && !u.no_move)
        .map(|u| u.uid)
        .collect();
    if let Ans::Uid(Some(y)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Zenith Blade: you may move a friendly unit there".into(),
        ai: PickAi::Best,
    })? {
        g.move_unit(y, Dest::Bf(bi));
    }
    Ok(())
}
fn siphon(g: &mut Game, c: &mut Ctx) -> R<()> {
    let bi = h::pick_bf(g, c.pi, "Siphon Power: choose a battlefield")?;
    let us: Vec<(u32, bool)> = g.bfs[bi].units.iter().map(|u| (u.uid, u.ctrl == c.pi)).collect();
    for (x, mine) in us {
        if let Some(u) = g.unit_mut(x) {
            if mine {
                u.temp += 1;
            } else {
                u.minus += 1;
            }
        }
    }
    Ok(())
}
fn bullet_time(g: &mut Game, c: &mut Ctx) -> R<()> {
    let d = def(c.id);
    let max = (0..=12)
        .take_while(|&n| {
            g.pay_plan(c.pi, &Cost { power: n, dom: d.domain, dom2: d.domains[1], ..Default::default() }).is_some()
        })
        .last()
        .unwrap_or(0);
    if max == 0 {
        return Ok(());
    }
    let opts: Vec<String> = (1..=max).map(|n| format!("Pay {n}")).collect();
    let Ans::Mode(i) = g.ask(Req::Mode { p: c.pi, options: opts, prompt: "Bullet Time: how much Power?".into() })?
    else {
        return Ok(());
    };
    let n = i as i32 + 1;
    if let Some(plan) = g.pay_plan(c.pi, &Cost { power: n, dom: d.domain, dom2: d.domains[1], ..Default::default() }) {
        g.apply_pay(c.pi, &plan);
    }
    let bi = h::pick_bf(g, c.pi, "Bullet Time: choose a battlefield")?;
    let en: Vec<u32> = g.bfs[bi].units.iter().filter(|u| g.foe(c.pi, u.ctrl)).map(|u| u.uid).collect();
    g.log(Some(c.pi), format!("Bullet Time deals {n} to each enemy unit at {}", g.bf_name(bi)));
    for e in en {
        let k = n + g.bonus_dmg(e);
        g.deal_damage(e, k);
    }
    Ok(())
}
fn bf_units_mine(g: &Game, c: &Ctx) -> Vec<u32> {
    match g.bfs.iter().position(|b| b.uid == c.src) {
        Some(i) => g.bfs[i].units.iter().filter(|u| u.ctrl == c.pi).map(|u| u.uid).collect(),
        None => vec![],
    }
}
fn fortified(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts = bf_units_mine(g, c);
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Fortified Position: give a unit Shield 2 this combat".into(),
        ai: PickAi::Best,
    })? {
        let mut cc = c.clone();
        cc.prev = vec![x];
        g.run_eff(&Eff::Give(O::Prev, K::Shield(2), Dur::Turn), &mut cc)?;
    }
    Ok(())
}
fn navori(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(bi) = g.bfs.iter().position(|b| b.uid == c.src) else { return Ok(()) };
    let opts: Vec<u32> = h::units_at(g, bi);
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Navori Fighting Pit: buff a unit here".into(),
        ai: PickAi::Mine,
    })? {
        g.buff_unit(c.pi, x);
    }
    Ok(())
}
fn hallowed(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    if g.players[pi].champion.is_some() {
        return Ok(());
    }
    let id = g.players[pi].champion_id;
    let Some(i) = g.players[pi].trash.iter().position(|x| x.id == id) else { return Ok(()) };
    let yes = matches!(
        g.ask(Req::YesNo {
            p: pi,
            prompt: "Hallowed Tomb: return your Chosen Champion to your Champion Zone?".into(),
            card: Some(c.id),
            ai: true
        })?,
        Ans::Bool(true)
    );
    if yes {
        let card = g.players[pi].trash.remove(i);
        g.players[pi].champion = Some(card);
        g.log(Some(pi), "Hallowed Tomb returns the Chosen Champion");
    }
    Ok(())
}
fn first_turn(g: &Game, c: &Ctx) -> bool {
    g.players[c.pi].turns == 1
}

pub fn add(r: &mut Reg) {
    r.add("Daring Poro", sc());
    r.add(
        "Forge of the Future",
        sc().on(Play, token(Tok::Recruit, 1, To::Base)).act(
            "Kill this: recycle up to 4 cards from trashes",
            cost().kill(),
            custom(forge_future),
        ),
    );
    r.add("Petty Officer", sc());
    r.add("Trifarian Gloryseeker", sc().on_if(Play, Cond::Legion, Eff::Buff(O::Me)));
    r.add("Vanguard Captain", sc().on_if(Play, Cond::Legion, token(Tok::Recruit, 2, To::Here)));
    r.add("Vanguard Sergeant", sc());
    r.add(
        "Facebreaker",
        sc().target(tg(unit().friendly().at_bf(), "Stun a friendly unit at a battlefield", false))
            .target(tg(unit().enemy().same_as_t0(), "Stun an enemy unit at the same battlefield", true))
            .spell(seq(vec![Eff::Stun(O::T(0)), Eff::Stun(O::T(1))]))
            .ai(AiKind::Stun),
    );
    r.add("Peak Guardian", sc().on(Play, custom(peak_guardian)));
    r.add("Solari Chief", sc().on(Play, custom(solari_chief)));
    r.add("Spectral Matron", sc().on(Play, custom(matron)));
    r.add("Symbol of the Solari", sc());
    r.add("Vengeance", sc().target(tg(unit(), "Kill a unit", true)).spell(Eff::Kill(O::T(0))).ai(AiKind::Kill));
    r.add("Albus Ferros", sc().on(Play, custom(albus)));
    r.add("Harnessed Dragon", sc().on(Play, Eff::Kill(O::Pick(unit().enemy()))));
    r.add("King's Edict", sc().spell(custom(kings_edict)).ai(AiKind::Kill));
    r.add("Leona, Determined", sc().on(Attack, Eff::Stun(O::Pick(unit().enemy().here()))));
    r.add("Machine Evangel", sc().on(Die, token(Tok::Recruit, 3, To::Base)));
    r.add("Shen, Kinkou", sc());
    r.add(
        "Baited Hook",
        sc().act_full(
            act("Kill a friendly unit: look for a bigger one", cost().e(1).p(1).t(), custom(baited_hook))
                .when(Cond::Exists(unit().friendly())),
        ),
    );
    r.add(
        "Darius, Executioner",
        sc().on_if(Play, Cond::Legion, Eff::Ready(O::Me)).stat(Stat::Aura(unit().friendly().other().here(), 1)),
    );
    r.add("Divine Judgment", sc().spell(custom(divine_judgment)));
    r.add(
        "Seal of Unity",
        sc().act_full(
            act(
                "Add 1 Order Power",
                cost().t(),
                custom(|g, c| {
                    g.players[c.pi].pool_dom.push(crate::cards::Dom::Order);
                    Ok(())
                }),
            )
            .mana(),
        ),
    );
    r.add("Icathian Rain", sc().target(tg(unit(), "Deal 2 to a unit", true)).spell(dmg(O::T(0), 2)).ai(AiKind::Dmg(2)));
    r.add("Volibear, Relentless Storm", sc().on(YouPlayUnit, custom(voli_legend)));
    r.add(
        "Stormbringer",
        sc().target(tg(unit().friendly().in_base(), "Choose a friendly unit in your base", false))
            .spell(custom(stormbringer))
            .ai(AiKind::Dmg(4)),
    );
    r.add(
        "Darius, Hand of Noxus",
        sc().act_full(
            act("Add 1 Energy (Legion)", cost().t(), Eff::AddEnergy(N::C(1)))
                .mana()
                .when(Cond::Custom(|g, c| g.players[c.pi].played >= 1)),
        ),
    );
    r.add(
        "Noxian Guillotine",
        sc().target(tg(unit(), "Choose a unit", true)).spell(custom(guillotine)).ai(AiKind::Kill),
    );
    r.add(
        "Ahri, Nine-Tailed Fox",
        sc().on_if(EnemyAttacks, Cond::Custom(bf_ctrl_is_me), Eff::MinusMight(O::It, N::C(1))),
    );
    r.add("Fox-Fire", sc().spell(custom(fox_fire)).ai(AiKind::Kill));
    r.add(
        "Lee Sin, Blind Monk",
        sc().act_full(act("Buff a friendly unit", cost().e(1).t(), Eff::Buff(O::T(0))).target(tg(
            unit().friendly(),
            "Buff which unit?",
            false,
        ))),
    );
    r.add("Dragon's Rage", sc().target(tg(unit().enemy(), "Move an enemy unit", true)).spell(custom(dragons_rage)));
    r.add(
        "Yasuo, Unforgiven",
        sc().act_full(act("Move a friendly unit to or from base", cost().e(2).t(), custom(yasuo_legend)).target(tg(
            unit().friendly(),
            "Move which unit?",
            false,
        ))),
    );
    r.add(
        "Last Breath",
        sc().target(tg(unit().friendly(), "Ready a friendly unit", false))
            .spell(custom(last_breath))
            .ai(AiKind::Dmg(4)),
    );
    r.add("Leona, Radiant Dawn", sc().on(YouStunEnemy, Eff::Buff(O::Pick(unit().friendly()))));
    r.add(
        "Zenith Blade",
        sc().target(tg(unit().enemy().at_bf(), "Stun an enemy unit at a battlefield", true))
            .spell(custom(zenith))
            .ai(AiKind::Stun),
    );
    r.add("Siphon Power", sc().spell(custom(siphon)).ai(AiKind::PumpAll));
    r.add(
        "Miss Fortune, Bounty Hunter",
        sc().act_full(act("Give a unit Ganking", cost().t(), Eff::Give(O::T(0), K::Ganking, Dur::Turn)).target(tg(
            unit().friendly(),
            "Give which unit Ganking?",
            false,
        ))),
    );
    r.add("Bullet Time", sc().spell(custom(bullet_time)).ai(AiKind::Dmg(2)));
    r.add("Aspirant's Climb", sc());
    r.add("Back-Alley Bar", sc().on(MoveFromHere, might(O::It, 1)));
    r.add("Bandle Tree", sc());
    r.add("Fortified Position", sc().on(DefendHere, custom(fortified)));
    r.add("Hallowed Tomb", sc().on(HoldHere, custom(hallowed)));
    r.add("Navori Fighting Pit", sc().on(HoldHere, custom(navori)));
    r.add("Obelisk of Power", sc().on_if(Begin, Cond::Custom(first_turn), Eff::Channel(N::C(1), false)));
    r.add("The Arena's Greatest", sc().on_if(Begin, Cond::Custom(first_turn), Eff::Score(N::C(1))));
    r.add("Vilemaw's Lair", sc());
}
