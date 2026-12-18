//! Unleashed, part 1: Fury and Calm (UNL-001 – UNL-060 not already scripted).

use super::h::{self, t};
use super::Reg;
use crate::cards::{def, CType};
use crate::game::*;
use crate::script::*;
use When::*;

pub const PETS: [&str; 4] = ["Bird", "Cat", "Dog", "Poro"];
/// How many of Bird, Cat, Dog and Poro are among your units.
pub fn pet_tags(g: &Game, pi: usize) -> i32 {
    PETS.iter()
        .filter(|t| {
            g.units().iter().any(|u| {
                u.ctrl == pi
                    && (def(u.id).has_tag(t)
                        || def(u.id).name == **t
                        || g.extra_tags.get(&u.uid).is_some_and(|x| x == *t))
            })
        })
        .count() as i32
}
fn lvl(n: i32) -> Cond {
    Cond::Level(n)
}
fn monster_harpoon(g: &Game, c: &Ctx) -> i32 {
    if g.bfs.iter().any(|b| b.facedown.as_ref().is_some_and(|f| f.owner == c.pi)) {
        4
    } else {
        2
    }
}
fn beans(g: &mut Game, c: &mut Ctx) -> R<()> {
    if g.showdown.is_none() || g.gear(c.src).is_none_or(|x| x.exhausted) {
        return Ok(());
    }
    let yes = matches!(
        g.ask(Req::YesNo { p: c.pi, prompt: "Fresh Beans: exhaust to draw 1?".into(), card: Some(c.id), ai: true })?,
        Ans::Bool(true)
    );
    if yes {
        g.set_exhausted(c.src, true);
        g.draw(c.pi, 1);
    }
    Ok(())
}
fn vi_double(g: &mut Game, c: &mut Ctx) -> R<()> {
    let m = g.unit(c.src).map(|u| g.might(u).max(0)).unwrap_or(0);
    if let Some(u) = g.unit_mut(c.src) {
        u.temp += m;
    }
    Ok(())
}
fn signpost(g: &mut Game, c: &mut Ctx) -> R<()> {
    let opts: Vec<u32> = g.units().iter().filter(|u| u.ctrl == c.pi && !u.exhausted).map(|u| u.uid).collect();
    let Ans::Uid(Some(a)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Forgotten Signpost: exhaust a unit you control".into(),
        ai: PickAi::Best,
    })?
    else {
        return Ok(());
    };
    g.set_exhausted(a, true);
    let Some(l) = g.loc_of(a) else { return Ok(()) };
    let opts: Vec<u32> = g
        .units()
        .iter()
        .filter(|u| u.ctrl == c.pi && u.uid != a && g.loc_of(u.uid) != Some(l) && !u.no_move)
        .map(|u| u.uid)
        .collect();
    if let Ans::Uid(Some(b)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Forgotten Signpost: move another unit there".into(),
        ai: PickAi::Best,
    })? {
        g.move_unit(
            b,
            match l {
                Loc::Bf(i) => Dest::Bf(i),
                _ => Dest::Base,
            },
        );
    }
    Ok(())
}
fn ivern(g: &mut Game, c: &mut Ctx) -> R<()> {
    let before = g.players[c.pi].hand.len();
    super::meta4::look_draw_recycle(g, c.pi, 3, |d| d.ctype == CType::Unit, "Ivern", "a unit")?;
    let pet = g.players[c.pi].hand.len() > before
        && g.players[c.pi].hand.last().is_some_and(|x| PETS.iter().any(|t| def(x.id).has_tag(t)));
    if pet {
        g.run_eff(&Eff::Buff(O::Pick(unit().friendly())), c)?;
    }
    Ok(())
}
fn tentacles(g: &mut Game, c: &mut Ctx) -> R<()> {
    // enemy units with the same controller: choose that opponent first
    let o = if g.opps(c.pi).len() > 1 {
        g.pick_opp(c.pi, "whose units to move (Tricksy Tentacles)")?
    } else {
        g.leader_foe(c.pi)
    };
    let mut opts: Vec<Dest> = (0..g.bfs.len()).map(Dest::Bf).collect();
    opts.push(Dest::Base);
    let d = g.pick_loc(c.pi, opts, "Tricksy Tentacles: move enemy units to which location?")?;
    let mut budget = 8;
    let mut done: Vec<u32> = vec![];
    loop {
        let to = match d {
            Dest::Bf(i) => Some(Loc::Bf(i)),
            Dest::Base => Some(Loc::Base(o)),
        };
        let opts: Vec<u32> = g
            .units()
            .iter()
            .filter(|u| u.ctrl == o && !done.contains(&u.uid) && g.loc_of(u.uid) != to && g.might(u) <= budget)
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
            prompt: format!("Tricksy Tentacles: move an enemy unit ({budget} Might left)"),
            ai: PickAi::Theirs,
        })?
        else {
            break;
        };
        done.push(x);
        budget -= g.unit(x).map(|u| g.might(u)).unwrap_or(0);
        g.move_unit(x, d);
    }
    Ok(())
}
fn vex_follow(g: &mut Game, c: &mut Ctx) -> R<()> {
    let Some(Loc::Bf(b)) = c.it.and_then(|x| g.loc_of(x)) else { return Ok(()) };
    if g.loc_of(c.src) == Some(Loc::Bf(b)) || g.unit(c.src).is_none_or(|u| u.no_move) {
        return Ok(());
    }
    let yes = matches!(
        g.ask(Req::YesNo { p: c.pi, prompt: format!("Vex: move to {}?", g.bf_name(b)), card: Some(c.id), ai: true })?,
        Ans::Bool(true)
    );
    if yes {
        g.move_unit(c.src, Dest::Bf(b));
    }
    Ok(())
}
fn yuumi(g: &mut Game, c: &mut Ctx) -> R<()> {
    let l = g.loc_of(c.src);
    let opts: Vec<u32> =
        g.units().iter().filter(|u| u.ctrl == c.pi && u.uid != c.src && g.loc_of(u.uid) == l).map(|u| u.uid).collect();
    if let Ans::Uid(Some(x)) = g.ask(Req::PickUnit {
        p: c.pi,
        options: opts,
        optional: false,
        prompt: "Yuumi: give another unit here +3 Might and Tank".into(),
        ai: PickAi::Best,
    })? {
        let mut cc = c.clone();
        cc.prev = vec![x];
        g.run_eff(
            &seq(vec![Eff::Might(O::Prev, N::C(3), Dur::Turn), Eff::Give(O::Prev, K::Tank, Dur::Turn)]),
            &mut cc,
        )?;
    }
    Ok(())
}
fn played_token(g: &Game, c: &Ctx) -> bool {
    c.it.and_then(|x| g.unit(x)).is_some_and(|u| u.is_token())
}
fn my_token(g: &Game, c: &Ctx, x: u32) -> bool {
    g.unit(x).is_some_and(|u| u.ctrl == c.pi && u.is_token())
}
fn allay(g: &Game, c: &Ctx, x: u32) -> bool {
    let Some(l @ Loc::Bf(_)) = g.loc_of(c.src) else { return false };
    x != c.src && g.unit(x).is_some_and(|u| u.ctrl == c.pi) && g.loc_of(x) == Some(l)
}

