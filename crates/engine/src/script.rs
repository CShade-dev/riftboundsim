//! The effect language. Every card's behavior is a `Script`: targets chosen as it's played,
//! a spell effect, triggered abilities, activated abilities and static abilities, built from
//! the small pieces below. `scripts/` holds one script per card; `effects.rs` runs them.
//!
//! Anything the pieces can't express goes in a `Custom` hook (a plain fn), so unusual cards
//! never force a new engine feature just for themselves.

use crate::game::{Ctx, Game, R};

pub type CustomEff = fn(&mut Game, &mut Ctx) -> R<()>;
pub type CustomCond = fn(&Game, &Ctx) -> bool;
pub type CustomN = fn(&Game, &Ctx) -> i32;
/// Extra filter test on an object uid, from the point of view of `ctx`.
pub type CustomF = fn(&Game, &Ctx, u32) -> bool;
/// A static test on a unit (for conditional keywords / might): (game, unit uid, source uid).
pub type UnitCond = fn(&Game, u32, u32) -> bool;

// ---------------------------------------------------------------------------- filters
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Any,
    Friendly,
    Enemy,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Zone {
    Any,
    Bf,
    Base,
    Here,
    NotHere,
    SameAsT0,
    BfOfIt,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Unit,
    Gear,
    UnitOrGear,
    Spell,
    Equipment,
    SpellOrAbility,
}

/// Which objects an effect may choose or affect.
#[derive(Clone, Copy, Debug)]
pub struct F {
    pub kind: Kind,
    pub side: Side,
    pub zone: Zone,
    pub max_might: Option<i32>,
    pub min_might: Option<i32>,
    pub other: bool,
    pub tag: Option<&'static str>,
    pub ready: Option<bool>,
    pub token: Option<bool>,
    pub cost_max: Option<i32>,
    pub power_max: Option<i32>,
    pub damaged: bool,
    pub stunned: Option<bool>,
    pub custom: Option<CustomF>,
    /// Harmful choice with no side restriction: the AI picks an enemy.
    pub harm: bool,
}
pub const fn f(kind: Kind) -> F {
    F {
        kind,
        side: Side::Any,
        zone: Zone::Any,
        max_might: None,
        min_might: None,
        other: false,
        tag: None,
        ready: None,
        token: None,
        cost_max: None,
        power_max: None,
        damaged: false,
        stunned: None,
        custom: None,
        harm: false,
    }
}
pub const fn unit() -> F {
    f(Kind::Unit)
}
pub const fn gear() -> F {
    f(Kind::Gear)
}
pub const fn unit_or_gear() -> F {
    f(Kind::UnitOrGear)
}
pub const fn spell() -> F {
    f(Kind::Spell)
}
pub const fn spell_or_ability() -> F {
    f(Kind::SpellOrAbility)
}
pub const fn equipment() -> F {
    f(Kind::Equipment)
}
impl F {
    pub const fn friendly(mut self) -> F {
        self.side = Side::Friendly;
        self
    }
    pub const fn enemy(mut self) -> F {
        self.side = Side::Enemy;
        self
    }
    pub const fn at_bf(mut self) -> F {
        self.zone = Zone::Bf;
        self
    }
    pub const fn in_base(mut self) -> F {
        self.zone = Zone::Base;
        self
    }
    pub const fn here(mut self) -> F {
        self.zone = Zone::Here;
        self
    }
    pub const fn not_here(mut self) -> F {
        self.zone = Zone::NotHere;
        self
    }
    pub const fn same_as_t0(mut self) -> F {
        self.zone = Zone::SameAsT0;
        self
    }
    pub const fn at_its_bf(mut self) -> F {
        self.zone = Zone::BfOfIt;
        self
    }
    pub const fn max(mut self, m: i32) -> F {
        self.max_might = Some(m);
        self
    }
    pub const fn min(mut self, m: i32) -> F {
        self.min_might = Some(m);
        self
    }
    pub const fn other(mut self) -> F {
        self.other = true;
        self
    }
    pub const fn tag(mut self, t: &'static str) -> F {
        self.tag = Some(t);
        self
    }
    pub const fn ready(mut self) -> F {
        self.ready = Some(true);
        self
    }
    pub const fn exhausted(mut self) -> F {
        self.ready = Some(false);
        self
    }
    pub const fn token(mut self) -> F {
        self.token = Some(true);
        self
    }
    pub const fn nontoken(mut self) -> F {
        self.token = Some(false);
        self
    }
    pub const fn cost_max(mut self, n: i32) -> F {
        self.cost_max = Some(n);
        self
    }
    pub const fn power_max(mut self, n: i32) -> F {
        self.power_max = Some(n);
        self
    }
    pub const fn damaged(mut self) -> F {
        self.damaged = true;
        self
    }
    pub const fn stunned(mut self) -> F {
        self.stunned = Some(true);
        self
    }
    pub const fn when(mut self, c: CustomF) -> F {
        self.custom = Some(c);
        self
    }
    pub const fn harm(mut self) -> F {
        self.harm = true;
        self
    }
}

