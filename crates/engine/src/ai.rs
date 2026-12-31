//! The AI opponent, in three levels.
//!
//! * **Normal**: a heuristic player driven by [`AiParams`] (tuned by self-play, see
//!   `examples/train.rs`). It removes valuable targets, develops its most expensive bodies, takes
//!   empty battlefields, attacks when the forecast says it wins, and uses tricks when losing a fight.
//! * **Easy**: the same player, but it sometimes misses removal, tricks and attacks.
//! * **Hard**: Normal's candidate moves are scored by look-ahead. For each candidate it plays
//!   several short futures with the Normal player on both sides and keeps the best average.
//!   Futures are *determinized*: the opponent's hand, deck and facedown cards are reshuffled
//!   from what it could have, so Hard never sees your hidden cards.

use crate::cards::*;
use crate::game::*;
use crate::script::{AiKind, Dur, Eff, When, O};

fn opp(i: usize) -> usize {
    1 - i
}

pub fn unit_value(u: &Unit) -> i32 {
    let d = def(u.id);
    d.energy + d.might + if d.champion { 3 } else { 0 } - if d.token { 4 } else { 0 }
}
fn card_value(c: &Card) -> i32 {
    let d = def(c.id);
    // cards that want to be discarded
    if d.script.trigs.iter().any(|t| t.on == When::Discarded) {
        return -9;
    }
    d.energy + if d.champion { 4 } else { 0 }
}

/// What a card is for, for the heuristic player: the script's hint, or read off its spell effect.
pub fn ai_kind(id: Cid) -> AiKind {
    let s = &def(id).script;
    if s.ai != AiKind::None {
        return s.ai;
    }
    fn scan(e: &Eff) -> AiKind {
        match e {
            Eff::Seq(v) => v.iter().map(scan).find(|k| *k != AiKind::None).unwrap_or(AiKind::None),
            Eff::May(_, x) | Eff::If(_, x) => scan(x),
            Eff::Dmg(O::T(0), crate::script::N::C(n)) => AiKind::Dmg(*n),
            Eff::Dmg(O::Pick(_), crate::script::N::C(n)) => AiKind::Dmg(*n),
            Eff::Kill(O::T(0)) => AiKind::Kill,
            Eff::Bounce(O::T(0)) => AiKind::Bounce,
            Eff::MinusMight(O::T(0), crate::script::N::C(n)) => AiKind::Debuff(*n),
            Eff::Stun(O::T(0)) => AiKind::Stun,
            Eff::Might(O::T(0), crate::script::N::C(n), Dur::Turn) => AiKind::Pump(*n),
            Eff::Might(O::Each(_), _, _) => AiKind::PumpAll,
            Eff::Move(O::T(0), crate::script::To::Base) => AiKind::Flee,
            Eff::Counter(_) => AiKind::Counter,
            Eff::Token(..) => AiKind::Token,
            Eff::Draw(..) => AiKind::Draw,
            _ => AiKind::None,
        }
    }
    s.spell.as_ref().map(scan).unwrap_or(AiKind::None)
}

// ============================================================================ levels and parameters
/// Smart-play flags (`AiParams::smart`), each found by coached self-play on the meta decks.
/// Attack or take a battlefield before developing, so mana stays open for tricks in the fight.
pub const SMART_ATTACK_FIRST: u32 = 1;
/// Before ending the turn, spend leftover mana on removal that kills something.
pub const SMART_SPEND_REMOVAL: u32 = 2;
/// Only reinforce a held battlefield when the extra unit actually turns the fight.
pub const SMART_REINFORCE: u32 = 4;
/// With nothing better to do, contest an opponent's battlefield with a cheap unit.
pub const SMART_PRESSURE: u32 = 8;
/// Answer choices inside effects (modes, "may" prompts, picks) by trying each one and judging the result.
pub const SMART_CHOICES: u32 = 16;
/// In the main phase, try each candidate move, let it resolve (combat included), and take a
/// clearly better position over the heuristic's pick.
pub const SMART_GREEDY: u32 = 32;
/// Keep hidden units facedown as ambushes: play them in a fight at their battlefield, not in the main
/// phase. (Bit 64 was a "hide early when it's cheap" rule: it lost games with Teemo, so it's gone.
/// See docs/AI.md.)
pub const SMART_AMBUSH: u32 = 128;
/// Flags that make a decision run simulations; stripped inside look-ahead so it stays cheap.
pub const SMART_SIM: u32 = SMART_CHOICES | SMART_GREEDY;
/// Attack with the cheapest group that wins (by unit value), not the strongest units first.
pub const SMART_SUBSET: u32 = 512;
/// Respect what the defender might have: extra Might in the forecast for each facedown card at
/// the battlefield and for open runes with cards in hand.
pub const SMART_RESPECT: u32 = 1024;
/// Mulligan for a curve: ship expensive cards when the hand has too few early plays.
pub const SMART_MULL: u32 = 2048;
/// Easy: play like a beginner. Always the most expensive card it can afford, removal on the
/// biggest enemy at once, Hidden cards played face up, tricks only when a fight is going badly,
/// no counterspells, the whole board moved to one battlefield (an empty one, or a fight the board
/// wins), no abilities but Equip, no Accelerate, no mulligans.
pub const SMART_BEGINNER: u32 = 8192;
/// Hidden cards in fights: besides Ambush units, flip a hidden token spell (a blocker) or a
/// hidden Equipment (it attaches here) into a fight that's going badly.
pub const SMART_FLIPS: u32 = 16384;
/// The one-move look-ahead plays the rest of the turn too: each candidate is followed by the
/// heuristic's own next moves until the turn ends, and judged on where the turn ends up.
pub const SMART_TURNPLAN: u32 = 32768;
/// For comparisons only: the old way, with the look-aheads seeing the opponent's real hidden cards
/// (Normal simulated on the true state, Hard reshuffled the opponent's real list).
pub const SMART_PEEK: u32 = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Easy,
    Normal,
    Hard,
}
impl Level {
    pub const ALL: [Level; 3] = [Level::Easy, Level::Normal, Level::Hard];
    pub fn name(self) -> &'static str {
        match self {
            Level::Easy => "Easy",
            Level::Normal => "Normal",
            Level::Hard => "Hard",
        }
    }
}

/// Knobs of the heuristic player. `BASE` is the hand-written original; `TUNED` came out of self-play.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AiParams {
    /// Main-phase removal: minimum target value to spend a damage spell / kill spell / slow kill on.
    pub dmg_min: i32,
    pub kill_min: i32,
    pub slowkill_min: i32,
    /// Hide hidden cards once we have this many runes.
    pub hide_min_runes: usize,
    /// Attack into a fight we don't win outright when we kill more than we lose.
    pub trade_attack: bool,
    /// Extra Might the forecast must have in hand before committing an attack.
    pub attack_margin: i32,
    /// Reinforce a held battlefield when enemy base Might >= our defenders' Might * this.
    pub reinforce: f32,
    /// Mulligan cards costing at least this much.
    pub mull_cost: i32,
    /// Pay Accelerate on units costing at least this much (when we can afford it).
    pub accel_min: i32,
    /// Discard a card of at most this value to pay a discount.
    pub discount_max: i32,
    /// Play draw spells when the hand is this small or smaller.
    pub draw_hand_max: usize,
    /// Leave this many units at base as defenders when we hold no battlefield threat.
    pub keep_home: usize,
    /// Use tricks in showdowns even when not losing, if they kill something.
    pub greedy_tricks: bool,
    /// Easy: chance to skip removal, a trick or an attack.
    pub blunder: f32,
    /// Smart-play behaviours learned from coached self-play on the meta decks (bitmask of `SMART_*`).
    pub smart: u32,
    /// Position evaluation weights (see `eval_features`).
    pub ew: [f64; N_FEAT],
    /// 1v1: compare whole turns by the learned judge instead of `ew` (what a network's own practice
    /// games are played with, and how Hard picks which moves to look at closely).
    pub brain: Option<&'static crate::brain::Net>,
}

impl AiParams {
    pub const BASE: AiParams = AiParams {
        dmg_min: 5,
        kill_min: 8,
        slowkill_min: 9,
        hide_min_runes: 4,
        trade_attack: true,
        attack_margin: 0,
        reinforce: 1.0,
        mull_cost: 6,
        accel_min: 3,
        discount_max: 2,
        draw_hand_max: 3,
        keep_home: 0,
        greedy_tricks: false,
        blunder: 0.0,
        smart: 0,
        ew: EVAL_HAND,
        brain: None,
    };
    /// Result of `cargo run --release --example train` (see docs/AI.md).
    pub const TUNED: AiParams = AiParams {
        mull_cost: 7,
        smart: SMART_CHOICES | SMART_GREEDY | SMART_AMBUSH | SMART_TURNPLAN | SMART_MULL | SMART_FLIPS,
        ..AiParams::BASE
    };
    pub fn for_level(l: Level) -> AiParams {
        match l {
            Level::Easy => {
                AiParams { blunder: 0.0, mull_cost: 99, smart: SMART_BEGINNER, accel_min: 99, ..AiParams::TUNED }
            }
            _ => AiParams::TUNED,
        }
    }
}