pub fn add(r: &mut Reg) {
    r.add(
        "Arena Kingpin",
        sc().stat(Stat::EnterReadySelf).act_full(
            act("Give a unit +3 Might", cost().t(), might(O::T(0), 3)).target(tg(unit(), "Give which unit +3?", false)),
        ),
    );
    r.add("Mischievous Marai", sc().on(PlayToBf, dmg(O::Pick(unit().enemy().here()), 2)));
    r.add("Prepared Neophyte", sc().stat(Stat::Might(4, Cond::Custom(|g, c| g.players[c.pi].spent4))));
    r.add(
        "Revna the Lorekeeper",
        sc().on_if(YouPlaySpell, Cond::Custom(|g, c| g.players[c.pi].last_spell_energy >= 4), Eff::Ready(O::Me)),
    );
    r.add("Sharkling", sc());
    r.add(
        "Towering Pairofant",
        sc().on_if(Play, Cond::Custom(|g, _| g.players.iter().any(|p| p.deaths > 0)), Eff::Ready(O::Me)),
    );
    r.add("Upstage Comedy", sc().target(tg(unit(), "Ready a unit", false)).spell(Eff::Ready(O::T(0))));
    r.add(
        "Vault Breaker",
        sc().target(tg(unit(), "Give a unit Assault 2 and Ganking", false))
            .spell(seq(vec![Eff::Give(O::T(0), K::Assault(2), Dur::Turn), Eff::Give(O::T(0), K::Ganking, Dur::Turn)]))
            .ai(AiKind::Pump(2)),
    );
    r.add("Fresh Beans", sc().on(YouPlayUnit, custom(beans)));
    r.add(
        "Lord Broadmane",
        sc().on(Play, Eff::Give(O::Each(unit().friendly().other().here()), K::Assault(1), Dur::Turn)),
    );
    r.add(
        "Monster Harpoon",
        sc().target(tg(unit().at_bf(), "Deal 2 to a unit at a battlefield (4 with a facedown card)", true))
            .spell(Eff::Dmg(O::T(0), N::Custom(monster_harpoon)))
            .ai(AiKind::Dmg(2)),
    );
    r.add(
        "Right of Conquest",
        sc().spell(Eff::Draw(
            P::You,
            N::Custom(|g, c| 1 + g.bfs.iter().filter(|b| b.ctrl == Some(c.pi)).count() as i32),
        ))
        .ai(AiKind::Draw),
    );
    r.add("Scorchclaw", sc().stat(Stat::Might(1, lvl(3))).on_if(Play, lvl(3), Eff::Ready(O::Me)));
    r.add("Katarina, Reckless", sc().on(YouHide, Eff::Ready(O::Me)).on(YouPlayHidden, dmg(O::Pick(unit().enemy()), 2)));
    r.add("Rengar, Unseen", sc());
    r.add(
        "Xerath, Freed",
        sc().act_full(act("Deal 3 to a unit", cost().p(1).t(), dmg(O::T(0), 3)).when(Cond::AtBf).target(tg(
            unit(),
            "Deal 3 to which unit?",
            true,
        ))),
    );
    r.add("Inviolus Vox", sc().on(Conquer, might(O::Pick(unit().friendly()), 8)));
    r.add("Red Brambleback", sc().on(Conquer, Eff::Buff(O::Pick(unit().friendly()))));
    r.add("Vi, Hotheaded", sc().act("Double my Might", cost().e(2).p(1), custom(vi_double)));
    r.add(
        "Combat Experience",
        sc().target(tg(unit(), "Choose a unit", false))
            .spell(ifelse(lvl(6), might(O::T(0), 3), might(O::T(0), 1)))
            .ai(AiKind::Pump(1)),
    );
    r.add(
        "Double Trouble",
        sc().spell(custom(|g, c| {
            super::meta4::look_draw_recycle(g, c.pi, 3, |d| d.ctype == CType::Unit, "Double Trouble", "a unit")
        }))
        .ai(AiKind::Draw),
    );
    r.add("Frisky Hunter", sc().on(Play, token(Tok::Bird, 1, To::Here)));
    r.add("Herald of Spring", sc().on(Play, Eff::Xp(N::C(2))));
    let stunned_enemy = Cond::Custom(|g, c| g.units().iter().any(|u| g.foe(c.pi, u.ctrl) && u.stunned));
    r.add(
        "Monch",
        sc().stat(Stat::CostLess(N::Custom(|g, c| {
            if g.units().iter().any(|u| g.foe(c.pi, u.ctrl) && u.stunned) {
                2
            } else {
                0
            }
        })))
        .on_if(Play, stunned_enemy, Eff::Ready(O::Me)),
    );
    r.add("Mutated Mouser", sc());
    r.add(
        "Skyward Strike",
        sc().target(tg(unit().enemy(), "Move an enemy unit", true))
            .spell(seq(vec![Eff::Move(O::T(0), To::ChooseLoc), iff(lvl(6), Eff::Stun(O::Pick(unit().enemy())))])),
    );
    r.add("Wuju Apprentice", sc().on_if(Play, lvl(6), draw(1)));
    r.add("Allay, Eager Admirer", sc().stat(Stat::AuraKw(unit().when(allay), K::Deflect(1))));
    r.add("Enthusiastic Promoter", sc().on(Hold, Eff::Buff(O::Each(unit().here()))));
    r.add(
        "Flurry of Feathers",
        sc().spell(Eff::Choose(vec![
            ("Counter a spell", Eff::Counter(O::Pick(spell().harm()))),
            ("Play four Birds", token(Tok::Bird, 4, To::Base)),
        ]))
        .ai(AiKind::Token),
    );
    r.add(
        "Forgotten Signpost",
        sc().act_full(
            act("Exhaust a unit: move another to its location", cost().t(), custom(signpost))
                .action()
                .when(Cond::Custom(|g, c| g.units().iter().filter(|u| u.ctrl == c.pi).count() >= 2)),
        ),
    );
    r.add(
        "Friendship",
        sc().target(tg(unit(), "Choose a unit", false))
            .spell(Eff::Might(O::T(0), N::Custom(|g, c| pet_tags(g, c.pi)), Dur::Turn))
            .ai(AiKind::Pump(1)),
    );
    r.add("Mosstomper", sc().stat(Stat::Might(1, lvl(3))).stat(Stat::Grant(K::Deflect(1), lvl(3))));
    r.add("Trevor Snoozebottom", sc().on(Hold, Eff::Token(Tok::Sprite, N::C(1), To::Here, true)));
    r.add(
        "Honeyfruit",
        sc().on(Play, Eff::Exhaust(O::Me))
            .act_full(act("Add 1 Power", cost().t(), Eff::AddPower(N::C(1))).mana().when(Cond::Not(&Cond::Level(6))))
            .act_full(
                act("Add 1 Energy and 1 Power", cost().t(), seq(vec![Eff::AddEnergy(N::C(1)), Eff::AddPower(N::C(1))]))
                    .mana()
                    .when(Cond::Level(6)),
            ),
    );
    r.add("Ivern, Nurturer", sc().on(Play, custom(ivern)).on(Hold, custom(ivern)));
    r.add("Tricksy Tentacles", sc().spell(custom(tentacles)));
    r.add("Vex, Mocking", sc().on(YouStunEnemy, custom(vex_follow)));
    r.add("Yuumi, Magical Cat", sc().on(Attack, custom(yuumi)).on(Defend, custom(yuumi)));
    r.add("Alpha Wildclaw", sc());
    r.add(
        "Lillia, Protector of Dreams",
        sc().on_if(YouPlayUnit, Cond::Custom(played_token), might(O::Me, 1))
            .stat(Stat::AuraKw(unit().when(my_token), K::Tank)),
    );
    r.add("Vilemaw", sc().on(Hold, draw(1)));
    let _ = h::t;
    let _ = t;
}