// ---------------------------------------------------------------------------- references
/// Which player.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum P {
    You,
    Opp,
    Each,
    CtrlOfIt,
    CtrlOfT0,
}

/// Which objects. Resolved by the interpreter to a list of uids.
#[derive(Clone, Copy, Debug)]
pub enum O {
    /// The source: the unit, gear or legend whose ability this is.
    Me,
    /// A target chosen when the card was played (slot n of the script's `targets`).
    T(u8),
    /// The event subject: the unit that moved, died, was played, the spell to counter...
    It,
    /// The unit this gear is attached to.
    Holder,
    /// Every object matching the filter.
    Each(F),
    /// Choose one matching object on resolution (must if any exist).
    Pick(F),
    /// Choose up to one on resolution.
    MayPick(F),
    /// The object(s) the previous Pick/MayPick chose.
    Prev,
}

#[derive(Clone, Copy, Debug)]
pub enum N {
    C(i32),
    /// The might of the first object.
    Might(O),
    /// How many objects match.
    Count(F),
    Hand(P),
    Trash(P),
    Xp,
    /// A value fixed earlier in the effect (set by `Eff::SetX`) or by the trigger (e.g. damage dealt).
    X,
    Custom(CustomN),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dur {
    Turn,
    Perm,
}

/// Where to put a unit or token.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum To {
    Base,
    Here,
    ChooseBf,
    ChooseLoc,
    BfOfT0,
    OwnBase,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tok {
    Recruit,
    Sprite,
    Mech,
    SandSoldier,
    Tentacle,
    Bird,
    ShadowClone,
    Gold,
    Bomb,
}

/// A keyword that can be given or checked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum K {
    Assault(i32),
    Shield(i32),
    Tank,
    Ganking,
    Deflect(i32),
    Backline,
    Hunt(i32),
    Temporary,
    Ambush,
    CantBeChosen,
    Disarm(i32),
}