/// How one AI seat plays.
#[derive(Clone, Copy, Debug)]
pub struct Policy {
    pub level: Level,
    pub p: AiParams,
    /// Hard: futures per candidate.
    pub samples: usize,
    /// Hard: how many turns each future runs (0 = to the end of the game).
    pub horizon: u32,
    /// Hard: weight of hand size in the position value.
    pub hand_w: f64,
    /// Hard: a won or lost future counts at most this much (lower = less noise from lucky futures).
    pub win_cap: f64,
    /// Hard: keep only this many candidates (by a one-move look-ahead) for the full futures; 0 = all.
    pub prescreen: usize,
    /// Hard: smart-play flags the players use inside futures.
    pub future_smart: u32,
    /// Hard: futures per candidate in the first round; survivors get twice as many each round
    /// (successive halving). 0 = the old flat search (`samples` futures for every candidate).
    pub halving: usize,
    /// Hard: work budget in simulated steps; no new round starts once it's spent.
    pub budget: u64,
    /// Hard: smart-play flags for its own seat inside futures (its own next turns), when not 0.
    pub own_smart: u32,
    /// Hard: think for about this long (ms) before settling (0 = only the work `budget`). Makes
    /// Hard's pick depend on the machine's speed, so batch tools use [`Policy::quick`].
    pub think_ms: u64,
    /// Hard: threads for the futures (None: the machine's cores, at most 4). The result doesn't
    /// depend on it, only how fast it comes.
    pub threads: Option<usize>,
    /// Hard: the learned judge of where futures end (1v1; None: the hand-set weights).
    pub brain: Option<&'static crate::brain::Net>,
    /// Hard, with a `brain`: its horizon and (in the flat search) futures per candidate. The network
    /// reads a position better than playing on from it does, so short looks do (docs/AI.md).
    pub look: (u32, usize),
}
impl Policy {
    /// Hard's settings come from coached self-play on the meta decks (docs/AI.md): 12 futures of 6 turns
    /// for the best 6 candidates, players in the futures answering choices by look-ahead.
    pub fn new(level: Level) -> Policy {
        let hard = level == Level::Hard;
        Policy {
            level,
            p: AiParams::for_level(level),
            samples: if hard { 12 } else { 8 },
            horizon: 6,
            hand_w: 1.5,
            win_cap: 10_000.0,
            prescreen: if hard { 8 } else { 0 },
            future_smart: if hard { SMART_CHOICES | SMART_AMBUSH | SMART_FLIPS } else { 0 },
            halving: if hard { 6 } else { 0 },
            budget: 400_000,
            own_smart: 0,
            think_ms: if hard { 800 } else { 0 },
            threads: None,
            brain: if hard { crate::brain::current() } else { None },
            look: (2, 8),
        }
    }
    /// For batch work (theorycraft, speed tests, tests): the same levels, but Hard searches a fixed
    /// amount (12 futures for its best 6 candidates) so results don't depend on the machine.
    pub fn quick(level: Level) -> Policy {
        let p = Policy::new(level);
        if level == Level::Hard {
            Policy { halving: 0, prescreen: 6, samples: 12, think_ms: 0, future_smart: SMART_CHOICES, ..p }
        } else {
            p
        }
    }
    pub fn with(p: AiParams) -> Policy {
        Policy { p, ..Policy::new(Level::Normal) }
    }
}
impl Default for Policy {
    fn default() -> Self {
        Policy::new(Level::Normal)
    }
}

/// Deterministic coin for Easy's mistakes (keeps `ai_act` a pure function of the state).
fn coin(g: &Game, salt: u64) -> f64 {
    let mut z = g.seed ^ g.log_n.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ salt.wrapping_mul(0xD1B5_4A32_D192_ED03);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}
fn blunders(g: &Game, p: &AiParams, salt: u64) -> bool {
    p.blunder > 0.0 && coin(g, salt) < p.blunder as f64
}

// ============================================================================ combat forecast
#[derive(Clone, Debug, Default)]
pub struct Forecast {
    pub att_dmg: i32,
    pub def_dmg: i32,
    pub att_dead: usize,
    pub def_dead: usize,
    pub att_surv: usize,
    pub def_surv: usize,
    pub att_wins: bool,
    pub def_holds: bool,
}

fn hp(g: &Game, u: &Unit, role: Role, bf: usize) -> i32 {
    (g.might_with(u, Some(Some(role)), Some(bf)) - u.damage).max(1)
}
fn kills(g: &Game, mut total: i32, us: &[&Unit], role: Role, bf: usize) -> usize {
    let mut order: Vec<&&Unit> = us.iter().filter(|u| g.tank(u)).collect();
    order.sort_by_key(|u| hp(g, u, role, bf));
    let mut rest: Vec<&&Unit> = us.iter().filter(|u| !g.tank(u)).collect();
    rest.sort_by_key(|u| hp(g, u, role, bf));
    order.extend(rest);
    let mut k = 0;
    for u in order {
        let h = hp(g, u, role, bf);
        if total >= h {
            total -= h;
            k += 1;
        } else {
            break;
        }
    }
    k
}
pub fn sim_combat(g: &Game, a: &[&Unit], d: &[&Unit], bf: usize) -> Forecast {
    sim_combat_m(g, a, d, bf, 0)
}
/// Forecast with the defender given `margin` extra Might (how safe is this attack?).
fn sim_combat_m(g: &Game, a: &[&Unit], d: &[&Unit], bf: usize, margin: i32) -> Forecast {
    let dmg = |us: &[&Unit], role: Role| {
        us.iter().map(|u| if u.stunned { 0 } else { g.might_with(u, Some(Some(role)), Some(bf)).max(0) }).sum::<i32>()
    };
    let (ad, dd) = (dmg(a, Role::Att), dmg(d, Role::Def) + if d.is_empty() { 0 } else { margin });
    let def_dead = kills(g, (ad - margin).max(0), d, Role::Def, bf);
    let att_dead = kills(g, dd, a, Role::Att, bf);
    let (att_surv, def_surv) = (a.len() - att_dead, d.len() - def_dead);
    Forecast {
        att_dmg: ad,
        def_dmg: dd,
        att_dead,
        def_dead,
        att_surv,
        def_surv,
        att_wins: att_surv > 0 && def_surv == 0,
        def_holds: def_surv > 0,
    }
}

// ============================================================================ playable cards
#[derive(Clone, Debug)]
pub struct Playable {
    pub card: Card,
    pub info: PlayInfo,
    pub from_hidden: Option<usize>,
}

pub fn playables(g: &Game, pi: usize) -> Vec<Playable> {
    let p = &g.players[pi];
    let mut out = vec![];
    for c in p.hand.iter().chain(p.champion.iter()) {
        let info = g.play_info(pi, c, None);
        if info.ok {
            out.push(Playable { card: c.clone(), info, from_hidden: None });
        }
    }
    // cards playable from the trash (Flow, Endless Riches, Undying Legion...) or from banishment (Akali, Brash)
    for c in p.trash.iter().chain(p.banished.iter()) {
        if g.card_in_trash_flow(pi, c.uid).is_some() {
            let info = g.play_info(pi, c, None);
            if info.ok {
                out.push(Playable { card: c.clone(), info, from_hidden: None });
            }
        }
    }
    for (i, b) in g.bfs.iter().enumerate() {
        if let Some(f) = &b.facedown {
            if f.owner == pi {
                let info = g.play_info(pi, &f.card, Some(i));
                if info.ok {
                    out.push(Playable { card: f.card.clone(), info, from_hidden: Some(i) });
                }
            }
        }
    }
    out
}
fn play_act(c: &Playable, targets: Vec<u32>) -> Action {
    Action::Play {
        uid: if c.from_hidden.is_some() { None } else { Some(c.card.uid) },
        from_hidden: c.from_hidden,
        loc: None,
        targets,
        accelerate: false,
        discount: false,
        discard_uid: None,
        sac: None,
    }
}
/// The same play with its optional additional cost paid (Conscription's 5 XP), when it has one that
/// isn't a discard.
fn with_extra(c: &Playable, targets: Vec<u32>) -> Option<Action> {
    if !c.info.can_discount || !c.info.discard_opts.is_empty() {
        return None;
    }
    let mut a = play_act(c, targets);
    if let Action::Play { discount, .. } = &mut a {
        *discount = true;
    }
    Some(a)
}
fn enemy_opts<'a>(g: &'a Game, pi: usize, c: &Playable) -> Vec<&'a Unit> {
    c.info
        .tg
        .as_ref()
        .map(|t| t.options.iter().filter_map(|id| g.unit(*id)).filter(|u| g.foe(pi, u.ctrl)).collect())
        .unwrap_or_default()
}
fn best<'a, T, F: Fn(&T) -> i32>(v: impl IntoIterator<Item = &'a T>, f: F) -> Option<&'a T>
where
    T: 'a,
{
    v.into_iter().max_by_key(|x| f(x))
}

/// Fill in additional costs (sacrifice, discount, accelerate) for a body; None if we shouldn't play it.
/// Our Might at a battlefield: how safely we hold it.
fn held_might(g: &Game, pi: usize, i: usize) -> i32 {
    g.bfs[i].units.iter().filter(|u| u.ctrl == pi).map(|u| g.might(u)).sum()
}

fn body_act(g: &Game, pi: usize, c: &Playable, p: &AiParams) -> Option<Action> {
    let pl = &g.players[pi];
    let mut a = play_act(c, vec![]);
    let Action::Play { discount, discard_uid, sac, .. } = &mut a else { return None };
    if let Some(s) = &c.info.sac {
        let kill = def(c.card.id).script.play.kill_friendly;
        let fodder: Vec<&Unit> =
            s.iter().filter_map(|id| g.unit(*id)).filter(|u| !kill || u.is_token() || unit_value(u) <= 3).collect();
        *sac = Some(best(fodder.iter(), |u| -unit_value(u))?.uid);
    }
    if c.info.can_discount && c.info.discard_opts.is_empty() {
        *discount = true;
    } else if c.info.can_discount {
        let mut others: Vec<&Card> = pl.hand.iter().filter(|x| x.uid != c.card.uid).collect();
        others.sort_by_key(|x| card_value(x));
        if let Some(j) = others.first() {
            if c.info.must_discount || card_value(j) <= p.discount_max {
                *discount = true;
                *discard_uid = Some(j.uid);
            }
        }
    }
    // Deploy gear must be played to a battlefield we control: the one we hold best
    if def(c.card.id).ctype == CType::Gear && def(c.card.id).kw.deploy {
        if let (Some(locs), Action::Play { loc, .. }) = (&c.info.locs, &mut a) {
            *loc = locs.iter().copied().max_by_key(|d| match d {
                Dest::Bf(i) => (held_might(g, pi, *i), std::cmp::Reverse(*i)),
                Dest::Base => (-1, std::cmp::Reverse(99)),
            });
        }
    }
    let Action::Play { accelerate, .. } = &mut a else { return None };
    let ready = pl.runes.iter().filter(|r| !r.exhausted).count() as i32;
    if c.info.can_accel
        && def(c.card.id).energy >= p.accel_min
        && ready >= c.info.cost.as_ref().map_or(99, |k| k.energy + 1)
    {
        *accelerate = true;
    }
    Some(a)
}

