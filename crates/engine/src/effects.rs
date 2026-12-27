//! Events, static abilities and the effect interpreter: how scripts act on the game.

use crate::cards::*;
use crate::game::*;
use crate::script::*;
use std::mem::discriminant;

fn kval(k: K) -> i32 {
    match k {
        K::Assault(n) | K::Shield(n) | K::Deflect(n) | K::Hunt(n) | K::Disarm(n) => n.max(1),
        _ => 1,
    }
}
fn same(a: K, b: K) -> bool {
    discriminant(&a) == discriminant(&b)
}

impl Game {
    // ------------------------------------------------------------------ objects
    /// Every board object: units, gear, legends.
    pub fn all_objects(&self) -> Vec<u32> {
        let mut v: Vec<u32> = self.unit_uids();
        for p in &self.players {
            v.extend(p.gear.iter().map(|g| g.uid));
            v.push(p.legend.uid);
        }
        v
    }
    /// Objects whose abilities are active: (uid, card, controller, battlefield index if it is a battlefield).
    /// (An iterator, not a list: the statics ask for it for every unit they look at, and building a
    /// list each time was a good part of the AI's search. Collect it to change the game meanwhile.)
    pub(crate) fn listeners(&self) -> impl Iterator<Item = (u32, Cid, usize, Option<usize>)> + '_ {
        let players = self.players.iter().flat_map(|p| {
            std::iter::once((p.legend.uid, p.legend.id, p.idx, None))
                .chain(p.extra_legends.iter().map(move |l| (l.uid, l.id, p.idx, None)))
                .chain(p.gear.iter().map(|g| (g.uid, g.id, g.ctrl, None)))
                .chain(p.base.iter().map(|u| (u.uid, u.id, u.ctrl, None)))
        });
        let bfs = self.bfs.iter().enumerate().flat_map(|(i, b)| {
            b.units.iter().map(|u| (u.uid, u.id, u.ctrl, None)).chain(std::iter::once((
                b.uid,
                b.id,
                b.ctrl.unwrap_or(usize::MAX),
                Some(i),
            )))
        });
        players.chain(bfs)
    }
    pub(crate) fn obj_ctx(&self, uid: u32) -> Ctx {
        let (id, ctrl) = match self.obj(uid) {
            Some((id, c, _)) => (id, c),
            None => match self.bfs.iter().find(|b| b.uid == uid) {
                Some(b) => (b.id, b.ctrl.unwrap_or(0)),
                None => (Cid(0), 0),
            },
        };
        let pc = self.played_ctx.get(&uid);
        Ctx {
            pi: ctrl,
            src: uid,
            id,
            legion: pc.is_some_and(|p| p.legion),
            paid: pc.is_some_and(|p| p.paid),
            showed: pc.is_some_and(|p| p.showed),
            from_hidden: pc.is_some_and(|p| p.src_bf.is_some()),
            from_hand: pc.is_some_and(|p| p.from_hand),
            ..Default::default()
        }
    }
    pub fn is_empowered(&self, uid: u32) -> bool {
        if let Some(u) = self.unit(uid) {
            return u.empowered;
        }
        if let Some(g) = self.gear(uid) {
            return g.empowered;
        }
        self.players.iter().any(|p| {
            (p.legend.uid == uid && p.legend.empowered) || p.extra_legends.iter().any(|l| l.uid == uid && l.empowered)
        })
    }

    // ------------------------------------------------------------------ events
    /// Something happened: queue every matching triggered ability on the board.
    pub(crate) fn fire(&mut self, w: When, pi: usize, it: Option<u32>, bf: Option<usize>, x: i32) {
        let mut ls: Vec<_> = self.listeners().collect();
        for p in &self.players {
            for c in &p.trash {
                if def(c.id).script.stats.iter().any(|s| matches!(s, Stat::InTrash)) {
                    ls.push((c.uid, c.id, p.idx, None));
                }
            }
        }
        for (src, id, ctrl, sbf) in ls {
            let d = def(id);
            for (i, t) in d.script.trigs.iter().enumerate() {
                let hit = t.on == w || (t.on == When::OtherFriendlyExhausted && w == When::Exhausted);
                if !hit {
                    continue;
                }
                let ok = match t.on {
                    When::Play
                    | When::PlayToBf
                    | When::PlayFromHidden
                    | When::Attack
                    | When::Defend
                    | When::Conquer
                    | When::Hold
                    | When::Move
                    | When::MoveToBf
                    | When::Exhausted
                    | When::Empowered
                    | When::WinCombat
                    | When::Chosen
                    | When::Readied
                    | When::CombatEnds => it == Some(src),
                    When::AttachedTo => it == Some(src) || (x > 0 && x as u32 == src && self.gear(src).is_some()),
                    When::Die | When::Discarded | When::Killed => false,
                    When::YouConquer
                    | When::YouHold
                    | When::YouPlayAny
                    | When::YouPlaySpell
                    | When::YouPlayUnit
                    | When::YouPlayHidden
                    | When::YouPlayOnOppTurn
                    | When::YouDiscard
                    | When::YouChannel
                    | When::YouDraw
                    | When::Begin
                    | When::EndTurn
                    | When::YouHide
                    | When::YouWinCombat
                    | When::YouChooseFriendly
                    | When::YouPlayNotFromHand
                    | When::MainStart
                    | When::YouStunEnemy
                    | When::YouBuff
                    | When::YouReadyUnit
                    | When::YouKillWithSpell
                    | When::YouUnitMighty
                    | When::YouDrawSecond
                    | When::YouUseGearAbility
                    | When::FriendlyGearDies
                    | When::YouEmpower
                    | When::YouBanish
                    | When::YouRecycleRune
                    | When::YouSpendBuff
                    | When::YouMoveEnemy
                    | When::YouUseAbility
                    | When::YouExhaustThree
                    | When::YouRecycleCard => {
                        (sbf.is_none() && ctrl == pi && it != Some(src))
                            || (sbf.is_some()
                                && matches!(
                                    t.on,
                                    When::YouPlaySpell
                                        | When::YouPlayUnit
                                        | When::YouPlayAny
                                        | When::Begin
                                        | When::YouUseGearAbility
                                ))
                    }
                    When::FriendlyDies
                    | When::OtherFriendlyExhausted
                    | When::FriendlyAttacks
                    | When::FriendlyMoves
                    | When::FriendlyDefends => sbf.is_none() && self.friendly(ctrl, pi, id) && it != Some(src),
                    When::EnemyDies
                    | When::OppPlaysUnit
                    | When::OppPlaysSpell
                    | When::EnemyAttacks
                    | When::EnemyMoves
                    | When::OppScores
                    | When::OppPlaysGear => sbf.is_none() && self.foe(ctrl, pi),
                    When::ConquerHere
                    | When::HoldHere
                    | When::DefendHere
                    | When::AttackHere
                    | When::PlayHere
                    | When::HideHere
                    | When::ScoreHere => sbf.is_some() && sbf == bf,
                    When::MoveFromHere | When::BouncedHere | When::ChosenHere => sbf.is_some() && sbf == bf,
                    When::ShowdownHere => {
                        if sbf.is_some() {
                            sbf == bf
                        } else {
                            bf.is_some_and(|b| self.loc_of(src) == Some(crate::game::Loc::Bf(b)))
                        }
                    }
                };
                if !ok {
                    continue;
                }
                let owner = if sbf.is_some() || ctrl > 1 { pi } else { ctrl };
                self.queue_trig(owner, src, id, i, it, bf, x);
                // Svellsongur copies the equipped unit's text: its triggers happen once more
                if self.unit(src).is_some() {
                    for _ in 0..self.attached_to(src).iter().filter(|e| def(e.id).name == "Svellsongur").count() {
                        self.queue_trig(owner, src, id, i, it, bf, x);
                    }
                }
            }
        }
        // triggers given to a unit this turn (Relentless Pursuit): only events about that unit
        for (u, sid, i) in self.granted_trigs.clone() {
            let Some(t) = def(sid).script.trigs.get(i) else { continue };
            if t.on != w || it != Some(u) {
                continue;
            }
            let Some(ctrl) = self.unit(u).map(|x| x.ctrl) else { continue };
            self.queue_trig(ctrl, u, sid, i, it, bf, x);
        }
    }
    /// An event about a card that just left the board (died, was discarded): only its own script listens.
    pub(crate) fn fire_card(&mut self, w: When, pi: usize, id: Cid, uid: u32, bf: Option<usize>) {
        // Karthus, Eternal: your Deathknell effects trigger an additional time (each Karthus)
        let amp = if w == When::Die && def(id).deathknell {
            self.players[pi]
                .gear
                .iter()
                .filter(|x| def(x.id).name == "Detonation Amplifier" && x.at.is_some() && x.at == bf)
                .count()
        } else {
            0
        };
        let times = 1
            + amp
            + if w == When::Die && def(id).deathknell {
                self.units().iter().filter(|u| u.ctrl == pi && def(u.id).name == "Karthus, Eternal").count()
            } else {
                0
            };
        for _ in 0..times {
            for (i, t) in def(id).script.trigs.iter().enumerate() {
                if t.on == w {
                    self.queue_trig(pi, uid, id, i, Some(uid), bf, 0);
                }
            }
        }
    }
    fn queue_trig(&mut self, owner: usize, src: u32, id: Cid, i: usize, it: Option<u32>, bf: Option<usize>, x: i32) {
        let t = &def(id).script.trigs[i];
        if owner > 1 {
            return;
        }
        if t.once_turn && self.players[owner].once.contains(&(src, i as u32)) {
            return;
        }
        if let Some(c) = &t.cond {
            let mut ctx = self.obj_ctx(src);
            ctx.pi = owner;
            ctx.it = it;
            ctx.bf = bf;
            ctx.x = x;
            ctx.id = id;
            ctx.src = src;
            if !self.cond(c, &ctx) {
                return;
            }
        }
        if t.once_turn {
            self.players[owner].once.push((src, i as u32));
        }
        let d = def(id);
        let label = if t.label.is_empty() { d.name.to_string() } else { format!("{} ({})", d.name, t.label) };
        self.trig(owner, &label, crate::game::Trig::Ab { src, id, idx: i, it, bf, x });
    }

    // ------------------------------------------------------------------ conditions & filters
    pub fn cond(&self, c: &Cond, ctx: &Ctx) -> bool {
        match c {
            Cond::Legion => ctx.legion || self.players[ctx.pi].played >= 2,
            Cond::Level(n) => self.players[ctx.pi].xp >= *n,
            Cond::Empowered => self.is_empowered(ctx.src),
            Cond::ShowedOff => ctx.showed,
            Cond::Paid => ctx.paid,
            Cond::Repeat => ctx.repeat,
            Cond::Discarded => self.players[ctx.pi].discarded > 0,
            Cond::MyTurn => self.active == ctx.pi,
            Cond::NotMyTurn => self.active != ctx.pi,
            Cond::AtBf => self.at_bf(ctx.src),
            Cond::FromHidden => ctx.from_hidden,
            Cond::FromHand => ctx.from_hand,
            Cond::Mighty => self.unit(ctx.src).is_some_and(|u| self.might_with(u, Some(None), None) >= 5),
            Cond::Exists(f) => self.all_objects().into_iter().any(|o| self.fmatch(f, ctx, o)),
            Cond::Not(c) => !self.cond(c, ctx),
            Cond::Custom(f) => f(self, ctx),
        }
    }
    /// Where the source of `ctx` is ("here").
    fn here(&self, ctx: &Ctx) -> Option<Loc> {
        self.loc_of(ctx.src).or(ctx.bf.map(Loc::Bf))
    }
    pub fn fmatch(&self, f: &F, ctx: &Ctx, uid: u32) -> bool {
        // what is it, and who controls it
        let (id, ctrl, exhausted, unit) = match f.kind {
            Kind::Spell | Kind::SpellOrAbility => match self.chain.iter().find(|c| c.id == uid) {
                Some(ChainItem { kind: ChainKind::Spell { card, .. }, pi, .. }) => (card.id, *pi, false, None),
                Some(ChainItem { kind: ChainKind::Ability { ab_src, .. }, pi, .. })
                    if f.kind == Kind::SpellOrAbility =>
                {
                    (*ab_src, *pi, false, None)
                }
                _ => return false,
            },
            _ => {
                if let Some(u) = self.unit(uid) {
                    if !matches!(f.kind, Kind::Unit | Kind::UnitOrGear) {
                        return false;
                    }
                    (u.id, u.ctrl, u.exhausted, Some(u))
                } else if let Some(g) = self.gear(uid) {
                    if !matches!(f.kind, Kind::Gear | Kind::UnitOrGear | Kind::Equipment) {
                        return false;
                    }
                    if f.kind == Kind::Equipment && !def(g.id).equipment {
                        return false;
                    }
                    (g.id, g.ctrl, g.exhausted, None)
                } else {
                    return false;
                }
            }
        };
        match f.side {
            Side::Friendly if !self.friendly(ctx.pi, ctrl, ctx.id) => return false,
            Side::Enemy if !self.foe(ctx.pi, ctrl) => return false,
            _ => {}
        }
        if f.other && uid == ctx.src {
            return false;
        }
        if f.zone != Zone::Any && !matches!(f.kind, Kind::Spell | Kind::SpellOrAbility) {
            let loc = self.loc_of(uid);
            let ok = match f.zone {
                Zone::Any => true,
                Zone::Bf => matches!(loc, Some(Loc::Bf(_))),
                Zone::Base => matches!(loc, Some(Loc::Base(_))),
                Zone::Here => loc.is_some() && loc == self.here(ctx),
                Zone::NotHere => loc != self.here(ctx),
                Zone::SameAsT0 => {
                    ctx.targets.first().is_some_and(|&t| t != 0 && self.loc_of(t) == loc)
                        && matches!(loc, Some(Loc::Bf(_)))
                }
                Zone::BfOfIt => ctx.bf.is_some_and(|b| loc == Some(Loc::Bf(b))),
            };
            if !ok {
                return false;
            }
        }
        let d = def(id);
        if let Some(t) = f.tag {
            if !d.has_tag(t) {
                return false;
            }
        }
        if let Some(r) = f.ready {
            if exhausted == r {
                return false;
            }
        }
        if let Some(t) = f.token {
            if d.token != t {
                return false;
            }
        }
        if let Some(n) = f.cost_max {
            if d.energy > n {
                return false;
            }
        }
        if let Some(n) = f.power_max {
            if d.power > n {
                return false;
            }
        }
        if let Some(u) = unit {
            if f.max_might.is_some() || f.min_might.is_some() {
                let m = self.might(u);
                if let Some(n) = f.max_might {
                    if m > n {
                        return false;
                    }
                }
                if let Some(n) = f.min_might {
                    if m < n {
                        return false;
                    }
                }
            }
            if f.damaged && u.damage <= 0 {
                return false;
            }
            if let Some(s) = f.stunned {
                if u.stunned != s {
                    return false;
                }
            }
        } else if (f.max_might.is_some() || f.min_might.is_some() || f.damaged)
            && !matches!(f.kind, Kind::Spell | Kind::SpellOrAbility)
        {
            return false;
        }
        if let Some(cf) = f.custom {
            if !cf(self, ctx, uid) {
                return false;
            }
        }
        true
    }
    /// Can `pi` choose this object with a spell or ability? (Opponents' "can't be chosen" units can't.)
    pub fn can_choose(&self, pi: usize, uid: u32) -> bool {
        if let Some(u) = self.unit(uid) {
            if self.foe(pi, u.ctrl)
                && (self.kw_n(u, K::CantBeChosen) > 0
                    || def(u.id).script.stats.iter().any(|s| matches!(s, Stat::Untargetable)))
            {
                return false;
            }
            if self.foe(pi, u.ctrl) {
                for s in &def(u.id).script.stats {
                    if let Stat::UntargetableUnless(c) = s {
                        if !self.cond(c, &self.obj_ctx(uid)) {
                            return false;
                        }
                    }
                }
            }
            if self.foe(pi, u.ctrl) {
                let l = self.loc_of(uid);
                let m = self.might(u);
                if self.units().iter().any(|w| {
                    w.ctrl == u.ctrl
                        && w.uid != uid
                        && def(w.id).name == "Alpha Wildclaw"
                        && self.loc_of(w.uid) == l
                        && self.might(w) > m
                }) {
                    return false;
                }
            }
        }
        true
    }

    // ------------------------------------------------------------------ statics
    pub(crate) fn static_might(&self, u: &Unit, loc: Option<Loc>) -> i32 {
        let mut m = 0;
        let d = def(u.id);
        if !d.script.stats.is_empty() {
            let ctx = self.obj_ctx(u.uid);
            for s in &d.script.stats {
                match s {
                    Stat::Might(n, c) if self.cond(c, &ctx) => m += n,
                    Stat::MightFn(f) => m += f(self, u.uid, u.uid),
                    _ => {}
                }
            }
        }
        for p in &self.players {
            for g in &p.gear {
                if g.attached == Some(u.uid) {
                    m += def(g.id).might;
                }
            }
        }
        for (src, id, _ctrl, sbf) in self.listeners() {
            let sd = def(id);
            if sd.script.stats.is_empty() {
                continue;
            }
            let mut ctx: Option<Ctx> = None;
            for s in &sd.script.stats {
                match s {
                    Stat::Aura(f, n) if src != u.uid || !f.other => {
                        let c = ctx.get_or_insert_with(|| self.obj_ctx(src));
                        if self.fmatch(f, c, u.uid) {
                            m += n;
                        }
                    }
                    Stat::Here(n) => {
                        if let (Some(b), Some(Loc::Bf(l))) = (sbf, loc) {
                            if b == l {
                                m += n;
                            }
                        }
                    }
                    Stat::AuraFn(f) if src != u.uid => m += f(self, u.uid, src),
                    _ => {}
                }
            }
        }
        m
    }
    /// The total value of a keyword on a unit (Assault 2 + Assault 1 = 3; Tank = 1).
    pub fn kw_n(&self, u: &Unit, k: K) -> i32 {
        let d = def(u.id);
        let printed = |d: &CardDef| match k {
            K::Assault(_) => d.kw.assault,
            K::Shield(_) => d.kw.shield,
            K::Tank => d.kw.tank as i32,
            K::Ganking => d.kw.ganking as i32,
            K::Deflect(_) => d.kw.deflect,
            K::Backline => d.kw.backline as i32,
            K::Hunt(_) => d.kw.hunt,
            K::Temporary => d.kw.temporary as i32,
            K::Ambush => d.kw.ambush as i32,
            K::Disarm(_) => d.kw.disarm,
            K::CantBeChosen => 0,
        };
        let mut n = printed(d);
        if matches!(k, K::Assault(_)) && self.ksante.contains(&u.uid) {
            n += self.kw_n(u, K::Shield(0));
        }
        for (g, _) in &u.kws {
            if same(*g, k) {
                n += kval(*g);
            }
        }
        if !d.script.stats.is_empty() {
            let ctx = self.obj_ctx(u.uid);
            for s in &d.script.stats {
                if let Stat::Grant(g, c) = s {
                    if same(*g, k) && self.cond(c, &ctx) {
                        n += kval(*g);
                    }
                }
            }
        }
        for p in &self.players {
            for g in &p.gear {
                if g.attached == Some(u.uid) {
                    let gd = def(g.id);
                    n += printed(gd);
                    if matches!(k, K::Assault(_))
                        && gd.equipment
                        && def(self.players[g.ctrl].legend.id).name == "Lucian, Purifier"
                    {
                        n += 1;
                    }
                    let gctx = self.obj_ctx(g.uid);
                    for s in &gd.script.stats {
                        if let Stat::Grant(x, c) = s {
                            if same(*x, k) && self.cond(c, &gctx) {
                                n += kval(*x);
                            }
                        }
                    }
                }
            }
        }
        for (src, id, _, _) in self.listeners() {
            let sd = def(id);
            for s in &sd.script.stats {
                if let Stat::AuraKw(f, x) = s {
                    if same(*x, k) {
                        let c = self.obj_ctx(src);
                        if self.fmatch(f, &c, u.uid) {
                            n += kval(*x);
                        }
                    }
                }
            }
        }
        n
    }
    pub(crate) fn kw_card(&self, id: Cid, k: K) -> bool {
        let d = def(id);
        match k {
            K::Ambush => {
                d.kw.ambush || d.script.stats.iter().any(|s| matches!(s, Stat::Grant(K::Ambush, Cond::Custom(_))))
            }
            _ => false,
        }
    }
    pub(crate) fn ambush_anywhere(&self, id: Cid) -> bool {
        def(id).name == "Rengar, Trophy Hunter"
    }
    pub(crate) fn enters_ready(&self, pi: usize, id: Cid, dest: Dest) -> bool {
        let d = def(id);
        if d.ctype != CType::Unit {
            return false;
        }
        if d.script.stats.iter().any(|s| matches!(s, Stat::EnterReadySelf)) {
            return true;
        }
        if self.players[pi].next_unit_ready {
            return true;
        }
        for (src, sid, ctrl, _) in self.listeners() {
            if ctrl != pi || src == 0 {
                continue;
            }
            for s in &def(sid).script.stats {
                if let Stat::EnterReady(f) = s {
                    if let Some(t) = f.tag {
                        if !d.has_tag(t) {
                            continue;
                        }
                    }
                    // a condition on it (Master Yi, Wuju Master: only at Level 11)
                    if let Some(c) = f.custom {
                        if !c(self, &Ctx { pi, src, id: sid, ..Default::default() }, 0) {
                            continue;
                        }
                    }
                    match f.zone {
                        Zone::Bf => {
                            if !matches!(dest, Dest::Bf(i) if self.bfs[i].ctrl == Some(pi)) {
                                continue;
                            }
                        }
                        Zone::Base if dest != Dest::Base => {
                            continue;
                        }
                        _ => {}
                    }
                    if f.other || true {
                        return true;
                    }
                }
            }
        }
        false
    }
    pub(crate) fn cost_reduction(&self, pi: usize, id: Cid) -> i32 {
        let d = def(id);
        let ctx = Ctx { pi, id, ..Default::default() };
        d.script.stats.iter().map(|s| if let Stat::CostLess(n) = s { self.eval_n(n, &ctx) } else { 0 }).sum()
    }
    pub(crate) fn spell_discount(&self, pi: usize) -> i32 {
        let mut n = 0;
        for (src, id, ctrl, sbf) in self.listeners() {
            if ctrl != pi || sbf.is_some() {
                continue;
            }
            for s in &def(id).script.stats {
                if let Stat::SpellsCostLess(k, c) = s {
                    if self.cond(c, &self.obj_ctx(src)) {
                        n += k;
                    }
                }
            }
        }
        n
    }
    /// Buff a unit (a +1 Might buff if it has none) and tell listeners.
    pub(crate) fn buff_unit(&mut self, by: usize, uid: u32) {
        let Some(u) = self.unit_mut(uid) else { return };
        let was = u.buff;
        u.buff = true;
        let lee = def(u.id).name == "Lee Sin, Ascetic";
        if was && lee {
            u.perm += 1;
        }
        let ctrl = u.ctrl;
        if ctrl == by {
            self.fire(When::YouBuff, by, Some(uid), None, 0);
        }
    }
    /// Esteemed Hierophant: with 7+ runes, enemy spells and abilities can't damage it.
    pub(crate) fn hierophant(&self, t: u32, by: usize) -> bool {
        self.unit(t).is_some_and(|u| {
            self.foe(by, u.ctrl) && def(u.id).name == "Esteemed Hierophant" && self.players[u.ctrl].runes.len() >= 7
        })
    }
    /// Gangplank, Naval (Empowered): chosen by a spell or ability that would stun, shrink or bounce him, he gets +3 instead.
    pub(crate) fn gangplank(&mut self, t: u32, ctx: &Ctx) -> bool {
        let hit = self.unit(t).is_some_and(|u| def(u.id).name == "Gangplank, Naval" && u.empowered)
            && (ctx.targets.contains(&t) || ctx.prev.contains(&t));
        if hit {
            if let Some(u) = self.unit_mut(t) {
                u.temp += 3;
            }
            self.log(Some(ctx.pi), "Gangplank shrugs it off: +3 Might instead");
        }
        hit
    }
    /// Mageseeker Warden at a battlefield: spells and abilities can't ready units and gear its controller's opponents control.
    pub(crate) fn warden_blocks_ready(&self, t: u32) -> bool {
        let Some((_, c, _)) = self.obj(t) else { return false };
        self.units().iter().any(|w| {
            self.foe(c, w.ctrl)
                && def(w.id).name == "Mageseeker Warden"
                && matches!(self.loc_of(w.uid), Some(crate::game::Loc::Bf(_)))
        })
    }
    /// Ahri, Confident: an enemy unit at her battlefield had its Might reduced.
    pub(crate) fn reduced_might(&mut self, t: u32, _by: usize) {
        let Some((c, l)) = self.unit(t).map(|u| (u.ctrl, self.loc_of(t))) else { return };
        let ahris: Vec<u32> = self
            .units()
            .iter()
            .filter(|a| self.foe(c, a.ctrl) && def(a.id).name == "Ahri, Confident" && self.loc_of(a.uid) == l)
            .map(|a| a.uid)
            .collect();
        for a in ahris {
            if let Some(u) = self.unit_mut(a) {
                u.temp += 1;
            }
        }
    }
    /// Heal, exhaust and recall a unit instead of it dying.
    pub(crate) fn save_unit(&mut self, uid: u32, pi: usize, by: &str) -> bool {
        let nm = self.name_of(uid);
        if let Some(u) = self.unit_mut(uid) {
            u.damage = 0;
            u.exhausted = true;
        }
        self.recall(uid);
        self.log(Some(pi), format!("{by}: {nm} is healed, exhausted and recalled instead"));
        true
    }
    /// Bonus damage a spell or ability deals to a unit (Void Gate).
    pub(crate) fn bonus_dmg(&self, uid: u32) -> i32 {
        match self.loc_of(uid) {
            Some(crate::game::Loc::Bf(i))
                if def(self.bfs[i].id).script.stats.iter().any(|s| matches!(s, Stat::BonusDamageHere)) =>
            {
                1
            }
            _ => 0,
        }
    }
    pub(crate) fn no_combat_damage(&self, u: &Unit) -> bool {
        let l = self.loc_of(u.uid);
        if self.units().iter().any(|v| {
            self.foe(u.ctrl, v.ctrl)
                && def(v.id).name == "Vilemaw"
                && self.loc_of(v.uid) == l
                && self.might(v) > self.might(u)
        }) {
            return true;
        }
        def(u.id).script.stats.iter().any(|s| match s {
            Stat::NoCombatDamage => true,
            Stat::NoCombatDamageUnless(c) => !self.cond(c, &self.obj_ctx(u.uid)),
            _ => false,
        })
    }
    pub(crate) fn show_off_ok(&self, card: Cid, other: Cid) -> bool {
        def(card).script.play.show_off_q.is_none_or(|q| q(def(other)))
    }

    /// Death replacement (Sett, The Boss): a buffed unit that would die may be healed, exhausted and recalled instead.
    pub(crate) fn try_save(&mut self, uid: u32) -> R<bool> {
        let Some(u) = self.unit(uid) else { return Ok(false) };
        let pi = u.ctrl;
        if let Some(i) = self.players[pi].armory.iter().position(|&x| x == uid) {
            let d = def(self.players[pi].legend.id);
            let c = crate::game::Cost { power: 1, dom: d.domain, dom2: d.domains[1], ..Default::default() };
            if self.pay_plan(pi, &c).is_some() {
                let nm = self.name_of(uid);
                let yes = matches!(
                    self.ask(crate::game::Req::YesNo {
                        p: pi,
                        prompt: format!("Unlicensed Armory: pay 1 Power to save {nm}?"),
                        card: None,
                        ai: true
                    })?,
                    crate::game::Ans::Bool(true)
                );
                if yes {
                    self.players[pi].armory.remove(i);
                    let plan = self.pay_plan(pi, &c).unwrap();
                    self.apply_pay(pi, &plan);
                    return Ok(self.save_unit(uid, pi, "Unlicensed Armory"));
                }
            }
        }
        if let Some(i) = self.players[pi].retreat.iter().position(|&x| x == uid) {
            self.players[pi].retreat.remove(i);
            let nm = self.name_of(uid);
            if let Some(u) = self.unit_mut(uid) {
                u.damage = 0;
                u.exhausted = true;
            }
            self.recall(uid);
            self.log(Some(pi), format!("Tactical Retreat saves {nm}: it's healed, exhausted and recalled"));
            return Ok(true);
        }
        // Soraka, Wanderer: another unit you control at her battlefield with less Might is saved
        let (here, m) = (self.loc_of(uid), self.unit(uid).map(|u| self.might(u)).unwrap_or(0));
        if self.units().iter().any(|s| {
            s.ctrl == pi
                && s.uid != uid
                && def(s.id).name == "Soraka, Wanderer"
                && self.loc_of(s.uid) == here
                && self.might(s) > m
        }) {
            return Ok(self.save_unit(uid, pi, "Soraka, Wanderer"));
        }
        // Mordekaiser, Twice Slain: once a turn, kill another friendly unit to save him
        if self.unit(uid).is_some_and(|u| def(u.id).name == "Mordekaiser, Twice Slain")
            && !self.players[pi].once.contains(&(uid, 7777))
        {
            let opts: Vec<u32> = self.units().iter().filter(|u| u.ctrl == pi && u.uid != uid).map(|u| u.uid).collect();
            if !opts.is_empty() {
                if let crate::game::Ans::Uid(Some(x)) = self.ask(crate::game::Req::PickUnit {
                    p: pi,
                    options: opts,
                    optional: true,
                    prompt: "Mordekaiser would die: kill another friendly unit to save him?".into(),
                    ai: crate::game::PickAi::Worst,
                })? {
                    self.players[pi].once.push((uid, 7777));
                    self.kill_unit(x);
                    return Ok(self.save_unit(uid, pi, "Mordekaiser, Twice Slain"));
                }
            }
        }
        // Altar of Blood: a unit there dying in combat may be saved for [A][A][A]
        if let (Some(crate::game::Loc::Bf(b)), Some(sd)) = (here, self.showdown.as_ref()) {
            if sd.combat && sd.bf == b && def(self.bfs[b].id).name == "Altar of Blood" {
                let c = crate::game::Cost { rainbow: 3, ..Default::default() };
                if self.pay_plan(pi, &c).is_some() {
                    let nm = self.name_of(uid);
                    let yes = matches!(
                        self.ask(crate::game::Req::YesNo {
                            p: pi,
                            prompt: format!("Altar of Blood: pay 3 Power to save {nm}?"),
                            card: None,
                            ai: true
                        })?,
                        crate::game::Ans::Bool(true)
                    );
                    if yes {
                        let plan = self.pay_plan(pi, &c).unwrap();
                        self.apply_pay(pi, &plan);
                        return Ok(self.save_unit(uid, pi, "Altar of Blood"));
                    }
                }
            }
        }
        if let Some(z) =
            self.players[pi].gear.iter().find(|x| x.ctrl == pi && def(x.id).name == "Zhonya's Hourglass").map(|x| x.uid)
        {
            let nm = self.name_of(uid);
            self.kill_gear(z);
            if let Some(u) = self.unit_mut(uid) {
                u.damage = 0;
                u.exhausted = true;
            }
            self.recall(uid);
            self.log(Some(pi), format!("Zhonya's Hourglass is killed instead: {nm} is healed, exhausted and recalled"));
            return Ok(true);
        }
        let Some(u) = self.unit(uid) else { return Ok(false) };
        if !u.buff {
            return Ok(false);
        }
        let leg = self.players[pi].legend.clone();
        if def(leg.id).name != "Sett, The Boss" || leg.exhausted {
            return Ok(false);
        }
        let cost = Cost { power: 1, dom: def(leg.id).domain, dom2: def(leg.id).domains[1], ..Default::default() };
        if self.pay_plan(pi, &cost).is_none() {
            return Ok(false);
        }
        let nm = self.name_of(uid);
        let yes = matches!(
            self.ask(Req::YesNo {
                p: pi,
                prompt: format!(
                    "Sett, The Boss: {nm} would die. Pay 1 Power, exhaust Sett and spend its buff to save it?"
                ),
                card: Some(leg.id),
                ai: true
            })?,
            Ans::Bool(true)
        );
        if !yes {
            return Ok(false);
        }
        let plan = self.pay_plan(pi, &cost).unwrap();
        self.apply_pay(pi, &plan);
        self.set_exhausted(leg.uid, true);
        if let Some(u) = self.unit_mut(uid) {
            u.buff = false;
            u.damage = 0;
            u.exhausted = true;
        }
        self.recall(uid);
        self.log(Some(pi), format!("Sett, The Boss saves {nm}: it's healed, exhausted and recalled"));
        Ok(true)
    }

    // ------------------------------------------------------------------ values
    pub fn eval_n(&self, n: &N, ctx: &Ctx) -> i32 {
        match n {
            N::C(v) => *v,
            N::Might(o) => {
                let id = match o {
                    O::Me => Some(ctx.src),
                    O::It => ctx.it,
                    O::T(k) => ctx.targets.get(*k as usize).copied(),
                    O::Prev => ctx.prev.first().copied(),
                    O::Holder => self.gear(ctx.src).and_then(|g| g.attached),
                    _ => None,
                };
                id.and_then(|i| self.unit(i)).map(|u| self.might(u)).unwrap_or(0)
            }
            N::Count(f) => self.all_objects().into_iter().filter(|&o| self.fmatch(f, ctx, o)).count() as i32,
            N::Hand(p) => self.players[self.p_of(*p, ctx)[0]].hand.len() as i32,
            N::Trash(p) => self.players[self.p_of(*p, ctx)[0]].trash.len() as i32,
            N::Xp => self.players[ctx.pi].xp,
            N::X => ctx.x,
            N::Custom(f) => f(self, ctx),
        }
    }
    /// Like `p_of`, but "an opponent" with several to choose from is the controller's choice.
    fn p_pick(&mut self, p: P, ctx: &Ctx, why: &str) -> R<Vec<usize>> {
        if p == P::Opp && self.opps(ctx.pi).len() > 1 {
            return Ok(vec![self.pick_opp(ctx.pi, why)?]);
        }
        Ok(self.p_of(p, ctx))
    }
    fn p_of(&self, p: P, ctx: &Ctx) -> Vec<usize> {
        match p {
            // "an opponent" outside a choice: the one closest to winning (Eff::Draw/Discard/Burn ask instead, see `p_pick`)
            P::You => vec![ctx.pi],
            P::Opp => vec![self.leader_foe(ctx.pi)],
            P::Each => {
                let mut v = vec![ctx.pi];
                v.extend(self.live().into_iter().filter(|&p| p != ctx.pi));
                v
            }
            P::CtrlOfIt => vec![ctx.it.and_then(|i| self.obj(i)).map(|o| o.1).unwrap_or(ctx.pi)],
            P::CtrlOfT0 => vec![ctx.targets.first().and_then(|i| self.obj(*i)).map(|o| o.1).unwrap_or(ctx.pi)],
        }
    }
    fn describe(f: &F) -> String {
        let side = match f.side {
            Side::Friendly => "friendly ",
            Side::Enemy => "enemy ",
            Side::Any => "",
        };
        let kind = match f.kind {
            Kind::Unit => "unit",
            Kind::Gear => "gear",
            Kind::UnitOrGear => "unit or gear",
            Kind::Spell => "spell",
            Kind::Equipment => "Equipment",
            Kind::SpellOrAbility => "spell or ability",
        };
        let zone = match f.zone {
            Zone::Bf => " at a battlefield",
            Zone::Base => " in a base",
            Zone::Here => " here",
            _ => "",
        };
        format!("a {side}{kind}{zone}")
    }
    /// Resolve an object reference to uids (asking for choices where needed).
    pub(crate) fn objs(&mut self, o: &O, ctx: &mut Ctx) -> R<Vec<u32>> {
        Ok(match o {
            O::Me => {
                if self.obj(ctx.src).is_some() {
                    vec![ctx.src]
                } else {
                    vec![]
                }
            }
            O::T(k) => ctx
                .targets
                .get(*k as usize)
                .copied()
                .filter(|&t| t != 0 && (self.obj(t).is_some() || self.chain.iter().any(|c| c.id == t)))
                .into_iter()
                .collect(),
            O::It => {
                ctx.it.filter(|&t| self.obj(t).is_some() || self.chain.iter().any(|c| c.id == t)).into_iter().collect()
            }
            O::Holder => self.gear(ctx.src).and_then(|g| g.attached).into_iter().collect(),
            O::Prev => ctx.prev.clone(),
            O::Each(f) => {
                if matches!(f.kind, Kind::Spell | Kind::SpellOrAbility) {
                    self.chain.iter().map(|c| c.id).filter(|&i| self.fmatch(f, ctx, i)).collect()
                } else {
                    self.all_objects().into_iter().filter(|&i| self.fmatch(f, ctx, i)).collect()
                }
            }
            O::Pick(f) | O::MayPick(f) => {
                let optional = matches!(o, O::MayPick(_));
                let mut opts: Vec<u32> = if matches!(f.kind, Kind::Spell | Kind::SpellOrAbility) {
                    self.chain.iter().rev().map(|c| c.id).filter(|&i| self.fmatch(f, ctx, i)).collect()
                } else {
                    self.all_objects().into_iter().filter(|&i| self.fmatch(f, ctx, i)).collect()
                };
                opts.retain(|&i| self.can_choose(ctx.pi, i));
                // Deflect (809): choosing an enemy with it costs extra Power, so only affordable ones are offered
                opts.retain(|&i| {
                    let t = self.deflect_tax(ctx.pi, i);
                    t == 0 || self.pay_plan(ctx.pi, &Cost { rainbow: t, ..Default::default() }).is_some()
                });
                if opts.is_empty() {
                    ctx.prev = vec![];
                    return Ok(vec![]);
                }
                let ai = match f.side {
                    Side::Enemy => PickAi::Theirs,
                    Side::Friendly => PickAi::Mine,
                    Side::Any if f.harm => PickAi::Theirs,
                    Side::Any => PickAi::Best,
                };
                let prompt = format!(
                    "{}: choose {}{}",
                    def(ctx.id).name,
                    Self::describe(f),
                    if optional { " (or skip)" } else { "" }
                );
                let v: Vec<u32> = match self.ask(Req::PickUnit { p: ctx.pi, options: opts, optional, prompt, ai })? {
                    Ans::Uid(Some(x)) => vec![x],
                    _ => vec![],
                };
                if let Some(&x) = v.first() {
                    self.pay_deflect(ctx.pi, x);
                }
                ctx.prev = v.clone();
                v
            }
        })
    }
    fn dest_for(&mut self, to: To, ctx: &Ctx, uid: u32) -> R<Option<Dest>> {
        Ok(Some(match to {
            To::Base | To::OwnBase => Dest::Base,
            To::Here => match self.here(ctx) {
                Some(Loc::Bf(i)) => Dest::Bf(i),
                _ => Dest::Base,
            },
            To::BfOfT0 => match ctx.targets.first().and_then(|&t| self.loc_of(t)) {
                Some(Loc::Bf(i)) => Dest::Bf(i),
                _ => return Ok(None),
            },
            To::ChooseBf | To::ChooseLoc => {
                let cur = self.loc_of(uid);
                let mut opts: Vec<Dest> =
                    if to == To::ChooseLoc && !matches!(cur, Some(Loc::Base(_))) { vec![Dest::Base] } else { vec![] };
                for i in 0..self.bfs.len() {
                    if cur != Some(Loc::Bf(i)) {
                        opts.push(Dest::Bf(i));
                    }
                }
                if opts.is_empty() {
                    return Ok(None);
                }
                let nm = self.name_of(uid);
                self.pick_loc(ctx.pi, opts, &format!("Move {nm} where?"))?
            }
        }))
    }
    pub(crate) fn tok_id(t: Tok) -> Cid {
        Cid::named(match t {
            Tok::Recruit => "Recruit",
            Tok::Sprite => "Sprite",
            Tok::Mech => "Mech",
            Tok::SandSoldier => "Sand Soldier",
            Tok::Tentacle => "Tentacle",
            Tok::Bird => "Bird",
            Tok::ShadowClone => "Shadow Clone",
            Tok::Gold => "Gold",
            Tok::Bomb => "Bomb",
        })
    }

    // ------------------------------------------------------------------ the interpreter
    pub(crate) fn run_eff(&mut self, e: &Eff, ctx: &mut Ctx) -> R<()> {
        let name = def(ctx.id).name;
        match e {
            Eff::Nop => {}
            Eff::Seq(v) => {
                for x in v {
                    self.run_eff(x, ctx)?;
                }
            }
            Eff::May(p, x) => {
                let yes = matches!(
                    self.ask(Req::YesNo { p: ctx.pi, prompt: format!("{name}: {p}?"), card: Some(ctx.id), ai: true })?,
                    Ans::Bool(true)
                );
                if yes {
                    self.run_eff(x, ctx)?;
                }
            }
            Eff::If(c, x) => {
                if self.cond(c, ctx) {
                    self.run_eff(x, ctx)?;
                }
            }
            Eff::IfElse(c, a, b) => {
                if self.cond(c, ctx) {
                    self.run_eff(a, ctx)?;
                } else {
                    self.run_eff(b, ctx)?;
                }
            }
            Eff::Choose(modes) => {
                let Ans::Mode(i) = self.ask(Req::Mode {
                    p: ctx.pi,
                    options: modes.iter().map(|m| m.0.to_string()).collect(),
                    prompt: format!("{name}: choose one"),
                })?
                else {
                    unreachable!()
                };
                if let Some((_, x)) = modes.get(i) {
                    self.run_eff(x, ctx)?;
                }
            }
            Eff::ChooseFresh(modes) => {
                let open: Vec<usize> = (0..modes.len())
                    .filter(|&i| !self.players[ctx.pi].once.contains(&(ctx.src, 5000 + i as u32)))
                    .collect();
                if open.is_empty() {
                    return Ok(());
                }
                let Ans::Mode(k) = self.ask(Req::Mode {
                    p: ctx.pi,
                    options: open.iter().map(|&i| modes[i].0.to_string()).collect(),
                    prompt: format!("{name}: choose one you haven't chosen this turn"),
                })?
                else {
                    unreachable!()
                };
                let i = open[k.min(open.len() - 1)];
                self.players[ctx.pi].once.push((ctx.src, 5000 + i as u32));
                self.run_eff(&modes[i].1, ctx)?;
            }
            Eff::ChooseN(n, modes) => {
                let mut used: Vec<usize> = vec![];
                for _ in 0..*n {
                    let open: Vec<usize> = (0..modes.len()).filter(|i| !used.contains(i)).collect();
                    if open.is_empty() {
                        break;
                    }
                    let Ans::Mode(k) = self.ask(Req::Mode {
                        p: ctx.pi,
                        options: open.iter().map(|&i| modes[i].0.to_string()).collect(),
                        prompt: format!(
                            "{name}: choose {} ({} left)",
                            if used.is_empty() { "one" } else { "another" },
                            n - used.len()
                        ),
                    })?
                    else {
                        unreachable!()
                    };
                    used.push(open[k.min(open.len() - 1)]);
                }
                for i in used {
                    self.run_eff(&modes[i].1, ctx)?;
                }
            }
            Eff::ForEach(o, x) => {
                for t in self.objs(o, ctx)? {
                    let mut c = ctx.clone();
                    c.it = Some(t);
                    self.run_eff(x, &mut c)?;
                }
            }
            Eff::Draw(p, n) => {
                let k = self.eval_n(n, ctx).max(0) as usize;
                for pl in self.p_pick(*p, ctx, "to draw")? {
                    if k > 0 {
                        self.draw(pl, k);
                        let s = self.sv(pl, "draw");
                        self.log(Some(pl), format!("{name}: {s} {k}"));
                        self.fire(When::YouDraw, pl, None, None, k as i32);
                    }
                }
            }
            Eff::Discard(p, n) => {
                let k = self.eval_n(n, ctx).max(0) as usize;
                for pl in self.p_pick(*p, ctx, "to discard")? {
                    self.discard_n(pl, k, &format!("{name}: discard {k}"))?;
                }
            }
            Eff::Channel(n, exh) => {
                let k = self.eval_n(n, ctx).max(0) as usize;
                let got = self.channel(ctx.pi, k, *exh);
                if got > 0 {
                    let s = self.sv(ctx.pi, "channel");
                    self.log(Some(ctx.pi), format!("{name}: {s} {got} rune(s)"));
                }
            }
            Eff::ReadyRunes(n) => {
                let mut k = self.eval_n(n, ctx);
                for r in self.players[ctx.pi].runes.iter_mut() {
                    if r.exhausted && k > 0 {
                        r.exhausted = false;
                        k -= 1;
                    }
                }
            }
            Eff::AddEnergy(n) => {
                let k = self.eval_n(n, ctx);
                self.players[ctx.pi].pool_e += k;
            }
            Eff::AddPower(n) => {
                let k = self.eval_n(n, ctx);
                self.players[ctx.pi].pool_p += k;
            }
            Eff::Dmg(o, n) => {
                let k = self.eval_n(n, ctx);
                for t in self.objs(o, ctx)? {
                    if self.hierophant(t, ctx.pi) {
                        self.log(Some(ctx.pi), "Esteemed Hierophant prevents the damage");
                        continue;
                    }
                    if self.players.iter().any(|p| p.prevent_dmg) {
                        self.log(Some(ctx.pi), format!("{name}'s damage is prevented"));
                        continue;
                    }
                    if self.unit(t).is_some() && k > 0 {
                        let annie = self
                            .units()
                            .iter()
                            .filter(|u| u.ctrl == ctx.pi && def(u.id).name == "Annie, Fiery")
                            .count() as i32;
                        let ziggs = if self.gear(ctx.src).is_some() {
                            self.units()
                                .iter()
                                .filter(|u| u.ctrl == ctx.pi && def(u.id).name == "Ziggs, Short-Fused")
                                .count() as i32
                        } else {
                            0
                        };
                        let k = k
                            + self.bonus_dmg(t)
                            + annie
                            + ziggs
                            + std::mem::take(&mut self.players[ctx.pi].next_bonus);
                        let tn = self.name_of(t);
                        self.log(Some(ctx.pi), format!("{name} deals {k} to {tn}"));
                        self.deal_damage(t, k);
                    }
                }
            }
            Eff::Kill(o) => {
                for t in self.objs(o, ctx)? {
                    if self.unit(t).is_some() {
                        if !self.try_save(t)? {
                            self.kill_unit(t);
                        }
                    } else if self.gear(t).is_some() {
                        self.kill_gear(t);
                    }
                }
            }
            Eff::Bounce(o) => {
                for t in self.objs(o, ctx)? {
                    if self.gangplank(t, ctx) {
                        continue;
                    }
                    self.bounce(t);
                }
            }
            Eff::Stun(o) => {
                for t in self.objs(o, ctx)? {
                    if self.gangplank(t, ctx) {
                        continue;
                    }
                    let tn = self.name_of(t);
                    let mut enemy = false;
                    let en = self.unit(t).is_some_and(|u| self.foe(ctx.pi, u.ctrl));
                    if let Some(u) = self.unit_mut(t) {
                        enemy = en;
                        if !u.stunned {
                            u.stunned = true;
                            self.log(Some(ctx.pi), format!("{tn} is stunned"));
                        }
                    }
                    if enemy {
                        self.fire(When::YouStunEnemy, ctx.pi, Some(t), None, 0);
                    }
                }
            }
            Eff::Ready(o) => {
                for t in self.objs(o, ctx)? {
                    if self.warden_blocks_ready(t) {
                        let n = self.name_of(t);
                        self.log(Some(ctx.pi), format!("Mageseeker Warden: {n} can't be readied"));
                        continue;
                    }
                    self.set_exhausted(t, false);
                }
            }
            Eff::Exhaust(o) => {
                for t in self.objs(o, ctx)? {
                    self.set_exhausted(t, true);
                }
            }
            Eff::Buff(o) => {
                for t in self.objs(o, ctx)? {
                    self.buff_unit(ctx.pi, t);
                }
            }
            Eff::Might(o, n, dur) => {
                let k = self.eval_n(n, ctx);
                let k = if k < 0
                    && self
                        .units()
                        .iter()
                        .any(|u| u.ctrl == ctx.pi && u.empowered && def(u.id).name == "Mel, Newly Awakened")
                    && (matches!(o, O::T(_)) || matches!(o, O::Pick(_)))
                {
                    k - 1
                } else {
                    k
                };
                if k < 0 {
                    let ts = self.objs(o, ctx)?;
                    let mut cc = ctx.clone();
                    cc.prev = ts.iter().copied().filter(|&t| !self.gangplank(t, ctx)).collect();
                    for &t in &cc.prev {
                        self.reduced_might(t, ctx.pi);
                        if let Some(u) = self.unit_mut(t) {
                            u.temp += k;
                        }
                    }
                    return Ok(());
                }
                for t in self.objs(o, ctx)? {
                    if let Some(u) = self.unit_mut(t) {
                        if *dur == Dur::Turn {
                            u.temp += k;
                        } else {
                            u.perm += k;
                        }
                    }
                }
            }
            Eff::MinusMight(o, n) => {
                let k = self.eval_n(n, ctx);
                for t in self.objs(o, ctx)? {
                    if self.gangplank(t, ctx) {
                        continue;
                    }
                    self.reduced_might(t, ctx.pi);
                    if let Some(u) = self.unit_mut(t) {
                        u.minus += k;
                    }
                }
            }
            Eff::Heal(o) => {
                for t in self.objs(o, ctx)? {
                    if let Some(u) = self.unit_mut(t) {
                        u.damage = 0;
                    }
                }
            }
            Eff::Move(o, to) if self.mover.is_none() => {
                self.mover = Some(ctx.pi);
                let r = self.run_eff(&Eff::Move(*o, *to), ctx);
                self.mover = None;
                r?;
            }
            Eff::Move(o, to) => {
                for t in self.objs(o, ctx)? {
                    if self.unit(t).is_none() {
                        continue;
                    }
                    let Some(d) = self.dest_for(*to, ctx, t)? else { continue };
                    let cur = self.loc_of(t);
                    if (d == Dest::Base && matches!(cur, Some(Loc::Base(_))))
                        || matches!((d, cur), (Dest::Bf(i), Some(Loc::Bf(j))) if i == j)
                    {
                        continue;
                    }
                    let tn = self.name_of(t);
                    let to_s = match d {
                        Dest::Base => "base".to_string(),
                        Dest::Bf(i) => self.bf_name(i).to_string(),
                    };
                    self.log(Some(ctx.pi), format!("{name}: {tn} moves to {to_s}"));
                    self.move_unit(t, d);
                }
            }
            Eff::Recall(o) => {
                for t in self.objs(o, ctx)? {
                    self.recall(t);
                }
            }
            Eff::Token(tk, n, to, ready) => {
                let k = self.eval_n(n, ctx).max(0);
                let id = Self::tok_id(*tk);
                let dest = match to {
                    To::Base | To::OwnBase => Dest::Base,
                    To::Here => match self.here(ctx) {
                        Some(Loc::Bf(i))
                            if def(id).ctype == CType::Gear
                                || self.bfs[i].ctrl == Some(ctx.pi)
                                || self.bfs[i].units.iter().any(|u| u.ctrl == ctx.pi)
                                || true =>
                        {
                            Dest::Bf(i)
                        }
                        _ => Dest::Base,
                    },
                    To::BfOfT0 => match ctx.targets.first().and_then(|&t| self.loc_of(t)) {
                        Some(Loc::Bf(i)) => Dest::Bf(i),
                        _ => Dest::Base,
                    },
                    To::ChooseBf => {
                        let o: Vec<Dest> = (0..self.bfs.len()).map(Dest::Bf).collect();
                        self.pick_loc(ctx.pi, o, &format!("{name}: play the token where?"))?
                    }
                    To::ChooseLoc => {
                        let o = self.loc_options(ctx.pi);
                        self.pick_loc(ctx.pi, o, &format!("{name}: play the token where?"))?
                    }
                };
                for _ in 0..k {
                    let u = self.token(ctx.pi, id, dest, *ready, *tk == Tok::Sprite);
                    ctx.prev = vec![u];
                }
            }
            Eff::Counter(o) => {
                for t in self.objs(o, ctx)? {
                    if let Some(i) = self.chain.iter().position(|c| c.id == t) {
                        let it = &self.chain[i];
                        let unc = matches!(&it.kind, ChainKind::Spell { card, .. } if def(card.id).script.stats.iter().any(|s| matches!(s, Stat::Uncounterable)));
                        let mel = self
                            .units()
                            .iter()
                            .any(|u| u.ctrl == it.pi && u.empowered && def(u.id).name == "Mel, Newly Awakened");
                        if unc || mel {
                            let n = it.name.clone();
                            self.log(Some(ctx.pi), format!("{n} can't be countered"));
                            continue;
                        }
                        let item = self.chain.remove(i);
                        self.log(Some(ctx.pi), format!("{name} counters {}", item.name));
                        if let ChainKind::Spell { card, ctx: pc } = item.kind {
                            if pc.flow {
                                self.players[item.pi].banished.push(card);
                            } else {
                                self.players[item.pi].trash.push(card);
                            }
                        }
                    }
                }
            }
            Eff::Xp(n) => {
                let k = self.eval_n(n, ctx);
                self.gain_xp(ctx.pi, k, name);
            }
            Eff::SpendXp(n) => {
                let k = self.eval_n(n, ctx);
                let k = k.min(self.players[ctx.pi].xp);
                self.spend_xp(ctx.pi, k, name);
            }
            Eff::Predict(n) => {
                let k = self.eval_n(n, ctx).max(1) as usize;
                self.predict(ctx.pi, k)?;
            }
            Eff::Burn(p, n) => {
                let k = self.eval_n(n, ctx).max(0) as usize;
                for pl in self.p_pick(*p, ctx, "to burn")? {
                    for _ in 0..k {
                        if !self.burn_out_if_empty(pl) {
                            break;
                        }
                        let c = self.players[pl].deck.remove(0);
                        self.players[pl].burned.push(c.uid);
                        self.players[pl].trash.push(c);
                    }
                    let s = self.sv(pl, "burn");
                    self.log(Some(pl), format!("{name}: {s} {k}"));
                }
            }
            Eff::Score(n) => {
                let k = self.eval_n(n, ctx);
                if !self.can_gain_points(ctx.pi) {
                    self.log(Some(ctx.pi), format!("{name}: Tianna Crownguard stops the point"));
                    return Ok(());
                }
                self.add_points(ctx.pi, k);
                self.fire(When::OppScores, ctx.pi, None, None, k);
                self.fx(FxKind::Score { pi: ctx.pi, bf: None });
                let s = self.sv(ctx.pi, "score");
                let pts = self.players[ctx.pi].points;
                self.log(Some(ctx.pi), format!("{name}: {s} {k} → {pts}"));
            }
            Eff::Give(o, k, dur) => {
                for t in self.objs(o, ctx)? {
                    if let Some(u) = self.unit_mut(t) {
                        u.kws.push((*k, *dur == Dur::Perm));
                    }
                }
            }
            Eff::Temporary(o) => {
                for t in self.objs(o, ctx)? {
                    let tn = self.name_of(t);
                    if let Some(u) = self.unit_mut(t) {
                        u.temporary = true;
                    } else if let Some(x) = self.gear_mut(t) {
                        x.temporary = true;
                    }
                    self.log(Some(ctx.pi), format!("{tn} gains Temporary"));
                }
            }
            Eff::Control(o) => {
                for t in self.objs(o, ctx)? {
                    if let Some((mut u, loc)) = self.take_unit(t) {
                        u.ctrl = ctx.pi;
                        let d = match loc {
                            Loc::Bf(i) => Dest::Bf(i),
                            _ => Dest::Base,
                        };
                        self.put_unit(u, d);
                        if let Dest::Bf(i) = d {
                            self.contest(ctx.pi, i);
                        }
                    } else if let Some(x) = self.gear_mut(t) {
                        x.ctrl = ctx.pi;
                    }
                    let tn = self.name_of(t);
                    let s = self.sv(ctx.pi, "take");
                    self.log(Some(ctx.pi), format!("{s} control of {tn}"));
                }
            }
            Eff::Banish(o) => {
                for t in self.objs(o, ctx)? {
                    if let Some((u, _)) = self.take_unit(t) {
                        for p in self.players.iter_mut() {
                            for e in p.gear.iter_mut() {
                                if e.attached == Some(t) {
                                    e.attached = None;
                                    e.at = None;
                                }
                            }
                        }
                        if !u.is_token() {
                            self.players[u.owner].banished.push(Card { uid: u.uid, id: u.orig_id.unwrap_or(u.id) });
                            if u.owner == ctx.pi {
                                self.fire(When::YouBanish, ctx.pi, Some(u.uid), None, 0);
                            }
                        }
                        self.log(Some(u.ctrl), format!("{} is banished", def(u.id).name));
                    } else {
                        for pi in 0..2 {
                            if let Some(i) = self.players[pi].gear.iter().position(|x| x.uid == t) {
                                let x = self.players[pi].gear.remove(i);
                                self.players[x.owner].banished.push(Card { uid: x.uid, id: x.id });
                            }
                        }
                    }
                }
            }
            Eff::Empower(o) => {
                for t in self.objs(o, ctx)? {
                    if let Some(u) = self.unit_mut(t) {
                        u.empowered = true;
                        u.emp_n = u.emp_n.saturating_add(1);
                    } else if let Some(x) = self.gear_mut(t) {
                        x.empowered = true;
                    } else {
                        for p in self.players.iter_mut() {
                            if p.legend.uid == t {
                                p.legend.empowered = true;
                            }
                            for l in p.extra_legends.iter_mut() {
                                if l.uid == t {
                                    l.empowered = true;
                                }
                            }
                        }
                    }
                    let tn = self.name_of(t);
                    self.log(Some(ctx.pi), format!("{tn} is Empowered"));
                    self.fire(When::Empowered, ctx.pi, Some(t), None, 0);
                    self.fire(When::YouEmpower, ctx.pi, Some(t), None, 0);
                }
            }
            Eff::Detach(o) => {
                for t in self.objs(o, ctx)? {
                    if let Some(x) = self.gear_mut(t) {
                        x.attached = None;
                    }
                }
            }
            Eff::Attach(o) => {
                for t in self.objs(o, ctx)? {
                    self.attach(ctx.src, t);
                }
            }
            Eff::TrashToHand(test, prompt) => {
                let opts: Vec<u32> =
                    self.players[ctx.pi].trash.iter().filter(|c| test(def(c.id))).map(|c| c.uid).collect();
                if let Ans::Uid(Some(id)) = self.ask_card(ctx.pi, opts, false, format!("{name}: {prompt}"), &[])? {
                    if let Some(i) = self.players[ctx.pi].trash.iter().position(|c| c.uid == id) {
                        let c = self.players[ctx.pi].trash.remove(i);
                        let s = self.sv(ctx.pi, "return");
                        self.log(Some(ctx.pi), format!("{s} {} to hand", def(c.id).name));
                        self.players[ctx.pi].hand.push(c);
                    }
                }
            }
            Eff::SetX(n) => {
                ctx.x = self.eval_n(n, ctx);
            }
            Eff::Log(s) => self.log(Some(ctx.pi), format!("{name}: {s}")),
            Eff::Custom(f) => f(self, ctx)?,
        }
        Ok(())
    }
}
