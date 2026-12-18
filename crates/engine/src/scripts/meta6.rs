//! Meta-cycle cards, batch 6: items 199–231 of `--example metaplan --cards` (Xin Zhao, Lucian, LeBlanc, Poppy).

use super::h::{self, t};
use super::Reg;
use crate::cards::{def, CType, Cid};
use crate::game::*;
use crate::script::*;
use When::*;

fn two_in_base(g: &Game, c: &Ctx) -> bool {
    g.units()
        .iter()
        .filter(|u| u.ctrl == c.pi && u.uid != c.src && matches!(g.loc_of(u.uid), Some(Loc::Base(_))))
        .count()
        >= 2
}
fn hoard(g: &mut Game, c: &mut Ctx) -> R<()> {
    if h::pay_opt(g, c, 1, 0, 0, "pay 1 to play a Gold token")? {
        g.token(c.pi, Cid::named("Gold"), Dest::Base, false, false);
    }
    Ok(())
}
fn bf_index(g: &Game, src: u32) -> Option<usize> {
    g.bfs.iter().position(|b| b.uid == src)
}
/// Forbidding Waste: a unit here defending alone has -2.
fn waste(g: &Game, u: u32, src: u32) -> i32 {
    let (Some(bi), Some(sd), Some(x)) = (bf_index(g, src), g.showdown.as_ref(), g.unit(u)) else { return 0 };
    if !sd.combat || sd.bf != bi || x.ctrl != sd.def || g.loc_of(u) != Some(Loc::Bf(bi)) {
        return 0;
    }
    if g.bfs[bi].units.iter().filter(|v| v.ctrl == x.ctrl).count() == 1 {
        -2
    } else {
        0
    }
}
fn mournful(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(bi) = c.bf else { return Ok(()) };
    let mut opts: Vec<u32> = h::units_at(g, bi);
    opts.extend(g.players.iter().flat_map(|p| p.gear.iter()).filter(|x| x.at == Some(bi)).map(|x| x.uid));
    let opts: Vec<u32> = opts.into_iter().filter(|&x| g.can_choose(c.pi, x)).collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: true,
        prompt: "Mournful Spirit: you may kill a unit or gear here".into(),
        ai: PickAi::Theirs,
    })? {
        let mut cc = c.clone();
        cc.prev = vec![x];
        g.run_eff(&Eff::Kill(O::Prev), &mut cc)?;
    }
    Ok(())
}
fn small(d: &crate::cards::CardDef) -> bool {
    matches!(d.ctype, CType::Unit | CType::Gear) && d.energy <= 3 && d.power <= 1
}
fn remember(g: &mut Game, c: &mut Ctx) -> R<()> {
    for _ in 0..3 {
        let opts: Vec<u32> = g.players[c.pi].trash.iter().filter(|x| small(def(x.id))).map(|x| x.uid).collect();
        if opts.is_empty() {
            break;
        }
        let Ans::Uid(Some(x)) = g.ask_card(
            c.pi,
            opts,
            true,
            "Remember the Fallen: play a unit or gear from your trash (cost 3 or less, 1 Power or less)",
            &[],
        )?
        else {
            break;
        };
        if let Some((_, card)) = h::take_from_trash(g, x) {
            h::play_free(g, c.pi, card)?;
        }
    }
    Ok(())
}
fn challenge(g: &mut Game, c: &mut Ctx) -> R<()> {
    if let (Some(a), Some(b)) = (t(c, 0), t(c, 1)) {
        h::fight(g, a, b);
    }
    Ok(())
}
fn confront(g: &mut Game, c: &mut Ctx) -> R<()> {
    g.players[c.pi].units_ready = true;
    g.log(Some(c.pi), "Confront: units played this turn enter ready");
    Ok(())
}
fn near_win(g: &Game, c: &Ctx) -> bool {
    g.opps(c.pi).iter().any(|&o| g.players[o].points >= g.victory() - 3)
}
fn mixologist(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> = g.players[c.pi]
        .trash
        .iter()
        .filter(|x| {
            let d = def(x.id);
            d.ctype == CType::Unit && d.energy <= 3 && d.power <= 1 && x.uid != c.src
        })
        .map(|x| x.uid)
        .collect();
    if opts.is_empty() {
        return Ok(());
    }
    if let Ans::Uid(Some(x)) = g.ask_card(
        c.pi,
        opts,
        true,
        "Glasc Mixologist: you may play a unit (cost 3 or less, 1 Power or less) from your trash",
        &[],
    )? {
        if let Some((_, card)) = h::take_from_trash(g, x) {
            h::play_free(g, c.pi, card)?;
        }
    }
    Ok(())
}
fn at_this_bf(g: &Game, c: &Ctx, x: u32) -> bool {
    bf_index(g, c.src).is_some_and(|i| g.loc_of(x) == Some(Loc::Bf(i)))
}
fn beginning(g: &Game, _: &Ctx) -> bool {
    matches!(g.step, Step::Start | Step::Scoring)
}
fn retreat(g: &mut Game, c: &mut Ctx) -> R<()> {
    if let Some(x) = t(c, 0) {
        g.players[c.pi].retreat.push(x);
        g.log(
            Some(c.pi),
            format!("Tactical Retreat: {} will be saved the next time it would die this turn", g.name_of(x)),
        );
    }
    Ok(())
}
/// Play a ready Reflection token that copies `of`, with Temporary.
fn reflect(g: &mut Game, pi: usize, of: u32, dest: Dest) {
    let Some(id) = g.unit(of).map(|u| u.id) else { return };
    let r = g.token(pi, Cid::named("Reflection"), dest, true, true);
    if let Some(u) = g.unit_mut(r) {
        u.id = id;
        u.copy = true;
        u.temporary = true;
    }
    g.log(Some(pi), format!("The Reflection becomes a copy of {}", def(id).name));
}
fn mirror(g: &mut Game, c: &mut Ctx) -> R<()> {
    if let Some(x) = t(c, 0) {
        reflect(g, c.pi, x, Dest::Base);
    }
    Ok(())
}
fn leblanc(g: &mut Game, c: &mut Ctx) -> R<()> {
    let pi = c.pi;
    let Some(bi) = c.bf else { return Ok(()) };
    if g.players[pi].legend.exhausted || g.players[pi].hand.is_empty() {
        return Ok(());
    }
    let opts: Vec<u32> = h::units_at(g, bi);
    if opts.is_empty() {
        return Ok(());
    }
    let yes = matches!(
        g.ask(Req::YesNo {
            p: pi,
            prompt: format!("LeBlanc, Deceiver: discard 1 and exhaust to copy a unit at {}?", g.bf_name(bi)),
            card: Some(c.id),
            ai: true
        })?,
        Ans::Bool(true)
    );
    if !yes {
        return Ok(());
    }
    let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: pi,
        options: opts,
        optional: true,
        prompt: "LeBlanc, Deceiver: copy which unit?".into(),
        ai: PickAi::Best,
    })?
    else {
        return Ok(());
    };
    g.run_eff(&discard(1), c)?;
    g.set_exhausted(c.src, true);
    reflect(g, pi, x, Dest::Bf(bi));
    Ok(())
}
fn durand(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(bi) = bf_index(g, c.src) else { return Ok(()) };
    let opts: Vec<u32> = g.bfs[bi].units.iter().filter(|u| u.ctrl == c.pi).map(|u| u.uid).collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Durand Memorial: give a unit you control here Tank this combat".into(),
        ai: PickAi::Best,
    })? {
        let mut cc = c.clone();
        cc.prev = vec![x];
        g.run_eff(&Eff::Give(O::Prev, K::Tank, Dur::Turn), &mut cc)?;
    }
    Ok(())
}