// ============================================================================ the heuristic player
fn ai_trick(g: &Game, pi: usize, bi: usize) -> Option<Action> {
    let here = |u: &Unit| g.loc_of(u.uid) == Some(Loc::Bf(bi));
    for c in playables(g, pi) {
        let tgs = c.info.tg.as_ref();
        match ai_kind(c.card.id) {
            AiKind::PumpAll if g.bfs[bi].units.iter().any(|u| u.ctrl == pi) => return Some(play_act(&c, vec![])),
            AiKind::Pump(_) => {
                let Some(t) = tgs else { continue };
                let mut mine: Vec<&Unit> =
                    t.options.iter().filter_map(|id| g.unit(*id)).filter(|u| u.ctrl == pi).collect();
                mine.sort_by_key(|u| (!here(u), -g.might(u)));
                if t.n >= 2 {
                    if mine.len() >= 2 && here(mine[0]) {
                        return Some(play_act(&c, vec![mine[0].uid, mine[1].uid]));
                    }
                } else if let Some(u) = mine.first() {
                    if here(u) {
                        return Some(play_act(&c, vec![u.uid]));
                    }
                }
            }
            AiKind::Debuff(_) | AiKind::Kill | AiKind::Bounce | AiKind::Stun if tgs.is_some() => {
                let es: Vec<&Unit> = enemy_opts(g, pi, &c).into_iter().filter(|u| here(u)).collect();
                if let Some(t) = best(es.iter(), |u| g.might(u)) {
                    return Some(play_act(&c, vec![t.uid]));
                }
            }
            AiKind::Dmg(n) if tgs.is_some() => {
                let es: Vec<&Unit> = enemy_opts(g, pi, &c).into_iter().filter(|u| here(u)).collect();
                let killable: Vec<&Unit> = es.iter().copied().filter(|u| g.might(u) - u.damage <= n).collect();
                if let Some(t) = best(killable.iter(), |u| unit_value(u)).or_else(|| best(es.iter(), |u| g.might(u))) {
                    return Some(play_act(&c, vec![t.uid]));
                }
            }
            AiKind::Flee if g.showdown.as_ref().is_some_and(|s| s.att != pi) => {
                let es: Vec<&Unit> = enemy_opts(g, pi, &c).into_iter().filter(|u| here(u)).collect();
                if let Some(t) = best(es.iter(), |u| unit_value(u)) {
                    return Some(play_act(&c, vec![t.uid]));
                }
            }
            _ => {}
        }
    }
    None
}

/// Counter the opponent's spell on top of the chain if we can.
fn ai_counter(g: &Game, pi: usize) -> Option<Action> {
    let top = g.chain.last()?;
    if top.pi == pi || !matches!(top.kind, ChainKind::Spell { .. }) {
        return None;
    }
    for c in playables(g, pi) {
        if ai_kind(c.card.id) != AiKind::Counter {
            continue;
        }
        if let Some(t) = &c.info.tg {
            if t.options.contains(&top.id) {
                return Some(play_act(&c, vec![top.id]));
            }
        }
    }
    None
}

fn ai_showdown(g: &Game, pi: usize, p: &AiParams) -> Option<Action> {
    let sd = g.showdown.as_ref()?;
    let b = &g.bfs[sd.bf];
    let mine = b.units.iter().any(|u| u.ctrl == pi);
    let theirs = b.units.iter().any(|u| g.foe(pi, u.ctrl));
    let losing = if sd.combat {
        let a: Vec<&Unit> = b.units.iter().filter(|u| u.ctrl == sd.att).collect();
        let d: Vec<&Unit> = b.units.iter().filter(|u| u.ctrl == sd.def).collect();
        let r = sim_combat(g, &a, &d, sd.bf);
        if pi == sd.att {
            !r.att_wins
        } else {
            r.att_wins || r.def_dead > r.att_dead
        }
    } else {
        pi != sd.att && theirs && !mine
    };
    if !losing && !(p.greedy_tricks && sd.combat) {
        return None;
    }
    if blunders(g, p, 11) {
        return None;
    }
    // a beginner saves its tricks for fights it's losing, and never plays a hidden card into one
    if p.smart & SMART_BEGINNER != 0 {
        return ai_trick(g, pi, sd.bf).filter(|a| !matches!(a, Action::Play { from_hidden: Some(_), .. }));
    }
    if p.smart & SMART_AMBUSH != 0 && losing {
        if let Some(a) = ambush(g, pi, sd.bf) {
            return Some(a);
        }
    }
    if p.smart & SMART_FLIPS != 0 && losing {
        let mine_here = g.bfs[sd.bf].units.iter().any(|u| u.ctrl == pi);
        for c in playables(g, pi).into_iter().filter(|c| c.from_hidden == Some(sd.bf)) {
            let d = def(c.card.id);
            let ok = match d.ctype {
                CType::Gear => mine_here,
                CType::Spell => ai_kind(c.card.id) == AiKind::Token && c.info.tg.is_none(),
                _ => false,
            };
            if ok {
                return Some(play_act(&c, vec![]));
            }
        }
    }
    ai_trick(g, pi, sd.bf)
}

/// A hidden unit at this battlefield, played into the fight.
fn ambush(g: &Game, pi: usize, bi: usize) -> Option<Action> {
    playables(g, pi)
        .into_iter()
        .find(|c| c.from_hidden == Some(bi) && def(c.card.id).ctype == CType::Unit)
        .map(|c| play_act(&c, vec![]))
}

/// Easy's turn: see [`SMART_BEGINNER`].
fn beginner_main(g: &Game, pi: usize, p: &AiParams) -> Option<Action> {
    let cands: Vec<Playable> = playables(g, pi).into_iter().filter(|c| c.from_hidden.is_none()).collect();
    // removal straight away, on the biggest enemy
    for c in &cands {
        if c.info.tg.is_none() {
            continue;
        }
        if matches!(ai_kind(c.card.id), AiKind::Dmg(_) | AiKind::Kill | AiKind::Bounce) {
            if let Some(t) = best(enemy_opts(g, pi, c).iter(), |u| g.might(u)) {
                return Some(play_act(c, vec![t.uid]));
            }
        }
    }
    // then the most expensive unit or gear it can afford
    let mut bodies: Vec<&Playable> =
        cands.iter().filter(|c| matches!(def(c.card.id).ctype, CType::Unit | CType::Gear)).collect();
    bodies.sort_by_key(|c| -def(c.card.id).energy);
    for c in bodies {
        if let Some(a) = body_act(g, pi, c, p) {
            return Some(a);
        }
    }
    // spells without targets that help it (draw, tokens)
    for c in &cands {
        if c.info.tg.is_none() && matches!(ai_kind(c.card.id), AiKind::Draw | AiKind::Token) {
            return Some(play_act(c, vec![]));
        }
    }
    // Equip onto its biggest unit
    let pl = &g.players[pi];
    for x in pl.gear.iter().filter(|x| x.attached.is_none()) {
        for e in g.abilities_of(x.uid) {
            if e.idx != AB_EQUIP {
                continue;
            }
            if let Ok(Some(t)) = g.ability_info(pi, &e) {
                if let Some(u) = best(
                    t.options.iter().filter_map(|id| g.unit(*id)).filter(|u| u.ctrl == pi).collect::<Vec<_>>().iter(),
                    |u| g.might(u),
                ) {
                    return Some(Action::Ability { payer: e.payer, src: e.src, idx: e.idx, targets: vec![u.uid] });
                }
            }
        }
    }
    // everything ready to one battlefield: an empty one, else one it clearly beats
    let ready: Vec<&Unit> = g
        .units()
        .into_iter()
        .filter(|u| u.ctrl == pi && !u.exhausted && matches!(g.loc_of(u.uid), Some(Loc::Base(_))))
        .collect();
    if ready.is_empty() {
        return None;
    }
    for i in 0..g.bfs.len() {
        let movers: Vec<&Unit> = ready.iter().copied().filter(|u| g.can_move_to(u.uid, Dest::Bf(i))).collect();
        if movers.is_empty() || g.bfs[i].ctrl == Some(pi) {
            continue;
        }
        let theirs: Vec<&Unit> = g.bfs[i].units.iter().filter(|u| g.foe(pi, u.ctrl)).collect();
        if theirs.is_empty() || sim_combat_m(g, &movers, &theirs, i, 0).att_wins {
            return Some(Action::Move { uids: movers.iter().map(|u| u.uid).collect(), dest: Dest::Bf(i) });
        }
    }
    None
}