#[derive(Clone, Copy, Debug)]
pub enum Cond {
    Legion,
    Level(i32),
    Empowered,
    ShowedOff,
    Paid,
    Repeat,
    Discarded,
    MyTurn,
    NotMyTurn,
    /// The source is at a battlefield.
    AtBf,
    FromHidden,
    FromHand,
    Mighty,
    Exists(F),
    Not(&'static Cond),
    Custom(CustomCond),
}

/// Effects. The interpreter runs them with a `Ctx` that knows the source, controller, chosen targets
/// and the triggering event.
#[derive(Clone, Debug)]
pub enum Eff {
    Nop,
    Seq(Vec<Eff>),
    May(&'static str, Box<Eff>),
    If(Cond, Box<Eff>),
    IfElse(Cond, Box<Eff>, Box<Eff>),
    /// Choose one mode.
    Choose(Vec<(&'static str, Eff)>),
    /// Choose one you haven't chosen this turn (for this source).
    ChooseFresh(Vec<(&'static str, Eff)>),
    /// Choose N different modes.
    ChooseN(usize, Vec<(&'static str, Eff)>),
    /// Run for each object matched (sets `It` to each).
    ForEach(O, Box<Eff>),
    Draw(P, N),
    Discard(P, N),
    Channel(N, bool),
    ReadyRunes(N),
    AddEnergy(N),
    AddPower(N),
    Dmg(O, N),
    Kill(O),
    Bounce(O),
    Stun(O),
    Ready(O),
    Exhaust(O),
    Buff(O),
    Might(O, N, Dur),
    MinusMight(O, N),
    Heal(O),
    Move(O, To),
    Recall(O),
    Token(Tok, N, To, bool),
    Counter(O),
    Xp(N),
    SpendXp(N),
    Predict(N),
    Burn(P, N),
    Score(N),
    Give(O, K, Dur),
    Temporary(O),
    Control(O),
    Banish(O),
    Empower(O),
    Detach(O),
    Attach(O),
    /// Return a card from your trash matching the filter test to your hand.
    TrashToHand(fn(&crate::cards::CardDef) -> bool, &'static str),
    SetX(N),
    Log(&'static str),
    Custom(CustomEff),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum When {
    // ---- about the source itself
    /// When you play me (unit/gear) or I'm played.
    Play,
    PlayToBf,
    PlayFromHidden,
    Attack,
    Defend,
    Conquer,
    Hold,
    Move,
    MoveToBf,
    Die,
    Discarded,
    Exhausted,
    Empowered,
    Killed,
    AttachedTo,
    WinCombat,
    Chosen,
    Readied,
    // ---- about the source's controller
    YouConquer,
    YouHold,
    YouPlayAny,
    YouPlaySpell,
    YouPlayUnit,
    YouPlayHidden,
    YouPlayOnOppTurn,
    YouDiscard,
    YouChannel,
    YouDraw,
    Begin,
    EndTurn,
    YouHide,
    YouWinCombat,
    YouChooseFriendly,
    YouPlayNotFromHand,
    MainStart,
    /// A unit you control becomes Mighty / you draw your second card this turn / an opponent scores.
    YouUnitMighty,
    YouDrawSecond,
    OppScores,
    YouUseGearAbility,
    /// You empowered something / banished a card you own / recycled runes / spent a buff / moved an enemy unit
    /// with an effect / used an activated ability (`x` = its Energy cost) / exhausted 3+ units at once.
    YouEmpower,
    YouBanish,
    YouRecycleRune,
    YouSpendBuff,
    YouMoveEnemy,
    YouUseAbility,
    YouExhaustThree,
    YouRecycleCard,
    /// An opponent played a gear.
    OppPlaysGear,
    /// A friendly gear died (`it` = the gear, `bf` = where it was, `x` = its card id).
    FriendlyGearDies,
    /// You stunned an enemy unit / buffed or readied a friendly unit (`it` = that unit).
    YouStunEnemy,
    YouBuff,
    YouReadyUnit,
    YouKillWithSpell,
    // ---- about other objects
    FriendlyDies,
    EnemyDies,
    OtherFriendlyExhausted,
    OppPlaysUnit,
    OppPlaysSpell,
    FriendlyAttacks,
    FriendlyMoves,
    FriendlyDefends,
    EnemyAttacks,
    EnemyMoves,
    // ---- battlefield abilities ("here")
    ConquerHere,
    HoldHere,
    DefendHere,
    AttackHere,
    PlayHere,
    HideHere,
    ScoreHere,
    /// A combat I was in has ended (`x` = 1 if I was dealt damage in it).
    CombatEnds,
    /// A unit here was returned to its owner's hand / a player chose a friendly unit here with a spell.
    BouncedHere,
    ChosenHere,
    /// A showdown begins at this battlefield, or at the source unit's battlefield.
    ShowdownHere,
    /// A unit moves away from this battlefield (`it` = the unit).
    MoveFromHere,
}

#[derive(Clone, Debug)]
pub struct Trig {
    pub on: When,
    pub eff: Eff,
    pub once_turn: bool,
    pub cond: Option<Cond>,
    pub label: &'static str,
}

/// The cost of an activated ability.
#[derive(Clone, Copy, Debug, Default)]
pub struct ACost {
    pub energy: i32,
    pub power: i32,
    pub any_power: i32,
    pub exhaust: bool,
    pub kill_self: bool,
    pub recycle_trash: usize,
    pub exhaust_friendly: bool,
    pub xp: i32,
}

#[derive(Clone, Debug)]
pub struct Act {
    pub label: &'static str,
    pub cost: ACost,
    pub eff: Eff,
    pub timing: crate::cards::Timing,
    pub once_turn: bool,
    pub targets: Vec<Tg>,
    pub cond: Option<Cond>,
    /// An Add ability: resolves at once, no chain.
    pub mana: bool,
}

/// Static abilities, checked whenever the game asks.
#[derive(Clone, Copy, Debug)]
pub enum Stat {
    /// I have +n Might while the condition holds.
    Might(i32, Cond),
    /// I have the keyword while the condition holds.
    Grant(K, Cond),
    /// Objects matching F (from my point of view) get +n Might.
    Aura(F, i32),
    /// Objects matching F get the keyword.
    AuraKw(F, K),
    /// Battlefield: units here get +n Might.
    Here(i32),
    /// Friendly units matching F enter ready.
    EnterReady(F),
    /// My Energy cost is reduced by N (min 0).
    CostLess(N),
    /// Spells you play cost n less Energy (min 1) while the condition holds.
    SpellsCostLess(i32, Cond),
    /// Custom might modifier on a unit: (game, unit, source) -> bonus.
    MightFn(fn(&Game, u32, u32) -> i32),
    /// I can be played to an open battlefield (no units there, not controlled by an opponent).
    PlayToOpenBf,
    /// I enter ready.
    EnterReadySelf,
    /// I don't deal combat damage.
    NoCombatDamage,
    /// Opponents can't choose me with spells and abilities.
    Untargetable,
    /// Other units get this bonus: (game, unit, source) -> Might.
    AuraFn(fn(&Game, u32, u32) -> i32),
    /// Battlefield: units can't be played here.
    NoPlayHere,
    /// Battlefield: spells that choose friendly units here cost 1 Power less.
    SpellsHereCheaper,
    /// Opponents can't choose me unless the condition (checked on me) holds.
    UntargetableUnless(Cond),
    /// I don't deal combat damage unless the condition holds.
    NoCombatDamageUnless(Cond),
    /// Spells and abilities deal 1 bonus damage to units here (battlefields).
    BonusDamageHere,
    /// This spell is banished after it resolves (Time Warp).
    BanishSelf,
    /// This card's activated abilities belong to its controller's legend (Forge of the Fluft, Heartening Soul).
    LegendGetsActs,
    /// Every player's legend may use this battlefield's abilities (Black Market).
    AllLegendsGetActs,
    /// Units at this battlefield may use its abilities (Gardens of Becoming).
    UnitsHereGetActs,
    /// More places this unit can be played: (player, card).
    ExtraPlayLocs(fn(&Game, usize, crate::cards::Cid) -> Vec<crate::game::Dest>),
    /// More places your units can be played (from a card on the board): (this object, player, card).
    FriendlyPlayLocs(fn(&Game, u32, usize, crate::cards::Cid) -> Vec<crate::game::Dest>),
    /// This unit can only be played to places that pass the test.
    OnlyPlayTo(fn(&Game, usize, crate::game::Dest) -> bool),
    /// Opponents can only play units to their base while this holds (Mageseeker Warden).
    OppUnitsToBase(Cond),
    /// This card can be played from your trash for this cost: (player, card uid).
    TrashPlay(fn(&Game, usize, u32) -> Option<crate::game::Cost>),
    /// This card's triggered abilities also work while it's in its owner's trash.
    InTrash,
    /// This spell can't be countered.
    Uncounterable,
    /// This card can only be played when the test passes: (player).
    PlayIf(fn(&Game, usize) -> bool),
    /// Changes what other cards cost (from a card on the board): (this object, payer, card being paid for, cost).
    CostMod(fn(&Game, u32, usize, crate::cards::Cid, &mut crate::game::Cost)),
    /// Changes this card's own cost: (payer, cost).
    SelfCost(fn(&Game, usize, &mut crate::game::Cost)),
    /// Changes the cost of activated abilities (from a card on the board): (this object, payer, ability source, ability index, cost).
    AbilityCostMod(fn(&Game, u32, usize, u32, usize, &mut crate::game::Cost)),
}

/// A choice made when the card is played (or the ability activated).
#[derive(Clone, Copy, Debug)]
/// `free_hidden`: the card's own restriction keeps this target away from the battlefield a hidden card
/// was played from ("at a different location"), so it's chosen freely then (811.1.d.2).
pub struct Tg {
    pub f: F,
    pub prompt: &'static str,
    pub harm: bool,
    pub optional: bool,
    pub free_hidden: bool,
}
pub const fn tg(f: F, prompt: &'static str, harm: bool) -> Tg {
    Tg { f, prompt, harm, optional: false, free_hidden: false }
}

/// Optional extra costs and play options.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlayMods {
    /// Optional "discard N as an additional cost" (sets `Cond::Paid`).
    pub discard_extra: i32,
    /// Required "kill a friendly unit as an additional cost".
    pub kill_friendly: bool,
    /// Required "exhaust a friendly unit as an additional cost".
    pub exhaust_friendly: bool,
    /// Optional extra energy/power (sets `Cond::Paid`), e.g. "you may pay [C] as an additional cost".
    pub extra_energy: i32,
    pub extra_power: i32,
    /// Energy reduction when the extra cost is paid (Brazen Buccaneer).
    pub paid_discount: i32,
    /// Optional Show Off, with what qualifies.
    pub show_off: bool,
    /// Optional "spend a buff" additional cost that makes the card free (Call to Glory).
    pub spend_buff_free: bool,
    pub show_off_q: Option<fn(&crate::cards::CardDef) -> bool>,
    /// Any other optional additional cost (sets `Cond::Paid`).
    pub extra: Option<ExtraCost>,
    /// Which friendly units the kill/exhaust additional cost may use.
    pub sac_ok: Option<fn(&Game, u32) -> bool>,
}

/// An optional additional cost with its own choices.
#[derive(Clone, Copy, Debug)]
pub struct ExtraCost {
    pub label: &'static str,
    /// Can it be paid at all?
    pub avail: fn(&Game, usize, crate::cards::Cid) -> bool,
    /// The cheapest the card can get with it (for "can I afford this?").
    pub best: fn(&Game, usize, crate::cards::Cid, &mut crate::game::Cost),
    /// Make the choices and pay the non-rune part; returns the change to the rune cost (energy, power), negative = cheaper.
    pub pay: fn(&mut Game, usize, crate::cards::Cid) -> R<(i32, i32)>,
    /// The card can't be played without it.
    pub required: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AiKind {
    #[default]
    None,
    Dmg(i32),
    Kill,
    Bounce,
    Debuff(i32),
    Pump(i32),
    PumpAll,
    Draw,
    Token,
    Flee,
    Stun,
    Counter,
}

#[derive(Clone, Debug, Default)]
pub struct Script {
    pub targets: Vec<Tg>,
    pub spell: Option<Eff>,
    pub trigs: Vec<Trig>,
    pub acts: Vec<Act>,
    pub stats: Vec<Stat>,
    pub play: PlayMods,
    pub ai: AiKind,
    /// The card has rules the engine treats as no-ops (logged in RULINGS.md).
    pub partial: Option<&'static str>,
}

// ---------------------------------------------------------------------------- builders
pub fn sc() -> Script {
    Script::default()
}
impl Script {
    pub fn target(mut self, t: Tg) -> Self {
        self.targets.push(t);
        self
    }
    pub fn spell(mut self, e: Eff) -> Self {
        self.spell = Some(e);
        self
    }
    pub fn on(mut self, w: When, e: Eff) -> Self {
        self.trigs.push(Trig { on: w, eff: e, once_turn: false, cond: None, label: "" });
        self
    }
    pub fn on_if(mut self, w: When, c: Cond, e: Eff) -> Self {
        self.trigs.push(Trig { on: w, eff: e, once_turn: false, cond: Some(c), label: "" });
        self
    }
    pub fn once(mut self, w: When, e: Eff) -> Self {
        self.trigs.push(Trig { on: w, eff: e, once_turn: true, cond: None, label: "" });
        self
    }
    pub fn act(mut self, label: &'static str, cost: ACost, e: Eff) -> Self {
        self.acts.push(Act {
            label,
            cost,
            eff: e,
            timing: crate::cards::Timing::Normal,
            once_turn: false,
            targets: vec![],
            cond: None,
            mana: false,
        });
        self
    }
    pub fn act_full(mut self, a: Act) -> Self {
        self.acts.push(a);
        self
    }
    /// Add a fully built trigger (`trig(..).once().cond(..)`).
    pub fn tr(mut self, t: Trig) -> Self {
        self.trigs.push(t);
        self
    }
    pub fn stat(mut self, s: Stat) -> Self {
        self.stats.push(s);
        self
    }
    pub fn mods(mut self, m: PlayMods) -> Self {
        self.play = m;
        self
    }
    pub fn ai(mut self, a: AiKind) -> Self {
        self.ai = a;
        self
    }
    pub fn partial(mut self, why: &'static str) -> Self {
        self.partial = Some(why);
        self
    }
}
pub fn act(label: &'static str, cost: ACost, e: Eff) -> Act {
    Act {
        label,
        cost,
        eff: e,
        timing: crate::cards::Timing::Normal,
        once_turn: false,
        targets: vec![],
        cond: None,
        mana: false,
    }
}
impl Act {
    pub fn reaction(mut self) -> Self {
        self.timing = crate::cards::Timing::Reaction;
        self
    }
    pub fn action(mut self) -> Self {
        self.timing = crate::cards::Timing::Action;
        self
    }
    pub fn once(mut self) -> Self {
        self.once_turn = true;
        self
    }
    pub fn target(mut self, t: Tg) -> Self {
        self.targets.push(t);
        self
    }
    pub fn when(mut self, c: Cond) -> Self {
        self.cond = Some(c);
        self
    }
    pub fn mana(mut self) -> Self {
        self.mana = true;
        self.timing = crate::cards::Timing::Reaction;
        self
    }
}
pub const fn cost() -> ACost {
    ACost {
        energy: 0,
        power: 0,
        any_power: 0,
        exhaust: false,
        kill_self: false,
        recycle_trash: 0,
        exhaust_friendly: false,
        xp: 0,
    }
}
impl ACost {
    pub const fn e(mut self, n: i32) -> Self {
        self.energy = n;
        self
    }
    pub const fn p(mut self, n: i32) -> Self {
        self.power = n;
        self
    }
    pub const fn a(mut self, n: i32) -> Self {
        self.any_power = n;
        self
    }
    pub const fn t(mut self) -> Self {
        self.exhaust = true;
        self
    }
    pub const fn kill(mut self) -> Self {
        self.kill_self = true;
        self
    }
    pub const fn recycle(mut self, n: usize) -> Self {
        self.recycle_trash = n;
        self
    }
    pub const fn exf(mut self) -> Self {
        self.exhaust_friendly = true;
        self
    }
    pub const fn xp(mut self, n: i32) -> Self {
        self.xp = n;
        self
    }
}

// short effect constructors
pub fn seq(v: Vec<Eff>) -> Eff {
    Eff::Seq(v)
}
pub fn may(p: &'static str, e: Eff) -> Eff {
    Eff::May(p, Box::new(e))
}
pub fn iff(c: Cond, e: Eff) -> Eff {
    Eff::If(c, Box::new(e))
}
pub fn ifelse(c: Cond, a: Eff, b: Eff) -> Eff {
    Eff::IfElse(c, Box::new(a), Box::new(b))
}
pub fn each(o: O, e: Eff) -> Eff {
    Eff::ForEach(o, Box::new(e))
}
pub fn draw(n: i32) -> Eff {
    Eff::Draw(P::You, N::C(n))
}
pub fn discard(n: i32) -> Eff {
    Eff::Discard(P::You, N::C(n))
}
pub fn dmg(o: O, n: i32) -> Eff {
    Eff::Dmg(o, N::C(n))
}
pub fn might(o: O, n: i32) -> Eff {
    Eff::Might(o, N::C(n), Dur::Turn)
}
pub fn minus(o: O, n: i32) -> Eff {
    Eff::MinusMight(o, N::C(n))
}
pub fn token(t: Tok, n: i32, to: To) -> Eff {
    Eff::Token(t, N::C(n), to, false)
}
pub fn custom(f: CustomEff) -> Eff {
    Eff::Custom(f)
}
pub fn trig(on: When, eff: Eff) -> Trig {
    Trig { on, eff, once_turn: false, cond: None, label: "" }
}
impl Trig {
    pub fn once(mut self) -> Self {
        self.once_turn = true;
        self
    }
    pub fn cond(mut self, c: Cond) -> Self {
        self.cond = Some(c);
        self
    }
    pub fn label(mut self, l: &'static str) -> Self {
        self.label = l;
        self
    }
}