pub fn add(r: &mut Reg) {
    r.add("Xin Zhao, Vigilant", sc().on_if(Play, Cond::Custom(two_in_base), Eff::Ready(O::Me)));
    r.add("Treasure Hoard", sc().on(ConquerHere, custom(hoard)));
    r.add(
        "Chakram Dancer",
        sc().on(Play, Eff::Give(O::Each(unit().friendly().other().here()), K::Shield(1), Dur::Turn)),
    );
    r.add(
        "Shadow's Call",
        sc().target(tg(
            unit().friendly().when(|g, _, x| g.unit(x).is_some_and(|u| !u.temporary)),
            "Choose a friendly unit without Temporary",
            false,
        ))
        .spell(seq(vec![Eff::Temporary(O::T(0)), draw(2)]))
        .ai(AiKind::Draw),
    );
    r.add("Forbidding Waste", sc().stat(Stat::AuraFn(waste)));
    r.add("Mournful Spirit", sc().on(Die, custom(mournful)));
    r.add("Remember the Fallen", sc().spell(custom(remember)).ai(AiKind::Token));
    r.add(
        "Cleave",
        sc().target(tg(unit(), "Give a unit Assault 3", false))
            .spell(Eff::Give(O::T(0), K::Assault(3), Dur::Turn))
            .ai(AiKind::Pump(3)),
    );
    r.add("Pouty Poro", sc());
    r.add(
        "Challenge",
        sc().target(tg(unit().friendly(), "Choose a friendly unit", false))
            .target(tg(unit().enemy(), "Choose an enemy unit", true))
            .spell(custom(challenge))
            .ai(AiKind::Dmg(3)),
    );
    r.add("Confront", sc().spell(seq(vec![custom(confront), draw(1)])).ai(AiKind::Draw));
    r.add("Doran's Blade", sc());
    r.add("Lucian, Merciless", sc().tr(trig(Conquer, Eff::Ready(O::Me)).once()));
    r.add("Trinity Force", sc());
    r.add("Lucian, Purifier", sc());
    r.add("Blighted Battleaxe", sc());
    r.add("Jhin, Murderous Artist", sc().on(Move, seq(vec![Eff::AddEnergy(N::C(1)), Eff::AddPower(N::C(1))])));
    r.add("Poppy, Paragon", sc().on_if(Play, Cond::Custom(near_win), seq(vec![Eff::Ready(O::Me), Eff::Xp(N::C(3))])));
    r.add("Watchful Sentry", sc().on(Die, draw(1)));
    r.add("Karthus, Eternal", sc());
    r.add("Windswept Hillock", sc().stat(Stat::AuraKw(unit().when(at_this_bf), K::Ganking)));
    r.add("Glasc Mixologist", sc().on(Die, custom(mixologist)));
    r.add("Ruined Rex", sc().on(Die, Eff::Dmg(O::Pick(unit().enemy()), N::C(4))));
    r.add("LeBlanc, Everywhere at Once", sc());
    r.add("LeBlanc, Fragmented", sc().on(Die, ifelse(Cond::Custom(beginning), draw(2), draw(1))));
    r.add(
        "Tactical Retreat",
        sc().target(tg(unit().friendly(), "Choose a friendly unit", false)).spell(custom(retreat)),
    );
    r.add("LeBlanc, Deceiver", sc().on(YouConquer, custom(leblanc)).on(YouHold, custom(leblanc)));
    r.add(
        "Mirror Image",
        sc().target(tg(unit(), "Choose a unit to copy", false)).spell(custom(mirror)).ai(AiKind::Token),
    );
    r.add("Protector's Shield", sc());
    r.add("Durand Memorial", sc().on(DefendHere, custom(durand)));
}