fn ai_main(g: &Game, pi: usize, p: &AiParams) -> Option<Action> {
    if p.smart & SMART_BEGINNER != 0 {
        return beginner_main(g, pi, p);
    }
    let pl = &g.players[pi];
    let cands = playables(g, pi);
    // 1. removal on valuable enemy units at battlefields
    if !blunders(g, p, 21) {
        for c in &cands {
            if c.info.tg.is_none() {
                continue;
            }
            match ai_kind(c.card.id) {
                AiKind::Dmg(n) => {
                    if let Some(t) =
                        best(enemy_opts(g, pi, c).iter().filter(|u| g.might(u) - u.damage <= n), |u| unit_value(u))
                    {
                        if unit_value(t) >= p.dmg_min {
                            return Some(play_act(c, vec![t.uid]));
                        }
                    }
                }
                AiKind::Kill if c.from_hidden.is_none() => {
                    if let Some(t) = best(enemy_opts(g, pi, c).iter(), |u| unit_value(u)) {
                        if unit_value(t) >= p.kill_min {
                            return Some(play_act(c, vec![t.uid]));
                        }
                    }
                }
                AiKind::Bounce if c.from_hidden.is_none() => {
                    if let Some(t) = best(enemy_opts(g, pi, c).iter(), |u| unit_value(u)) {
                        if unit_value(t) >= p.slowkill_min {
                            return Some(play_act(c, vec![t.uid]));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    // 1b. attack or take a battlefield first, keeping mana open for tricks
    if p.smart & SMART_ATTACK_FIRST != 0 {
        if let Some(a @ Action::Move { dest: Dest::Bf(_), .. }) = move_choice_core(g, pi, p, false) {
            return Some(a);
        }
    }
    // 2. units & gear, most expensive first (hidden units stay facedown as ambushes with SMART_AMBUSH)
    let hold = p.smart & SMART_AMBUSH != 0;
    let mut bodies: Vec<&Playable> = cands
        .iter()
        .filter(|c| {
            matches!(def(c.card.id).ctype, CType::Unit | CType::Gear)
                && !(hold && c.from_hidden.is_some() && def(c.card.id).ctype == CType::Unit)
        })
        .collect();
    bodies.sort_by_key(|c| -def(c.card.id).energy);
    for c in bodies {
        if let Some(a) = body_act(g, pi, c, p) {
            return Some(a);
        }
    }
    // 3. other spells
    for c in &cands {
        if c.from_hidden.is_some() {
            continue;
        }
        match ai_kind(c.card.id) {
            AiKind::Kill if c.info.tg.is_none() => {
                let mine: Vec<&Unit> = g.units().into_iter().filter(|u| u.ctrl == pi).collect();
                let theirs = g.units().into_iter().filter(|u| g.foe(pi, u.ctrl)).count();
                if theirs > 0
                    && theirs <= 2
                    && (mine.is_empty() || mine.iter().map(|u| unit_value(u)).min().unwrap() <= 1)
                {
                    return Some(play_act(c, vec![]));
                }
            }
            AiKind::Draw
                if pl.hand.len() <= p.draw_hand_max && g.hide_info(pi, &c.card).is_err() && c.info.tg.is_none() =>
            {
                return Some(play_act(c, vec![]))
            }
            AiKind::Token if c.info.tg.is_none() && g.hide_info(pi, &c.card).is_err() => {
                return Some(play_act(c, vec![]))
            }
            _ => {}
        }
    }
    // 4. hide hidden cards
    for c in &pl.hand {
        if let Ok(bfs) = g.hide_info(pi, c) {
            if pl.runes.len() >= p.hide_min_runes {
                return Some(Action::Hide { uid: c.uid, bf: bfs[0] });
            }
        }
    }
    // 5. abilities: untargeted ones (legend tokens, Empower), Equip onto our best unit
    let mut srcs = vec![pl.legend.uid];
    srcs.extend(g.units().iter().filter(|u| u.ctrl == pi).map(|u| u.uid));
    srcs.extend(pl.gear.iter().filter(|x| x.attached.is_none()).map(|x| x.uid));
    for s in srcs {
        for e in g.abilities_of(s) {
            if e.ab.recycle || e.ab.mana {
                continue;
            }
            let Ok(tg) = g.ability_info(pi, &e) else { continue };
            match tg {
                None => return Some(Action::Ability { payer: e.payer, src: e.src, idx: e.idx, targets: vec![] }),
                Some(t) if e.idx == AB_EQUIP => {
                    if let Some(u) = best(
                        t.options
                            .iter()
                            .filter_map(|id| g.unit(*id))
                            .filter(|u| u.ctrl == pi)
                            .collect::<Vec<_>>()
                            .iter(),
                        |u| g.might(u) + if g.at_bf_pub(u.uid) { 3 } else { 0 },
                    ) {
                        return Some(Action::Ability { payer: e.payer, src: e.src, idx: e.idx, targets: vec![u.uid] });
                    }
                }
                Some(t) if e.ab.harm => {
                    if let Some(u) = best(
                        t.options
                            .iter()
                            .filter_map(|id| g.unit(*id))
                            .filter(|u| g.foe(pi, u.ctrl) && g.at_bf_pub(u.uid))
                            .collect::<Vec<_>>()
                            .iter(),
                        |u| unit_value(u),
                    ) {
                        return Some(Action::Ability { payer: e.payer, src: e.src, idx: e.idx, targets: vec![u.uid] });
                    }
                }
                _ => {}
            }
        }
    }
    // 6. movement
    if let Some(a) = move_choice(g, pi, p) {
        return Some(a);
    }
    // 7. leftover mana: removal that kills anything
    if p.smart & SMART_SPEND_REMOVAL != 0 {
        for c in &cands {
            if c.info.tg.is_none() || c.from_hidden.is_some() {
                continue;
            }
            let es = enemy_opts(g, pi, c);
            let t = match ai_kind(c.card.id) {
                AiKind::Dmg(n) => best(es.iter().filter(|u| g.might(u) - u.damage <= n), |u| unit_value(u)),
                AiKind::Kill => best(es.iter(), |u| unit_value(u)).filter(|u| unit_value(u) >= 3),
                _ => None,
            };
            if let Some(t) = t {
                return Some(play_act(c, vec![t.uid]));
            }
        }
    }
    // 8. contest an opponent's battlefield with a cheap unit
    if p.smart & SMART_PRESSURE != 0 {
        let ready: Vec<&Unit> = g.units().into_iter().filter(|u| u.ctrl == pi && !u.exhausted).collect();
        for i in 0..g.bfs.len() {
            if !g.bfs[i].ctrl.is_some_and(|c| g.foe(pi, c)) {
                continue;
            }
            let movers: Vec<&Unit> = ready.iter().copied().filter(|u| g.can_move_to(u.uid, Dest::Bf(i))).collect();
            if let Some(u) = best(movers.iter(), |u| -unit_value(u)) {
                if unit_value(u) <= 4 {
                    return Some(Action::Move { uids: vec![u.uid], dest: Dest::Bf(i) });
                }
            }
        }
    }
    None
}

fn move_choice(g: &Game, pi: usize, p: &AiParams) -> Option<Action> {
    move_choice_core(g, pi, p, true)
}
/// `reinforce`: also consider moving defenders onto held battlefields.
fn move_choice_core(g: &Game, pi: usize, p: &AiParams, reinforce: bool) -> Option<Action> {
    if blunders(g, p, 31) {
        return None;
    }
    let at_home = |u: &Unit| matches!(g.loc_of(u.uid), Some(Loc::Base(_)));
    let mut ready: Vec<&Unit> = g.units().into_iter().filter(|u| u.ctrl == pi && !u.exhausted).collect();
    // keep some defenders home
    if p.keep_home > 0 {
        let mut home: Vec<&Unit> = ready.iter().copied().filter(|u| at_home(u)).collect();
        home.sort_by_key(|u| -g.might(u));
        let keep: Vec<u32> = home.iter().take(p.keep_home).map(|u| u.uid).collect();
        if g.bfs.iter().any(|b| b.ctrl == Some(pi)) {
            ready.retain(|u| !keep.contains(&u.uid));
        }
    }
    let mut order: Vec<usize> = (0..g.bfs.len()).collect();
    // opponents' battlefields first, the leader's before the others'
    order.sort_by_key(|&i| match g.bfs[i].ctrl {
        Some(c) if g.foe(pi, c) => (0, -g.players[c].points),
        _ => (1, 0),
    });
    for i in order {
        let b = &g.bfs[i];
        let theirs: Vec<&Unit> = b.units.iter().filter(|u| g.foe(pi, u.ctrl)).collect();
        let mine_there = b.units.iter().any(|u| u.ctrl == pi);
        let movers: Vec<&Unit> = ready.iter().copied().filter(|u| g.can_move_to(u.uid, Dest::Bf(i))).collect();
        if theirs.is_empty() {
            if b.ctrl != Some(pi) && !mine_there && !movers.is_empty() {
                let u = best(movers.iter(), |u| {
                    -g.might_with(u, Some(None), Some(i))
                        + if def(u.id).script.trigs.iter().any(|t| matches!(t.on, When::Move | When::MoveToBf)) {
                            3
                        } else {
                            0
                        }
                })
                .unwrap();
                return Some(Action::Move { uids: vec![u.uid], dest: Dest::Bf(i) });
            }
            continue;
        }
        let mut sorted = movers.clone();
        sorted.sort_by_key(|u| -g.might_with(u, Some(Some(Role::Att)), Some(i)));
        let margin = p.attack_margin + if p.smart & SMART_RESPECT != 0 { respect(g, pi, i) } else { 0 };
        if p.smart & SMART_SUBSET != 0 && !sorted.is_empty() {
            // the cheapest group that wins: the rest stay free to take another battlefield or defend
            let k = sorted.len().min(8);
            let mut bestset: Option<(i32, usize, u32)> = None;
            for mask in 1u32..(1 << k) {
                let team: Vec<&Unit> = (0..k).filter(|b| mask & (1 << b) != 0).map(|b| sorted[b]).collect();
                if !sim_combat_m(g, &team, &theirs, i, margin).att_wins {
                    continue;
                }
                let cost = team.iter().map(|u| unit_value(u)).sum::<i32>();
                if bestset.is_none_or(|b| (cost, team.len()) < (b.0, b.1)) {
                    bestset = Some((cost, team.len(), mask));
                }
            }
            if let Some((_, _, mask)) = bestset {
                return Some(Action::Move {
                    uids: (0..k).filter(|b| mask & (1 << b) != 0).map(|b| sorted[b].uid).collect(),
                    dest: Dest::Bf(i),
                });
            }
        } else {
            let mut team: Vec<&Unit> = vec![];
            for u in &sorted {
                team.push(u);
                if sim_combat_m(g, &team, &theirs, i, margin).att_wins {
                    return Some(Action::Move { uids: team.iter().map(|x| x.uid).collect(), dest: Dest::Bf(i) });
                }
            }
        }
        let r = sim_combat(g, &sorted, &theirs, i);
        if p.trade_attack && !sorted.is_empty() && r.def_dead > r.att_dead && r.def_dead >= 1 {
            return Some(Action::Move { uids: sorted.iter().map(|x| x.uid).collect(), dest: Dest::Bf(i) });
        }
    }
    if !reinforce {
        return None;
    }
    // reinforce a held battlefield under threat
    let at_base: Vec<&Unit> = ready.iter().copied().filter(|u| at_home(u)).collect();
    let enemy_base: Vec<&Unit> = g.units().into_iter().filter(|u| g.foe(pi, u.ctrl) && at_home(u)).collect();
    for i in 0..g.bfs.len() {
        if g.bfs[i].ctrl != Some(pi) || at_base.is_empty() {
            continue;
        }
        // only one opponent can attack a battlefield at a time: the biggest threat counts
        let threat: i32 = g
            .opps(pi)
            .iter()
            .map(|&o| {
                enemy_base
                    .iter()
                    .filter(|u| u.ctrl == o)
                    .map(|u| g.might_with(u, Some(Some(Role::Att)), Some(i)))
                    .sum::<i32>()
            })
            .max()
            .unwrap_or(0);
        let defn: i32 = g.bfs[i]
            .units
            .iter()
            .filter(|u| u.ctrl == pi)
            .map(|u| g.might_with(u, Some(Some(Role::Def)), Some(i)))
            .sum();
        if threat as f32 >= defn as f32 * p.reinforce {
            let u = best(at_base.iter(), |u| g.might(u)).unwrap();
            // only when the extra unit makes the defence hold against everything at their base
            if p.smart & SMART_REINFORCE != 0
                && (defn + g.might_with(u, Some(Some(Role::Def)), Some(i)) < threat || threat < defn)
            {
                continue;
            }
            return Some(Action::Move { uids: vec![u.uid], dest: Dest::Bf(i) });
        }
    }
    None
}

/// Might the defenders at battlefield `bi` might add that we can't see: a facedown card there
/// (an Ambush unit or a trick from hiding) and open runes with cards in hand.
fn respect(g: &Game, pi: usize, bi: usize) -> i32 {
    let b = &g.bfs[bi];
    let fd = [b.facedown.as_ref(), b.facedown2.as_ref()].iter().flatten().filter(|f| g.foe(pi, f.owner)).count() as i32;
    let Some(o) = b.units.iter().find(|u| g.foe(pi, u.ctrl)).map(|u| u.ctrl) else { return 2 * fd };
    let open = g.players[o].runes.iter().filter(|r| !r.exhausted).count();
    2 * fd + if open >= 2 && !g.players[o].hand.is_empty() { 1 } else { 0 }
}

/// The opening hand's mulligan (up to 2 cards).
fn mulligan(g: &Game, pi: usize, p: &AiParams) -> Vec<u32> {
    let hand = &g.players[pi].hand;
    if p.smart & SMART_MULL == 0 {
        return hand.iter().filter(|c| def(c.id).energy >= p.mull_cost).take(2).map(|c| c.uid).collect();
    }
    if let Some(v) = mulligan_by_trying(g, pi, p) {
        return v;
    }
    // early plays: units, gear and hidden cards for 3 or less
    let early = hand
        .iter()
        .filter(|c| {
            let d = def(c.id);
            d.energy <= 3 && (matches!(d.ctype, CType::Unit | CType::Gear) || d.hidden)
        })
        .count();
    let mut by_cost: Vec<&Card> = hand.iter().collect();
    by_cost.sort_by_key(|c| -def(c.id).energy);
    let floor = if early < 2 { 5 } else { p.mull_cost };
    by_cost.iter().filter(|c| def(c.id).energy >= floor).take(2).map(|c| c.uid).collect()
}

/// Try each way to mulligan (keep all, ship one, ship two) on a few guessed draws: play our first
/// three turns against an opponent who does nothing and keep the option whose turns go best.
/// Ties go to shipping fewer cards.
fn mulligan_by_trying(g: &Game, pi: usize, p: &AiParams) -> Option<Vec<u32>> {
    let hand: Vec<u32> = g.players[pi].hand.iter().map(|c| c.uid).collect();
    let mut opts: Vec<Vec<u32>> = vec![vec![]];
    for i in 0..hand.len() {
        opts.push(vec![hand[i]]);
        for j in i + 1..hand.len() {
            opts.push(vec![hand[i], hand[j]]);
        }
    }
    let plain = Policy::with(AiParams { smart: p.smart & !(SMART_SIM | SMART_MULL | SMART_TURNPLAN), ..*p });
    let worlds: Vec<Game> =
        (0..4u64).map(|k| determinized(g, pi, g.seed ^ 0x6D75_6C6C ^ (k * 7919) ^ pi as u64)).collect();
    let mut best: Option<(f64, usize)> = None;
    for (oi, o) in opts.iter().enumerate() {
        let mut tot = 0.0;
        for w in &worlds {
            let mut c = w.clone();
            if c.dispatch(pi, Action::Mulligan(o.clone())).is_err() {
                return None;
            }
            for q in 0..c.players.len() {
                if q != pi && !c.mull[q] {
                    let _ = c.dispatch(q, Action::Mulligan(vec![]));
                }
            }
            let mut steps = 0;
            while c.winner.is_none() && c.players[pi].turns < 4 && steps < 600 {
                steps += 1;
                if let Some(r) = c.pending_req().cloned() {
                    if r.player() != pi {
                        let a = ai_choose(&c, &r);
                        if c.answer(r.player(), a).is_err() {
                            break;
                        }
                        continue;
                    }
                }
                match c.priority {
                    Some(q) if q != pi && c.pending.is_none() => {
                        let a = if c.is_open_main(q) { Action::EndTurn } else { Action::Pass };
                        if c.dispatch(q, a).is_err() {
                            break;
                        }
                    }
                    _ => {
                        if !ai_step_with(&mut c, [&plain, &plain]) {
                            break;
                        }
                    }
                }
            }
            tot += evaluate_p(&c, pi, p);
        }
        let v = tot / worlds.len() as f64 - o.len() as f64 * 0.5;
        if best.is_none_or(|b| v > b.0) {
            best = Some((v, oi));
        }
    }
    best.map(|b| opts[b.1].clone())
}

pub(crate) fn heuristic(g: &Game, pi: usize, p: &AiParams) -> Action {
    if g.phase == Phase::Mulligan {
        return Action::Mulligan(mulligan(g, pi, p));
    }
    if !g.chain.is_empty() {
        return if p.smart & SMART_BEGINNER != 0 { Action::Pass } else { ai_counter(g, pi).unwrap_or(Action::Pass) };
    }
    if g.showdown.is_some() {
        return ai_showdown(g, pi, p).unwrap_or(Action::Pass);
    }
    ai_main(g, pi, p).unwrap_or(Action::EndTurn)
}

/// The Normal AI's next action when it has priority (or during mulligan).
pub fn ai_act(g: &Game, pi: usize) -> Action {
    ai_act_with(g, pi, &Policy::default())
}

/// The next action for a seat played by `pol`.
pub fn ai_act_with(g: &Game, pi: usize, pol: &Policy) -> Action {
    if pol.level == Level::Hard {
        if let Some(a) = hard_act(g, pi, pol) {
            return a;
        }
    }
    if pol.level == Level::Normal && pol.p.smart & SMART_GREEDY != 0 {
        if let Some(a) = greedy_act(g, pi, &pol.p) {
            return a;
        }
    }
    heuristic(g, pi, &pol.p)
}

/// The AI's answer to a pending choice.
pub fn ai_choose(g: &Game, req: &Req) -> Ans {
    match req {
        Req::Discard { p, n, .. } => {
            let mut h: Vec<&Card> = g.players[*p].hand.iter().collect();
            h.sort_by_key(|c| card_value(c));
            Ans::Cards(h.iter().take(*n).map(|c| c.uid).collect())
        }
        Req::YesNo { ai, .. } => Ans::Bool(*ai),
        Req::PickUnit { p, options, ai, optional, .. } => {
            if *ai == PickAi::None {
                return Ans::Uid(None);
            }
            let mut us: Vec<&Unit> = options.iter().filter_map(|id| g.unit(*id)).collect();
            match ai {
                PickAi::Theirs => {
                    let t: Vec<&Unit> = us.iter().copied().filter(|u| g.foe(*p, u.ctrl)).collect();
                    if !t.is_empty() {
                        us = t;
                    } else if *optional {
                        return Ans::Uid(None);
                    }
                }
                PickAi::Mine => {
                    let t: Vec<&Unit> = us.iter().copied().filter(|u| u.ctrl == *p).collect();
                    if !t.is_empty() {
                        us = t;
                    } else if *optional {
                        return Ans::Uid(None);
                    }
                }
                _ => {}
            }
            let pick = if *ai == PickAi::Worst {
                best(us.iter(), |u| -unit_value(u))
            } else {
                best(us.iter(), |u| unit_value(u))
            };
            Ans::Uid(pick.map(|u| u.uid).or(options.first().copied()))
        }
        // "Choose an opponent …" lists g.opps(p) in order: hurt the leader, give gifts to the one furthest behind
        Req::Mode { p, prompt, options } if prompt.starts_with("Choose an opponent") => {
            let os = g.opps(*p);
            let gift = ["to draw", "to get", "score"].iter().any(|k| prompt.contains(k));
            let want = if gift { g.trailing_foe(*p) } else { g.leader_foe(*p) };
            Ans::Mode(os.iter().position(|&o| o == want).unwrap_or(0).min(options.len().saturating_sub(1)))
        }
        Req::Mode { .. } => Ans::Mode(0),
        Req::PickCard { options, cards, .. } => {
            // the most expensive card is usually the best one to get back, play or take away
            let i =
                (0..options.len()).max_by_key(|&i| (def(cards[i]).energy + def(cards[i]).power, std::cmp::Reverse(i)));
            Ans::Uid(i.map(|i| options[i]))
        }
        Req::PickLoc { options, .. } => Ans::Loc(if options.contains(&Dest::Base) { Dest::Base } else { options[0] }),
        Req::Assign { list, total, .. } => Ans::Assign(auto_assign(list, *total)),
    }
}

/// One-ply search: each candidate is played out until it resolves and the positions compared.
fn greedy_act(g: &Game, pi: usize, p: &AiParams) -> Option<Action> {
    if g.phase != Phase::Main || !g.chain.is_empty() || g.pending.is_some() {
        return None;
    }
    if g.showdown.is_some() {
        return None;
    }
    let cands = candidates(g, pi, p);
    if cands.len() <= 1 {
        return None;
    }
    let vals = one_ply(g, pi, p, &cands);
    let (bi, bv) = vals.iter().enumerate().max_by(|x, y| x.1.total_cmp(y.1)).map(|(i, v)| (i, *v))?;
    let margin = if p.brain.is_some_and(|_| crate::brain::fits(g)) { BRAIN_MARGIN } else { GREEDY_MARGIN };
    if bi != 0 && bv > vals[0] + margin {
        Some(cands[bi].clone())
    } else {
        None
    }
}
/// Value of each candidate after it resolves (combat included), for `pi`. Illegal moves get MIN.
pub(crate) fn one_ply(g: &Game, pi: usize, p: &AiParams, cands: &[Action]) -> Vec<f64> {
    let plain = Policy::with(AiParams { smart: p.smart & !SMART_SIM, ..*p });
    // the opponent's hidden cards as `pi` would guess them (not their real ones)
    let world = guess_world(g, pi, p);
    let brain = p.brain.filter(|_| crate::brain::fits(g));
    cands
        .iter()
        .map(|a| {
            let mut c = world.clone();
            if c.dispatch(pi, a.clone()).is_err() {
                return f64::MIN;
            }
            let mut steps = 0;
            while c.winner.is_none()
                && (c.pending.is_some() || !c.chain.is_empty() || c.showdown.is_some())
                && steps < 120
            {
                if !ai_step_with(&mut c, [&plain, &plain]) {
                    break;
                }
                steps += 1;
            }
            if matches!(a, Action::EndTurn) && brain.is_none() {
                return evaluate_p(g, pi, p);
            }
            if p.smart & SMART_TURNPLAN != 0 {
                // the rest of this turn as the plain heuristic would play it (it ends the turn itself)
                let turn = c.turn_num;
                while c.winner.is_none() && c.turn_num == turn && c.active == pi && steps < 200 {
                    if c.pending.is_none()
                        && c.chain.is_empty()
                        && c.showdown.is_none()
                        && c.priority == Some(pi)
                        && c.is_open_main(pi)
                    {
                        let a2 = heuristic(&c, pi, &plain.p);
                        if matches!(a2, Action::EndTurn) {
                            break;
                        }
                        if c.dispatch(pi, a2).is_err() {
                            break;
                        }
                    } else if !ai_step_with(&mut c, [&plain, &plain]) {
                        break;
                    }
                    steps += 1;
                }
            }
            if let Some(b) = brain {
                // it reads positions as the turn has just changed hands: end this one
                let turn = g.turn_num;
                while c.winner.is_none() && c.turn_num == turn && steps < 260 {
                    let ok = if c.is_open_main(pi) {
                        c.dispatch(pi, Action::EndTurn).is_ok()
                    } else {
                        ai_step_with(&mut c, [&plain, &plain])
                    };
                    if !ok {
                        break;
                    }
                    steps += 1;
                }
                return b.value(&c, pi) * 100.0;
            }
            evaluate_p(&c, pi, p)
        })
        .collect()
}
/// How much better (in `evaluate` points) a move must look to override the heuristic. Tested 0-25; 3 was best.
const GREEDY_MARGIN: f64 = 3.0;
/// The same with a learned judge, in percent of win chance.
const BRAIN_MARGIN: f64 = 0.5;

/// Try each answer to a prompt, let the effect finish, and keep the best resulting position.
/// Returns the game with the chosen answer applied.
fn smart_choice(g: &Game, req: &Req, sp: &AiParams) -> Option<Ans> {
    let p = req.player();
    let mut opts: Vec<Ans> = match req {
        Req::Mode { options, .. } if options.len() > 1 => (0..options.len()).map(Ans::Mode).collect(),
        Req::YesNo { .. } => vec![Ans::Bool(true), Ans::Bool(false)],
        Req::PickUnit { options, optional, .. } if options.len() > 1 || *optional => {
            let mut v: Vec<Ans> = options.iter().take(8).map(|&o| Ans::Uid(Some(o))).collect();
            if *optional {
                v.push(Ans::Uid(None));
            }
            v
        }
        Req::PickCard { options, optional, .. } if options.len() > 1 => {
            let mut v: Vec<Ans> = options.iter().take(8).map(|&o| Ans::Uid(Some(o))).collect();
            if *optional {
                v.push(Ans::Uid(None));
            }
            v
        }
        _ => return None,
    };
    // the plain heuristic's answer goes first and wins ties
    let first = ai_choose(g, req);
    opts.retain(|a| format!("{a:?}") != format!("{first:?}"));
    opts.insert(0, first);
    let plain = Policy::with(AiParams { smart: sp.smart & SMART_PEEK, ..*sp });
    let world = guess_world(g, p, sp);
    let mut best: Option<(f64, Ans)> = None;
    for (k, a) in opts.into_iter().enumerate() {
        let mut c = world.clone();
        if c.answer(p, a.clone()).is_err() {
            continue;
        }
        // let the effect and any responses finish
        let mut steps = 0;
        while c.winner.is_none() && (c.pending.is_some() || !c.chain.is_empty()) && steps < 80 {
            if !ai_step_with(&mut c, [&plain, &plain]) {
                break;
            }
            steps += 1;
        }
        let v = evaluate_p(&c, p, sp) + if k == 0 { 0.5 } else { 0.0 };
        if best.as_ref().is_none_or(|b| v > b.0) {
            best = Some((v, a));
        }
    }
    let (_, a) = best?;
    let mut real = g.search_copy();
    real.answer(p, a.clone()).ok()?;
    Some(a)
}

/// Drive one step for whoever must act, with the Normal AI on both sides.
pub fn ai_step(g: &mut Game) -> bool {
    let p = Policy::default();
    ai_step_with(g, [&p, &p])
}

/// Drive one step for whoever must act, each seat with its own policy (seat `i` uses `pols[i % N]`).
/// False if nothing could be done.
pub fn ai_step_with<const N: usize>(g: &mut Game, pols: [&Policy; N]) -> bool {
    let pol = |i: usize| pols[i % N];
    if g.winner.is_some() {
        return false;
    }
    if let Some(req) = g.pending_req().cloned() {
        if pol(req.player()).p.smart & SMART_CHOICES != 0 && pol(req.player()).level != Level::Easy {
            // answer the real game (not a copy) so a recorded game keeps its record
            if let Some(a) = smart_choice(g, &req, &pol(req.player()).p) {
                return g.answer(req.player(), a).is_ok();
            }
        }
        let a = ai_choose(g, &req);
        // a choice can make the whole action illegal (an additional cost that no longer pays enough):
        // try the other options before giving up
        if let Req::PickUnit { options, optional, .. } = &req {
            if options.len() > 1 || *optional {
                let mut alts: Vec<Ans> = vec![a.clone()];
                alts.extend(options.iter().map(|&o| Ans::Uid(Some(o))));
                if *optional {
                    alts.push(Ans::Uid(None));
                }
                for alt in alts {
                    let mut t = g.search_copy();
                    if t.answer(req.player(), alt.clone()).is_ok() {
                        return g.answer(req.player(), alt).is_ok();
                    }
                }
            }
        }
        return g.answer(req.player(), a).is_ok();
    }
    let pi = if g.phase == Phase::Mulligan {
        match (0..g.players.len()).find(|&i| !g.mull[i] && !g.out[i]) {
            Some(i) => i,
            None => return false,
        }
    } else {
        match g.priority {
            Some(p) => p,
            None => return false,
        }
    };
    let a = ai_act_with(g, pi, pol(pi));
    if g.dispatch(pi, a).is_err() {
        let fb = if !g.chain.is_empty() || g.showdown.is_some() { Action::Pass } else { Action::EndTurn };
        return g.dispatch(pi, fb).is_ok();
    }
    true
}

/// Play a whole game; returns the winner (None if it stalls).
pub fn play_out<const N: usize>(g: &mut Game, pols: [&Policy; N], max_steps: usize) -> Option<usize> {
    let mut steps = 0;
    while g.winner.is_none() && steps < max_steps && g.turn_num < 150 {
        if !ai_step_with(g, pols) {
            break;
        }
        steps += 1;
    }
    g.winner
}

// ============================================================================ Hard: determinized look-ahead
use crate::belief::Rng;

/// One guessed world for a quick look-ahead by `pi` (the real game with SMART_PEEK).
fn guess_world(g: &Game, pi: usize, p: &AiParams) -> Game {
    if p.smart & SMART_PEEK != 0 {
        return g.search_copy();
    }
    let mut c = g.search_copy();
    let seed = g.seed ^ g.log_n.wrapping_mul(0x2545_F491_4F6C_DD1D) ^ pi as u64;
    let mut r = Rng(seed);
    for o in (0..c.players.len()).filter(|&o| o != pi) {
        crate::belief::redeal(&mut c, o, &mut r);
    }
    // an answer replays from the prompt's snapshot, so the guess has to be there too
    if let Some(pd) = c.pending.as_mut() {
        let mut r = Rng(seed);
        let snap = &mut pd.snapshot;
        for o in (0..snap.players.len()).filter(|&o| o != pi) {
            crate::belief::redeal(snap, o, &mut r);
        }
    }
    c
}

/// A determinized copy of `g` for `viewer`.
pub fn determinized(g: &Game, viewer: usize, seed: u64) -> Game {
    let mut c = g.search_copy();
    determinize_sized(&mut c, viewer, seed);
    c
}
/// Replace everything `viewer` can't see with a guess consistent with what it can: each
/// opponent's hand, deck and facedown cards come from `belief` (their list guessed from the
/// legend, the cards seen and the known lists; the hand weighed by how their last turn went),
/// both decks and rune decks are reordered, and the game's RNG is reseeded.
fn determinize_sized(g: &mut Game, viewer: usize, seed: u64) {
    let mut r = Rng(seed ^ 0xA076_1D64_78BD_642F);
    for o in (0..g.players.len()).filter(|&o| o != viewer) {
        crate::belief::redeal(g, o, &mut r);
    }
    let mut d = std::mem::take(&mut g.players[viewer].deck);
    r.shuffle(&mut d);
    g.players[viewer].deck = d;
    for p in 0..g.players.len() {
        let mut rd = std::mem::take(&mut g.players[p].rune_deck);
        r.shuffle(&mut rd);
        g.players[p].rune_deck = rd;
    }
    g.seed = r.next();
}

/// The old determinization, for comparisons: the opponent's *real* hand, deck and facedown cards
/// reshuffled together (it knew their exact list).
pub fn determinized_exact(g: &Game, viewer: usize, seed: u64) -> Game {
    let mut g = g.search_copy();
    let mut r = Rng(seed ^ 0xA076_1D64_78BD_642F);
    for o in (0..g.players.len()).filter(|&o| o != viewer) {
        let hand = g.players[o].hand.len();
        let fd: Vec<usize> =
            (0..g.bfs.len()).filter(|&i| g.bfs[i].facedown.as_ref().is_some_and(|f| f.owner == o)).collect();
        let mut pool: Vec<Card> = vec![];
        pool.append(&mut g.players[o].hand);
        pool.append(&mut g.players[o].deck);
        for &i in &fd {
            pool.push(g.bfs[i].facedown.as_ref().unwrap().card.clone());
        }
        r.shuffle(&mut pool);
        for &i in &fd {
            let c = match pool.iter().position(|c| def(c.id).hidden) {
                Some(k) => pool.remove(k),
                None => pool.pop().unwrap(),
            };
            g.bfs[i].facedown.as_mut().unwrap().card = c;
        }
        let rest = pool.split_off(hand.min(pool.len()));
        g.players[o].hand = pool;
        g.players[o].deck = rest;
    }
    let mut d = std::mem::take(&mut g.players[viewer].deck);
    r.shuffle(&mut d);
    g.players[viewer].deck = d;
    for p in 0..g.players.len() {
        let mut rd = std::mem::take(&mut g.players[p].rune_deck);
        r.shuffle(&mut rd);
        g.players[p].rune_deck = rd;
    }
    g.seed = r.next();
    g
}

/// Position features for `pi`, each "mine minus theirs" (except `to_move`):
/// points, points², battlefields held, board Might, board unit value, cards in hand
/// (champion included), runes, gear, Might at battlefields, and +1 if it's `pi`'s turn.
pub const N_FEAT: usize = 10;
pub fn eval_features(g: &Game, pi: usize) -> [f64; N_FEAT] {
    let side = |s: usize| -> [f64; 9] {
        let p = &g.players[s];
        let pts = p.points as f64;
        let mine: Vec<&Unit> = g.units().into_iter().filter(|u| u.ctrl == s).collect();
        let might: f64 = mine.iter().map(|u| g.might(u) as f64).sum();
        let value: f64 = mine.iter().map(|u| unit_value(u) as f64).sum();
        let at_bf: f64 =
            mine.iter().filter(|u| matches!(g.loc_of(u.uid), Some(Loc::Bf(_)))).map(|u| g.might(u) as f64).sum();
        let held = g.bfs.iter().filter(|b| b.ctrl == Some(s)).count() as f64;
        let cards = p.hand.len() as f64 + if p.champion.is_some() { 1.0 } else { 0.0 };
        [pts, pts * pts, held, might, value, cards, p.runes.len() as f64, p.gear.len() as f64, at_bf]
    };
    let (mut a, b) = (side(pi), side(if g.players.len() == 2 { opp(pi) } else { g.leader_foe(pi) }));
    if g.mode == crate::game::Mode::Duo {
        if let Some(al) = g.ally(pi) {
            let s = side(al);
            for i in [2, 3, 4, 8] {
                a[i] += 0.5 * s[i];
            }
        }
    }
    let mut f = [0.0; N_FEAT];
    for i in 0..9 {
        f[i] = a[i] - b[i];
    }
    f[9] = if g.active == pi { 1.0 } else { -1.0 };
    f
}
/// The original hand-set weights (points 40, points² 3, held 18, board might 2 + value 1, hand 1.5, runes 3, gear 3).
pub const EVAL_HAND: [f64; N_FEAT] = [40.0, 3.0, 18.0, 2.0, 1.0, 1.5, 3.0, 3.0, 0.0, 0.0];

/// Position value for `pi` (used at the end of a look-ahead), with the default weights.
pub fn evaluate(g: &Game, pi: usize) -> f64 {
    evaluate_p(g, pi, &AiParams::TUNED)
}
pub fn evaluate_p(g: &Game, pi: usize, p: &AiParams) -> f64 {
    if let Some(w) = g.winner {
        return if g.same_team(w, pi) { 10_000.0 } else { -10_000.0 };
    }
    let f = eval_features(g, pi);
    let foe = if g.players.len() == 2 { opp(pi) } else { g.leader_foe(pi) };
    p.ew.iter().zip(f.iter()).map(|(w, x)| w * x).sum::<f64>() + xp_value(g, pi, true) - xp_value(g, foe, false)
}

/// Per card: bit k set if its text has a Level that's 3, 6, 11 or 16 (k = 0..3), bit 7 if it uses
/// XP at all (gains, spends or Levels).
fn xp_bits(id: Cid) -> u8 {
    static T: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        crate::catalog::catalog()
            .cards
            .iter()
            .map(|c| {
                let t = c.text.as_str();
                let mut b = 0u8;
                for (k, n) in [3, 6, 11, 16].iter().enumerate() {
                    if t.contains(&format!("[Level {n}]")) {
                        b |= 1 << k;
                    }
                }
                if b != 0 || t.contains(" XP") {
                    b |= 0x80;
                }
                b
            })
            .collect()
    })[id.idx()]
}
/// Whether XP matters to a player, from what may be known (as for `xp_value`): they have some, or
/// their legend, the cards they've shown, or (`own`) their own deck use it.
pub fn uses_xp(g: &Game, s: usize, own: bool) -> bool {
    let p = &g.players[s];
    if p.xp > 0 {
        return true;
    }
    let mut bits = xp_bits(p.legend.id);
    for u in g.units().into_iter().filter(|u| u.ctrl == s) {
        bits |= xp_bits(u.id);
    }
    for x in p.gear.iter() {
        bits |= xp_bits(x.id);
    }
    for x in p.trash.iter() {
        bits |= xp_bits(x.id);
    }
    if own {
        for x in p.hand.iter().chain(p.deck.iter()).chain(p.champion.iter()) {
            bits |= xp_bits(x.id);
        }
    }
    bits & 0x80 != 0
}
/// What a player's XP is worth: a little per point (it pays for abilities), and a step for each
/// Level their cards use that they've reached. Only from what may be known: your own cards (your
/// deck list), and for an opponent their legend and the cards they've shown (board and trash).
/// XP counts for almost nothing to a deck with no XP cards.
pub fn xp_value(g: &Game, s: usize, own: bool) -> f64 {
    let p = &g.players[s];
    if p.xp <= 0 {
        return 0.0;
    }
    let mut bits = xp_bits(p.legend.id);
    for u in g.units().into_iter().filter(|u| u.ctrl == s) {
        bits |= xp_bits(u.id);
    }
    for x in p.gear.iter() {
        bits |= xp_bits(x.id);
    }
    for x in p.trash.iter() {
        bits |= xp_bits(x.id);
    }
    if own {
        for x in p.hand.iter().chain(p.deck.iter()).chain(p.champion.iter()) {
            bits |= xp_bits(x.id);
        }
    }
    let xp = p.xp.min(20) as f64;
    if bits & 0x80 == 0 {
        return 0.1 * xp;
    }
    let mut v = 0.5 * xp;
    for (k, n) in [3, 6, 11, 16].iter().enumerate() {
        if bits & (1 << k) != 0 && p.xp >= *n {
            v += 2.0;
        }
    }
    v
}

/// Candidate actions worth comparing (the heuristic's pick is always first).
pub(crate) fn candidates(g: &Game, pi: usize, p: &AiParams) -> Vec<Action> {
    let mut v = vec![heuristic(g, pi, p)];
    let push = |a: Action, v: &mut Vec<Action>| {
        if !v.iter().any(|x| format!("{x:?}") == format!("{a:?}")) {
            v.push(a);
        }
    };
    if g.showdown.is_some() {
        push(Action::Pass, &mut v);
        if let Some(sd) = &g.showdown {
            if let Some(a) = ai_trick(g, pi, sd.bf) {
                push(a, &mut v);
            }
        }
        return v;
    }
    push(Action::EndTurn, &mut v);
    let cands = playables(g, pi);
    for c in &cands {
        let d = def(c.card.id);
        match d.ctype {
            CType::Unit | CType::Gear => {
                if let Some(a) = body_act(g, pi, c, p) {
                    push(a, &mut v);
                }
            }
            _ => {
                let tg = c.info.tg.as_ref();
                match tg {
                    None => {
                        push(play_act(c, vec![]), &mut v);
                        if let Some(a) = with_extra(c, vec![]) {
                            push(a, &mut v);
                        }
                    }
                    Some(t) if t.n >= 2 => {
                        let mut mine: Vec<&Unit> = t.options.iter().filter_map(|id| g.unit(*id)).collect();
                        mine.sort_by_key(|u| -g.might(u));
                        if mine.len() >= 2 {
                            push(play_act(c, vec![mine[0].uid, mine[1].uid]), &mut v);
                        }
                    }
                    Some(_) => {
                        // the two most valuable enemy targets
                        let mut es = enemy_opts(g, pi, c);
                        es.sort_by_key(|u| -unit_value(u));
                        for u in es.iter().take(2) {
                            push(play_act(c, vec![u.uid]), &mut v);
                            if let Some(a) = with_extra(c, vec![u.uid]) {
                                push(a, &mut v);
                            }
                        }
                    }
                }
            }
        }
    }
    let pl = &g.players[pi];
    let mut hides = 0;
    for c in &pl.hand {
        if let Ok(bfs) = g.hide_info(pi, c) {
            // where we hold the most Might (it's likeliest to stay ours)
            let bf = *bfs.iter().max_by_key(|&&b| (held_might(g, pi, b), std::cmp::Reverse(b))).unwrap_or(&bfs[0]);
            push(Action::Hide { uid: c.uid, bf }, &mut v);
            hides += 1;
            if hides >= 3 || p.smart & SMART_FLIPS == 0 {
                break;
            }
        }
    }
    let mut srcs = vec![pl.legend.uid];
    srcs.extend(g.units().iter().filter(|u| u.ctrl == pi).map(|u| u.uid));
    srcs.extend(pl.gear.iter().map(|x| x.uid));
    for s in srcs {
        for e in g.abilities_of(s) {
            if !e.ab.has_targets && !e.ab.mana && g.ability_info(pi, &e).is_ok() {
                push(Action::Ability { payer: e.payer, src: e.src, idx: e.idx, targets: vec![] }, &mut v);
            }
        }
    }
    // moves: everything ready to each battlefield, and the single best unit to each
    let ready: Vec<&Unit> = g.units().into_iter().filter(|u| u.ctrl == pi && !u.exhausted).collect();
    for i in 0..g.bfs.len() {
        let movers: Vec<&Unit> = ready.iter().copied().filter(|u| g.can_move_to(u.uid, Dest::Bf(i))).collect();
        if movers.is_empty() {
            continue;
        }
        push(Action::Move { uids: movers.iter().map(|u| u.uid).collect(), dest: Dest::Bf(i) }, &mut v);
        if let Some(u) = best(movers.iter(), |u| g.might(u)) {
            push(Action::Move { uids: vec![u.uid], dest: Dest::Bf(i) }, &mut v);
        }
    }
    v.truncate(24);
    v
}

/// How many threads Hard's search uses: the machine's cores, at most 4.
fn search_threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 4)
}

/// Runs `f` over the jobs on up to `threads` threads; the results come back in the jobs' order.
fn run_jobs<R: Send>(
    jobs: Vec<(usize, Game)>,
    threads: usize,
    f: &(dyn Fn(usize, Game) -> R + Sync),
) -> Vec<(usize, R)> {
    if threads <= 1 || jobs.len() <= 1 {
        return jobs.into_iter().map(|(i, w)| (i, f(i, w))).collect();
    }
    // deal the jobs out like cards, so each thread gets a similar mix
    let n = threads.min(jobs.len());
    let mut hands: Vec<Vec<(usize, usize, Game)>> = (0..n).map(|_| vec![]).collect();
    for (k, (i, w)) in jobs.into_iter().enumerate() {
        hands[k % n].push((k, i, w));
    }
    let mut out: Vec<(usize, usize, R)> = std::thread::scope(|sc| {
        let hs: Vec<_> = hands
            .into_iter()
            .map(|h| sc.spawn(move || h.into_iter().map(|(k, i, w)| (k, i, f(i, w))).collect::<Vec<_>>()))
            .collect();
        hs.into_iter().flat_map(|h| h.join().expect("a search thread panicked")).collect()
    });
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|(_, i, r)| (i, r)).collect()
}

/// Hard's pick: compare candidates by short determinized futures. None = use the heuristic.
fn hard_act(g: &Game, pi: usize, pol: &Policy) -> Option<Action> {
    let sc = hard_scores(g, pi, pol)?;
    // among the candidates that lasted to the final round, the best average; a small bias toward
    // the heuristic's own pick (first) breaks ties sensibly
    let most = sc.iter().map(|x| x.2).max().unwrap_or(0);
    sc.into_iter()
        .enumerate()
        .filter(|(_, x)| x.2 == most)
        .map(|(i, (a, v, _))| (a, v + if i == 0 { 1.0 } else { 0.0 }))
        .max_by(|x, y| x.1.total_cmp(&y.1))
        .map(|x| x.0)
}

/// Every candidate with its average look-ahead value and how many futures it got (the heuristic's
/// pick first). None when there's nothing to compare. Used by Hard and the training diagnostics.
///
/// The futures are played in guessed worlds (`determinized`: the opponent's cards as Hard would
/// guess them) to the end of the turn after next of each side (`horizon` turns: Hard's turn now,
/// theirs, Hard's next, theirs, Hard's third, theirs). With `halving`, every candidate first gets
/// that many futures; the better half then gets twice as many, and so on, while the work
/// `budget` lasts. All candidates share the same worlds, so they're compared on the same luck.
pub fn hard_scores(g: &Game, pi: usize, pol: &Policy) -> Option<Vec<(Action, f64, usize)>> {
    if g.phase == Phase::Mulligan || !g.chain.is_empty() || g.pending.is_some() {
        return None;
    }
    // (the network only knows 1v1)
    let brain = pol.brain.filter(|_| crate::brain::fits(g));
    let mut pol = *pol;
    if brain.is_some() {
        (pol.horizon, pol.samples) = pol.look;
        // it also picks the moves worth a closer look, and plans Hard's own turns inside the futures
        // (55.4% ± 4.4 against futures played by the plain heuristics, for less thinking)
        pol.p.brain = brain;
        pol.own_smart = SMART_SIM | SMART_TURNPLAN;
    }
    let pol = &pol;
    let mut cands = candidates(g, pi, &pol.p);
    if cands.len() <= 1 {
        return None;
    }
    if pol.prescreen > 0 && cands.len() > pol.prescreen && g.showdown.is_none() {
        // spend the futures on the heuristic's pick plus the best few by a one-move look-ahead
        let v = one_ply(g, pi, &pol.p, &cands);
        let mut idx: Vec<usize> = (1..cands.len()).filter(|&i| v[i] > f64::MIN).collect();
        idx.sort_by(|a, b| v[*b].total_cmp(&v[*a]));
        idx.truncate(pol.prescreen - 1);
        let keep: Vec<Action> =
            std::iter::once(cands[0].clone()).chain(idx.into_iter().map(|i| cands[i].clone())).collect();
        cands = keep;
    }
    let normal = Policy::with(AiParams { smart: pol.future_smart | (pol.p.smart & SMART_PEEK), ..pol.p });
    let own = if pol.own_smart != 0 {
        Policy::with(AiParams { smart: pol.own_smart | (pol.p.smart & SMART_PEEK), ..pol.p })
    } else {
        normal
    };
    let t0 = g.turn_num;
    let base_seed = g.seed ^ (g.log_n << 17) ^ pi as u64;
    let world = |k: usize| {
        if pol.p.smart & SMART_PEEK != 0 {
            determinized_exact(g, pi, base_seed.wrapping_add(k as u64 * 7919))
        } else {
            determinized(g, pi, base_seed.wrapping_add(k as u64 * 7919))
        }
    };
    let mut worlds: Vec<Game> = vec![];
    let mut spent: u64 = 0;
    // one future, on a copy of a world: the candidate, then both sides play on to the horizon.
    // Returns its value and the steps it took (None: the candidate can't be played there)
    let future = |a: &Action, mut s: Game| -> Option<(f64, u64)> {
        if s.dispatch(pi, a.clone()).is_err() {
            return None;
        }
        let mut steps = 0;
        let end = if pol.horizon == 0 { u32::MAX } else { t0 + pol.horizon - 1 };
        let pols: Vec<&Policy> = (0..s.players.len()).map(|i| if i == pi { &own } else { &normal }).collect();
        while s.winner.is_none() && s.turn_num <= end && steps < 8000 {
            let ok = if pols.len() == 2 {
                ai_step_with(&mut s, [pols[0], pols[1]])
            } else if pols.len() == 3 {
                ai_step_with(&mut s, [pols[0], pols[1], pols[2]])
            } else {
                ai_step_with(&mut s, [pols[0], pols[1], pols[2], pols[3]])
            };
            if !ok {
                break;
            }
            steps += 1;
        }
        if let Some(b) = brain {
            // (percent, so the small bias toward the heuristic's pick stays small)
            return Some((b.value(&s, pi) * 100.0, steps as u64 + 1));
        }
        // a facedown card is still a card to play (for free); without this, hiding looks like losing one
        let fd = |o: usize| {
            s.bfs
                .iter()
                .flat_map(|b| [b.facedown.as_ref(), b.facedown2.as_ref()])
                .flatten()
                .filter(|f| f.owner == o)
                .count() as f64
        };
        let fdv = if pol.p.smart & SMART_FLIPS != 0 && s.winner.is_none() {
            pol.p.ew[5] * (fd(pi) - (0..s.players.len()).filter(|&o| o != pi).map(fd).sum::<f64>())
        } else {
            0.0
        };
        Some(((evaluate_p(&s, pi, &pol.p) + fdv).clamp(-pol.win_cap, pol.win_cap), steps as u64 + 1))
    };
    // futures run on several cores (up to 4: the rest is the UI's); each is independent of the
    // others, so the results are the same however they're split
    let threads = pol.threads.unwrap_or_else(search_threads);
    let n = cands.len();
    let mut sum = vec![0.0f64; n];
    let mut got = vec![0usize; n];
    let mut bad = vec![false; n];
    let mut alive: Vec<usize> = (0..n).collect();
    let mut target = if pol.halving == 0 { pol.samples } else { pol.halving };
    let start = std::time::Instant::now();
    let over = |f: f64| pol.think_ms > 0 && start.elapsed().as_secs_f64() * 1000.0 >= pol.think_ms as f64 * f;
    loop {
        while worlds.len() < target {
            worlds.push(world(worlds.len()));
        }
        // round-robin over the candidates, so running out of time leaves them evenly sampled: each
        // wave gives every live candidate its next future or few (enough to keep the cores busy)
        let mut cut = false;
        while !cut && alive.iter().any(|&i| !bad[i] && got[i] < target) {
            let live: Vec<usize> = alive.iter().copied().filter(|&i| !bad[i] && got[i] < target).collect();
            let per = threads.div_ceil(live.len()).max(1);
            let jobs: Vec<(usize, Game)> = live
                .iter()
                .flat_map(|&i| (got[i]..(got[i] + per).min(target)).map(move |k| (i, k)))
                .map(|(i, k)| (i, worlds[k].clone()))
                .collect();
            for (i, r) in run_jobs(jobs, threads, &|i, w| future(&cands[i], w)) {
                match r {
                    Some((v, st)) if !bad[i] => {
                        sum[i] += v;
                        got[i] += 1;
                        spent += st;
                    }
                    Some(_) => {}
                    None => bad[i] = true,
                }
            }
            // well over time: settle with what we have (everyone still alive has the same count, give or take a wave)
            if over(2.0) && alive.iter().all(|&i| bad[i] || got[i] >= 2) {
                cut = true;
            }
        }
        alive.retain(|&i| !bad[i]);
        if cut || pol.halving == 0 || alive.len() <= 1 || spent >= pol.budget || over(1.0) {
            break;
        }
        // keep the better half (the heuristic's pick only on merit), at least two
        alive.sort_by(|&a, &b| (sum[b] / got[b] as f64).total_cmp(&(sum[a] / got[a] as f64)));
        if alive.len() > 2 {
            alive.truncate(alive.len().div_ceil(2));
        }
        target *= 2;
        if target > if brain.is_some() { 256 } else { 64 } {
            break;
        }
    }
    // (finalists of a cut-short round differ by at most one future: plain means are fair enough)
    let out: Vec<(Action, f64, usize)> = (0..n)
        .filter(|&i| !bad[i] && got[i] > 0)
        .map(|i| (cands[i].clone(), sum[i] / got[i] as f64, if alive.contains(&i) { usize::MAX } else { got[i] }))
        .collect();
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn determinize_hides_the_opponents_cards_but_keeps_counts() {
        let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 9, Some(0));
        let p = Policy::default();
        for _ in 0..40 {
            ai_step_with(&mut g, [&p, &p]);
        }
        let d = determinized(&g, 0, 1);
        assert_eq!(d.players[1].hand.len(), g.players[1].hand.len());
        assert_eq!(d.players[1].deck.len(), g.players[1].deck.len());
        assert_eq!(
            d.players[0].hand.iter().map(|c| c.uid).collect::<Vec<_>>(),
            g.players[0].hand.iter().map(|c| c.uid).collect::<Vec<_>>(),
            "own hand is known"
        );
        let mut all: Vec<u32> = d.players[1].hand.iter().chain(d.players[1].deck.iter()).map(|c| c.uid).collect();
        let mut was: Vec<u32> = g.players[1].hand.iter().chain(g.players[1].deck.iter()).map(|c| c.uid).collect();
        all.sort();
        was.sort();
        assert_eq!(all, was);
    }
    #[test]
    fn every_level_finishes_games() {
        for (k, lv) in [Level::Easy, Level::Hard].into_iter().enumerate() {
            let a = Policy { samples: 2, ..Policy::new(lv) };
            let b = Policy::default();
            let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 40 + k as u64, None);
            assert!(play_out(&mut g, [&a, &b], 6000).is_some(), "{lv:?} stalled");
        }
    }
}
