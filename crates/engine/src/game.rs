//! Riftbound rules engine. Rule numbers in comments refer to the Core Rules (updated Oct 9, 2026).
//!
//! Choices: engine code is straight-line and calls `self.ask(req)?`. When an answer isn't known yet the
//! call returns `Stop::Need`, the action is abandoned, and the game stores a `Pending` holding the
//! pre-action snapshot plus the answers so far. Answering replays the action from the snapshot with one
//! more answer. The RNG lives in the state, so replays are deterministic.
//!
//! Cards behave through their scripts (`script.rs`, `scripts/`); `effects.rs` holds the event
//! dispatch, static abilities and the effect interpreter.

use crate::cards::*;
use crate::script::{self, Kind, When, K};

pub const VICTORY: i32 = 8;
impl Game {
    /// Points needed to win: 8, 11 in 2v2 (Aspirant's Climb adds 1).
    pub fn victory(&self) -> i32 {
        self.mode.victory() + self.bfs.iter().filter(|b| def(b.id).name == "Aspirant's Climb").count() as i32
    }
}

/// How many play and how they're grouped (Core Rules 484-491).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash, serde::Serialize, serde::Deserialize)]
pub enum Mode {
    /// 1v1 (487): two battlefields, 8 points.
    #[default]
    Duel,
    /// Skirmish (489): three-player free-for-all, one battlefield each, 8 points.
    Ffa3,
    /// War (490): four-player free-for-all; the first player's battlefields sit out; 8 points.
    Ffa4,
    /// Magma Chamber (491): two teams of two sharing points; seats alternate teams; 11 points.
    Duo,
}
impl Mode {
    pub const MULTI: [Mode; 3] = [Mode::Ffa3, Mode::Ffa4, Mode::Duo];
    pub fn players(self) -> usize {
        match self {
            Mode::Duel => 2,
            Mode::Ffa3 => 3,
            Mode::Ffa4 | Mode::Duo => 4,
        }
    }
    pub fn victory(self) -> i32 {
        if self == Mode::Duo {
            11
        } else {
            VICTORY
        }
    }
    pub fn multi(self) -> bool {
        self != Mode::Duel
    }
    /// Seats alternate teams in 2v2 (A, B, A, B in turn order); everyone is alone otherwise.
    pub fn team_of(self, seat: usize) -> usize {
        if self == Mode::Duo {
            seat % 2
        } else {
            seat
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Mode::Duel => "1v1",
            Mode::Ffa3 => "FFA 3",
            Mode::Ffa4 => "FFA 4",
            Mode::Duo => "2v2",
        }
    }
    /// What stops these decks from sitting at this table (seat, why): 2v2 teammates can't share a
    /// Champion Legend or a battlefield (491.8.h-i), and 2v2 has bans of its own.
    pub fn seat_issues(self, decks: &[DeckList]) -> Vec<(usize, String)> {
        let mut v = vec![];
        if decks.len() != self.players() {
            v.push((0, format!("{} needs {} players", self.name(), self.players())));
            return v;
        }
        if self == Mode::Duo {
            for (i, d) in decks.iter().enumerate() {
                for id in std::iter::once(d.legend).chain(d.main.iter().map(|x| x.0)).chain(d.bfs.iter().copied()) {
                    if crate::bans::banned_2v2(def(id).name) {
                        v.push((i, format!("{} is banned in 2v2", def(id).name)));
                    }
                }
            }
            for i in 0..2 {
                let (a, b) = (&decks[i], &decks[i + 2]);
                if a.legend == b.legend {
                    v.push((i + 2, format!("Teammates can't both play {}", def(a.legend).name)));
                }
                for bf in &b.bfs {
                    if a.bfs.contains(bf) {
                        v.push((i + 2, format!("Teammates can't both bring {}", def(*bf).name)));
                    }
                }
            }
        }
        v.sort();
        v.dedup();
        v
    }
    pub fn long(self) -> &'static str {
        match self {
            Mode::Duel => "1v1 Duel",
            Mode::Ffa3 => "Skirmish: 3-player free-for-all",
            Mode::Ffa4 => "War: 4-player free-for-all",
            Mode::Duo => "Magma Chamber: 2v2",
        }
    }
}

// ============================================================================ types
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Dest {
    Base,
    Bf(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Loc {
    Base(usize),
    Bf(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Att,
    Def,
}

#[derive(Clone, Debug)]
pub struct Card {
    pub uid: u32,
    pub id: Cid,
}

#[derive(Clone, Debug)]
pub struct Unit {
    pub uid: u32,
    pub id: Cid,
    pub owner: usize,
    pub ctrl: usize,
    pub exhausted: bool,
    pub damage: i32,
    pub buff: bool,
    pub temp: i32,
    pub minus: i32,
    pub stunned: bool,
    pub temporary: bool,
    pub moves: u32,
    /// A Reflection token that became a copy: still a token.
    pub copy: bool,
    /// Times empowered (Kayle can be empowered up to three times).
    pub emp_n: u8,
    /// Its own card while it's a copy of something else (Shady Spectacles).
    pub orig_id: Option<Cid>,
    /// Keywords given by effects: (keyword, permanent?). Turn-long ones expire at end of turn.
    pub kws: Vec<(K, bool)>,
    pub empowered: bool,
    /// "Swap Mights" and similar: base Might set for this turn.
    pub set_might: Option<i32>,
    /// Can't move this turn.
    pub no_move: bool,
    /// Permanent Might changes from effects.
    pub perm: i32,
}
impl Unit {
    /// A token, by what it really is: a token copying a card stays a token, and a card copying a
    /// token stays a card (it goes to the trash as itself; see LeBlanc in docs/RULINGS.md).
    pub fn is_token(&self) -> bool {
        self.copy || crate::cards::def(self.orig_id.unwrap_or(self.id)).token
    }
    /// A fresh unit owned and controlled by `pi`, exhausted.
    pub fn new(uid: u32, id: Cid, pi: usize) -> Unit {
        Unit {
            uid,
            id,
            owner: pi,
            ctrl: pi,
            exhausted: true,
            damage: 0,
            buff: false,
            temp: 0,
            minus: 0,
            stunned: false,
            temporary: false,
            moves: 0,
            copy: false,
            emp_n: 0,
            orig_id: None,
            kws: vec![],
            empowered: false,
            set_might: None,
            no_move: false,
            perm: 0,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Gear {
    pub uid: u32,
    pub id: Cid,
    pub owner: usize,
    pub ctrl: usize,
    pub exhausted: bool,
    pub temporary: bool,
    /// Equipment: the unit it's attached to.
    pub attached: Option<u32>,
    /// Deployed at a battlefield (Deploy, Bomb tokens).
    pub at: Option<usize>,
    pub empowered: bool,
}
#[derive(Clone, Debug)]
pub struct Rune {
    pub uid: u32,
    pub dom: Dom,
    pub exhausted: bool,
}
#[derive(Clone, Debug)]
pub struct LegendObj {
    pub uid: u32,
    pub id: Cid,
    pub exhausted: bool,
    pub ctrl: usize,
    pub empowered: bool,
}
#[derive(Clone, Debug)]
pub struct Facedown {
    pub card: Card,
    pub owner: usize,
    pub turn: u32,
}

#[derive(Clone, Debug)]
pub struct Player {
    /// A person, not the AI: gets asked every choice (the AI shortcuts some). Starts true for "You".
    pub human: bool,
    pub idx: usize,
    pub name: String,
    pub deck_name: String,
    pub legend: LegendObj,
    pub champion: Option<Card>,
    /// The Chosen Champion's card (Hallowed Tomb).
    pub champion_id: Cid,
    pub deck: Vec<Card>,
    pub hand: Vec<Card>,
    pub trash: Vec<Card>,
    pub rune_deck: Vec<Rune>,
    pub runes: Vec<Rune>,
    pub base: Vec<Unit>,
    pub gear: Vec<Gear>,
    pub points: i32,
    pub discarded: u32,
    pub played: u32,
    pub deaths: u32,
    pub turns: u32,
    pub xp: i32,
    /// Resources added this turn (Add) and not yet spent: Energy, and Power of any domain.
    pub pool_e: i32,
    pub pool_p: i32,
    /// Power of one domain in the pool ([Add] [C] from a Seal): pays that domain's [C] or any [A].
    pub pool_dom: Vec<Dom>,
    /// Once-per-turn abilities already used: (source uid, ability key).
    pub once: Vec<(u32, u32)>,
    pub banished: Vec<Card>,
    /// Cards played from face down this turn.
    pub hidden_played: u32,
    /// Next card you play this turn costs this much less Energy (Astral Heron and friends).
    pub next_less: i32,
    /// Units you play this turn enter ready (Sun Disc and friends).
    pub next_unit_ready: bool,
    /// Units and gear played to a battlefield this turn.
    pub bf_plays: u32,
    /// Objects to disempower at end of turn.
    pub disempower: Vec<u32>,
    /// Trash cards given Flow this turn (Flow cost = their own cost).
    pub flow_grant: Vec<u32>,
    /// The next unit you play this turn has Accelerate.
    pub next_accel: bool,
    /// Units that give XP if they win a combat this turn: (unit, XP).
    pub win_xp: Vec<(u32, i32)>,
    /// Played an Equipment this turn (Azir, Emperor of the Sands).
    pub equip_played: bool,
    /// Extra turns to take after this one (Time Warp).
    pub extra_turns: u32,
    /// Spells/unit abilities this turn that chose enemy units or gear (Ezreal, Prodigal Explorer).
    pub enemy_chosen: u32,
    /// Imperial Decree is active this turn.
    pub decree: bool,
    /// Units that give this player a Gold token if they die this turn (Deadly Flourish).
    pub death_gold: Vec<u32>,
    /// Units saved the next time they would die this turn (Tactical Retreat).
    pub retreat: Vec<u32>,
    /// Units you play this turn enter ready (Confront).
    pub units_ready: bool,
    /// Spell and ability damage is prevented this turn (Unyielding Spirit).
    pub prevent_dmg: bool,
    /// Can't play cards this turn (Brynhir Thundersong).
    pub locked: bool,
    /// Bonus damage for the next damage effect (Ravenborn Tome).
    pub next_bonus: i32,
    /// Units this player has played into an opponent's... (unused)
    pub guillotine: Vec<u32>,
    /// Units played this turn get buffed (Rally the Troops).
    pub rally: bool,
    /// Units whose next damage this turn is prevented (Counter Strike).
    pub ward: Vec<(u32, i32)>,
    /// Units this player controls only until end of turn (Hostile Takeover).
    pub borrowed: Vec<u32>,
    /// Energy paid for the last spell played, and whether any spell this turn cost 4+.
    pub last_spell_energy: i32,
    pub spent4: bool,
    /// Gained XP this turn (Wily Newtfish).
    pub xp_gained: bool,
    /// Energy/Power that can only be spent on some things: (what, energy, power).
    pub pool_r: Vec<(Spend, i32, i32)>,
    /// Points scored by holding this turn (Needlessly Large Yordle).
    pub hold_points: i32,
    /// Your non-token units cost this much more this turn (Vaults of Helia).
    pub unit_tax: i32,
    /// The next unit you play can go to any battlefield and is buffed (Last Caress).
    pub caress: bool,
    /// Effects waiting for this player's next Main Phase: (source, tag, battlefield).
    pub next_main: Vec<(u32, i32, usize)>,
    pub gear_deaths: i32,
    pub drawn: i32,
    /// Trash cards that may be played this turn (Death from Below, Forbidden Technique, ...).
    pub trash_ok: Vec<u32>,
    pub spells_played: i32,
    /// Units that channel this player a rune if they die this turn (Siphoning Strike).
    pub death_channel: Vec<u32>,
    /// Energy cost of the gear returned for Spirit of the Forge.
    pub forge_e: i32,
    /// Hiding is free this turn (Guerilla Warfare).
    pub free_hide: bool,
    /// Hunters' Circle: this player's first unit or gear played there this turn has had its discount.
    pub circle_used: bool,
    /// Astral Heron: the next card costs this much less Power ([A]).
    pub next_less_a: i32,
    /// Units re-empowered at end of turn (Sanction).
    pub reempower: Vec<u32>,
    /// Extra legends (Neeko).
    pub extra_legends: Vec<LegendObj>,
    /// Banished cards that may be played (Akali, Brash; Runeblade Anvil).
    pub from_banish: Vec<u32>,
    /// Draw for the next N units played this turn (Fanfare).
    pub fanfare: i32,
    /// The next unit played costs [2][A] less and dies at end of turn (Ekko's legend).
    pub ekko: bool,
    pub doomed: Vec<u32>,
    /// Bombs to play at end of turn (Hexplosive Minefield).
    pub end_bombs: i32,
    /// Your next spell this turn costs 2 less (Seraphine's legend).
    pub next_spell_less: i32,
    /// Card types played this turn (Swain): 1 unit, 2 gear, 4 spell (non-token).
    pub played_kinds: u8,
    /// Power spent this turn (Sivir, Mercenary).
    pub power_spent: i32,
    /// Units that are banished instead of dying this turn (Smite).
    pub banish_on_death: Vec<u32>,
    /// Cards Ashe banished: returned to this player's hand when they hold.
    pub ashe_return: Vec<Card>,
    /// Units saved by Unlicensed Armory if 1 Power is paid.
    pub armory: Vec<u32>,
    /// The next unit you play is ready and buffed (Nami).
    pub next_buff: bool,
    /// Endless Riches is in play for this player.
    pub endless: bool,
    pub burned: Vec<u32>,
    /// Your next spell this turn has Repeat equal to its cost (Temporal Portal, The Academy).
    pub repeat_next: bool,
    /// A card chosen while paying an additional cost (Undying Loyalty) and an amount paid (Chronobreak).
    pub chosen_card: Option<u32>,
    pub chosen_n: i32,
}

/// How a unit was when it died (for "when a stunned/buffed/Mighty unit dies" effects).
#[derive(Clone, Copy, Debug)]
pub struct Dead {
    pub id: Cid,
    pub ctrl: usize,
    pub bf: Option<usize>,
    pub stunned: bool,
    pub buff: bool,
    pub mighty: bool,
    pub empowered: bool,
    pub might: i32,
    pub by_spell: Option<usize>,
    pub beginning: bool,
    pub token: bool,
}

/// What a restricted resource can pay for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spend {
    Spells,
    Gear,
    Units,
    UnitsGear,
    GearAbilities,
    GearAll,
    UnitStuff,
    Showdown,
}
impl Spend {
    /// Can this pool pay for `what`?
    pub fn allows(self, what: Spend, showdown: bool) -> bool {
        match self {
            Spend::Showdown => showdown,
            Spend::UnitsGear => matches!(what, Spend::Units | Spend::Gear),
            Spend::GearAll => matches!(what, Spend::Gear | Spend::GearAbilities),
            Spend::UnitStuff => matches!(what, Spend::Units | Spend::UnitStuff),
            x => x == what,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Battlefield {
    pub uid: u32,
    pub id: Cid,
    pub ctrl: Option<usize>,
    pub contested: Option<usize>,
    pub units: Vec<Unit>,
    pub facedown: Option<Facedown>,
    pub facedown2: Option<Facedown>,
}

/// A triggered ability waiting on (or placed on) the chain. CR 383.
#[derive(Clone, Debug)]
pub enum Trig {
    /// A card's scripted trigger `idx` on object `src` (id `id`), with the event's subject and place.
    Ab {
        src: u32,
        id: Cid,
        idx: usize,
        it: Option<u32>,
        bf: Option<usize>,
        x: i32,
    },
    /// Temporary: kill at start of Beginning Phase.
    TempUnit(u32),
    TempGear(u32),
    /// Vision: predict.
    Vision,
    /// Hunt: gain XP.
    Hunt(i32),
    /// Ready runes at end of turn (Targon's Peak).
    EndReady(i32),
}

#[derive(Clone, Debug, Default)]
pub struct PlayCtx {
    pub targets: Vec<u32>,
    pub src_bf: Option<usize>,
    /// Optional additional cost paid.
    pub paid: bool,
    /// Repeat cost paid.
    pub repeat: bool,
    pub showed: bool,
    pub legion: bool,
    pub from_hand: bool,
    /// Played from the trash with Flow (banish on resolution).
    pub flow: bool,
}

#[derive(Clone, Debug)]
pub enum ChainKind {
    Spell { card: Card, ctx: PlayCtx },
    Ability { src: u32, ab_src: Cid, idx: usize, targets: Vec<u32> },
    Trigger(Trig),
}

#[derive(Clone, Debug)]
pub struct ChainItem {
    pub id: u32,
    pub pi: usize,
    pub name: String,
    pub targets: Vec<u32>,
    pub kind: ChainKind,
}
impl ChainItem {
    pub fn is_trigger(&self) -> bool {
        matches!(self.kind, ChainKind::Trigger(_))
    }
}

#[derive(Clone, Debug)]
pub struct Showdown {
    pub bf: usize,
    pub combat: bool,
    pub att: usize,
    pub def: usize,
    pub focus: usize,
    pub passes: u32,
    pub plays: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Pre,
    Start,
    Scoring,
    Channel,
    Draw,
    Main,
    Ending,
    Expire,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Mulligan,
    Main,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Starter {
    Play,
    Trigger,
}

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub n: u64,
    pub text: String,
    pub pi: Option<usize>,
    pub turn: u32,
}

#[derive(Clone, Debug)]
pub enum FxKind {
    Enter(u32),
    Dmg(u32, i32),
    Die {
        uid: u32,
        name: &'static str,
        pi: usize,
    },
    Play {
        pi: usize,
        id: Cid,
    },
    /// a player scores a point, at a battlefield (conquered or held) or by a card's effect
    Score {
        pi: usize,
        bf: Option<usize>,
    },
    Turn(usize),
    Draw(usize),
    Hide(usize, usize),
    Move(usize),
    /// a combat starts at this battlefield; a player conquers one; a player channels runes
    Combat(usize),
    Conquer {
        pi: usize,
        bf: usize,
    },
    Channel(usize),
    /// an ability is used: `src` is the object that has it (a legend, a unit, a gear), `id` its card
    Activate {
        pi: usize,
        src: u32,
        id: Cid,
        targets: Vec<u32>,
    },
    /// a spell, an ability or a card's triggered ability starts resolving (it didn't fizzle). The
    /// damage, deaths and the rest it causes follow as their own effects. UI only: not hashed.
    Resolve {
        pi: usize,
        id: Cid,
        src: u32,
        targets: Vec<u32>,
        spell: bool,
    },
}
#[derive(Clone, Debug)]
pub struct Fx {
    pub seq: u64,
    pub kind: FxKind,
}

#[derive(Clone, Debug)]
pub struct AssignEntry {
    pub uid: u32,
    pub name: &'static str,
    pub might: i32,
    pub damage: i32,
    pub lethal: i32,
    pub tank: bool,
    pub backline: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PickAi {
    Best,
    Worst,
    None,
    Mine,
    Theirs,
}

/// A choice the engine needs from a player.
#[derive(Clone, Debug)]
pub enum Req {
    Discard {
        p: usize,
        n: usize,
        prompt: String,
    },
    YesNo {
        p: usize,
        prompt: String,
        card: Option<Cid>,
        ai: bool,
    },
    PickUnit {
        p: usize,
        options: Vec<u32>,
        optional: bool,
        prompt: String,
        ai: PickAi,
    },
    /// Choose a card (from any zone, or from cards being looked at). `cards[i]` is `options[i]`'s card.
    PickCard {
        p: usize,
        options: Vec<u32>,
        cards: Vec<Cid>,
        optional: bool,
        prompt: String,
    },
    PickLoc {
        p: usize,
        options: Vec<Dest>,
        prompt: String,
    },
    Assign {
        p: usize,
        total: i32,
        list: Vec<AssignEntry>,
        attacker: bool,
        bf: usize,
        prompt: String,
    },
    /// Pick one of several labelled options (modes).
    Mode {
        p: usize,
        options: Vec<String>,
        prompt: String,
    },
}
impl Req {
    pub fn prompt(&self) -> &str {
        match self {
            Req::Discard { prompt, .. }
            | Req::YesNo { prompt, .. }
            | Req::PickUnit { prompt, .. }
            | Req::PickCard { prompt, .. }
            | Req::PickLoc { prompt, .. }
            | Req::Assign { prompt, .. }
            | Req::Mode { prompt, .. } => prompt,
        }
    }
    pub fn player(&self) -> usize {
        match self {
            Req::Discard { p, .. }
            | Req::YesNo { p, .. }
            | Req::PickUnit { p, .. }
            | Req::PickCard { p, .. }
            | Req::PickLoc { p, .. }
            | Req::Assign { p, .. }
            | Req::Mode { p, .. } => *p,
        }
    }
}
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Ans {
    Cards(Vec<u32>),
    Bool(bool),
    Uid(Option<u32>),
    Loc(Dest),
    Assign(Vec<(u32, i32)>),
    Mode(usize),
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Action {
    Mulligan(Vec<u32>),
    /// Play a card. `discount` = pay the optional additional cost (discard `discard_uid`, or extra runes);
    /// `sac` = the friendly unit an additional cost kills or exhausts; `repeat` = pay Repeat.
    Play {
        uid: Option<u32>,
        from_hidden: Option<usize>,
        loc: Option<Dest>,
        targets: Vec<u32>,
        accelerate: bool,
        discount: bool,
        discard_uid: Option<u32>,
        sac: Option<u32>,
    },
    Hide {
        uid: u32,
        bf: usize,
    },
    Move {
        uids: Vec<u32>,
        dest: Dest,
    },
    Ability {
        payer: u32,
        src: u32,
        idx: usize,
        targets: Vec<u32>,
    },
    Pass,
    EndTurn,
    /// Concede (651): 1v1, the other player wins; 2v2, your team loses; free-for-all, you leave and play goes on.
    Concede,
}
impl Action {
    pub fn play(uid: u32) -> Action {
        Action::Play {
            uid: Some(uid),
            from_hidden: None,
            loc: None,
            targets: vec![],
            accelerate: false,
            discount: false,
            discard_uid: None,
            sac: None,
        }
    }
    pub fn play_hidden(bf: usize) -> Action {
        Action::Play {
            uid: None,
            from_hidden: Some(bf),
            loc: None,
            targets: vec![],
            accelerate: false,
            discount: false,
            discard_uid: None,
            sac: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Pending {
    pub snapshot: Box<Game>,
    pub player: usize,
    pub action: Action,
    pub answers: Vec<Ans>,
    pub req: Req,
}

#[derive(Debug)]
pub enum Stop {
    Need(Req),
    Win,
    Illegal(String),
}
pub type R<T> = Result<T, Stop>;
pub(crate) fn illegal<T>(m: impl Into<String>) -> R<T> {
    Err(Stop::Illegal(m.into()))
}

/// A cost in runes. `power` must come from `doms` (either domain); `rainbow` from any rune.
#[derive(Clone, Debug, Default)]
pub struct Cost {
    pub energy: i32,
    pub power: i32,
    pub dom: Option<Dom>,
    pub dom2: Option<Dom>,
    pub rainbow: i32,
}
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub exhaust: Vec<u32>,
    pub recycle: Vec<u32>,
    pub gold: Vec<u32>,
    pub pool_e: i32,
    pub pool_p: i32,
    pub pool_d: Vec<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct TgInfo {
    pub n: usize,
    pub min: usize,
    pub options: Vec<u32>,
    pub prompt: String,
}

#[derive(Clone, Debug, Default)]
pub struct PlayInfo {
    pub ok: bool,
    pub reason: String,
    pub locs: Option<Vec<Dest>>,
    pub sac: Option<Vec<u32>>,
    pub tg: Option<TgInfo>,
    pub cost: Option<Cost>,
    pub can_accel: bool,
    pub can_discount: bool,
    pub must_discount: bool,
    pub discard_opts: Vec<u32>,
    pub free: bool,
    /// Label for the optional additional cost (when it isn't a discard).
    pub extra_label: Option<String>,
}

/// Activated ability as shown to players.
#[derive(Clone, Debug)]
pub struct AbInfo {
    pub label: String,
    pub energy: i32,
    pub exhaust: bool,
    pub has_targets: bool,
    pub harm: bool,
    pub mana: bool,
    pub recycle: bool,
    /** XP it spends */
    pub xp: i32,
}
#[derive(Clone, Debug)]
pub struct AbEntry {
    pub payer: u32,
    pub src: u32,
    pub src_id: Cid,
    pub idx: usize,
    pub ab: AbInfo,
    pub borrowed: Option<&'static str>,
}

/// Built-in activated abilities come after a card's scripted ones.
pub const AB_EQUIP: usize = 900;
pub const AB_EMPOWER: usize = 901;
/// Abilities a card gives another object (Dominus: "[A][A]: Ready me") are numbered from here, so
/// they can't be mistaken for the object's own ability with the same number.
pub const AB_GRANTED: usize = 1000;

/// Everything an effect needs to know while it runs.
#[derive(Clone, Debug, Default)]
pub struct Ctx {
    pub pi: usize,
    /// The source object (unit, gear, legend, battlefield) or, for spells, the card.
    pub src: u32,
    pub id: Cid,
    pub targets: Vec<u32>,
    /// The event subject.
    pub it: Option<u32>,
    /// The event's battlefield (or the hidden battlefield a card was played from).
    pub bf: Option<usize>,
    pub x: i32,
    pub paid: bool,
    pub repeat: bool,
    pub showed: bool,
    pub legion: bool,
    pub from_hidden: bool,
    pub from_hand: bool,
    /// What the last Pick chose.
    pub prev: Vec<u32>,
}

// ============================================================================ game
#[derive(Clone, Debug)]
pub struct Game {
    pub seed: u64,
    pub next_id: u32,
    pub log: Vec<LogEntry>,
    pub log_n: u64,
    pub fx: Vec<Fx>,
    pub fx_n: u64,
    pub players: Vec<Player>,
    pub bfs: Vec<Battlefield>,
    pub chain: Vec<ChainItem>,
    pub trig_q: Vec<(usize, String, Trig)>,
    pub chain_starter: Option<Starter>,
    pub showdown: Option<Showdown>,
    pub pending: Option<Box<Pending>>,
    pub winner: Option<usize>,
    pub win_reason: String,
    pub turn_num: u32,
    pub phase: Phase,
    pub step: Step,
    pub mull: Vec<bool>,
    pub scored: Vec<Vec<usize>>,
    pub end_ready: Vec<i32>,
    pub priority: Option<usize>,
    pub passes: u32,
    pub first: usize,
    pub active: usize,
    /// Units that can see the opponent's facedown cards this turn (Scuttle Crab and friends): ignored by the engine, shown by the UI.
    pub reveal_facedown: Vec<bool>,
    /// How each unit or gear on the board was played (targets, extra costs paid...), for its triggers.
    pub played_ctx: std::collections::HashMap<u32, PlayCtx>,
    /// Tags named as a card was played (The List).
    pub named_tag: std::collections::HashMap<u32, String>,
    /// The gear each player's Orianna, Lady of Clockwork has turned into a unit.
    pub animated: Vec<Option<u32>>,
    /// What the current payment is for (restricted pools check it).
    pub paying_for: std::cell::Cell<Option<Spend>>,
    /// The card being costed is played from the hand (Void Drone, Stargazer).
    pub paying_from_hand: std::cell::Cell<bool>,
    /// Abilities and triggers given to a unit this turn: (unit, card that defines it, index).
    pub granted_acts: Vec<(u32, Cid, usize)>,
    pub granted_trigs: Vec<(u32, Cid, usize)>,
    /// Units that died this turn, as they were.
    pub dead: std::collections::HashMap<u32, Dead>,
    /// Units that were Mighty at the last check.
    pub mighty_now: Vec<u32>,
    /// Excess combat damage each player assigned in the last combat.
    pub excess: Vec<i32>,
    /// 1v1, free-for-all or 2v2; each seat's team (its own seat outside 2v2).
    pub mode: Mode,
    pub team: Vec<usize>,
    /// Seats that conceded a free-for-all and are out of the game (651-652).
    pub out: Vec<bool>,
    /// 2v2: battlefields the turn player's teammate controlled at their Beginning Phase scoring step (471.1.a).
    pub ally_held: Vec<usize>,
    /// The opponent last chosen with "choose an opponent" (for a follow-up in the same effect).
    pub last_opp: Option<usize>,
    /// Units that take double damage this turn (Lotus Trap).
    pub double_dmg: Vec<u32>,
    pub combat_hurt: Vec<u32>,
    /// K'Sante: units with Assault equal to their Shield this turn.
    pub ksante: Vec<u32>,
    /// Cards banished "with" a gear (Cursed Sarcophagus, The Zero Drive, Dockside Lock-Up).
    pub held: std::collections::HashMap<u32, Vec<Card>>,
    /// Gear a unit took control of until it leaves (Akshan): (unit, gear).
    pub borrowed_gear: Vec<(u32, u32)>,
    /// Battlefields replaced by a Brush: (brush uid, original battlefield card).
    pub brush: Vec<(u32, Cid)>,
    /// Extra tags units gained (Ivern, Friend to All).
    pub extra_tags: std::collections::HashMap<u32, String>,
    /// Units that were buffed at the last check (to notice spent buffs).
    pub buffed_now: Vec<(u32, usize)>,
    /// Who is moving units with an effect right now (Blast Cone).
    pub mover: Option<usize>,
    /// Spells Jhin, Virtuoso banishes once they resolve.
    pub jhin: Vec<u32>,
    /// The player whose spell just resolved (its kills count as "killed with a spell").
    pub spell_by: Option<usize>,
    pub(crate) replay: Vec<Ans>,
    pub(crate) replay_idx: usize,
    /// Every input applied to this game, when recording (`rec.start()`). Copies don't carry it.
    pub rec: crate::replay::Recorder,
    /// Cards just taken out of a trash by an effect, so the next free play can say where it came from.
    pub(crate) trash_taken: Vec<u32>,
    /// The card whose play, ability or effect is being worked out right now: the card behind a prompt.
    pub ask_src: Option<Cid>,
    /// How each turn ended (runes left up, cards played), for the AI's guesses about hands.
    pub tells: Vec<crate::belief::Tell>,
    /// A game nobody watches (the AI's look-ahead copies, batch games): log and fx entries aren't
    /// kept, but `log_n` and `fx_n` still count, so play and `state_hash` are exactly the same.
    /// Copying such a game skips the log, which was most of the cost of a copy.
    pub quiet: bool,
}

pub(crate) fn opp(i: usize) -> usize {
    1 - i
}
impl Game {
    /// Both seats play for the same side (the same seat, or 2v2 teammates).
    pub fn same_team(&self, a: usize, b: usize) -> bool {
        self.team.get(a) == self.team.get(b)
    }
    /// `b` is an opponent of `a` (another team).
    pub fn foe(&self, a: usize, b: usize) -> bool {
        !self.same_team(a, b)
    }
    /// "Friendly" for a card's text: yours, and in 2v2 your teammate's too when the card says "friendly"
    /// (491.8.e); "you control" stays yours.
    pub fn friendly(&self, me: usize, ctrl: usize, src: Cid) -> bool {
        ctrl == me || (self.mode == Mode::Duo && self.same_team(me, ctrl) && def(src).text.contains("riendly"))
    }
    /// The 2v2 teammate.
    pub fn ally(&self, pi: usize) -> Option<usize> {
        (0..self.players.len()).find(|&p| p != pi && self.same_team(p, pi))
    }
    /// Seats still in the game.
    pub fn live(&self) -> Vec<usize> {
        (0..self.players.len()).filter(|&p| !self.out[p]).collect()
    }
    /// Opponents still in the game, in turn order after `pi`.
    pub fn opps(&self, pi: usize) -> Vec<usize> {
        let n = self.players.len();
        (1..n).map(|k| (pi + k) % n).filter(|&p| !self.out[p] && self.foe(pi, p)).collect()
    }
    /// The next seat in turn order that's still in the game.
    pub fn next_seat(&self, pi: usize) -> usize {
        let n = self.players.len();
        (1..=n).map(|k| (pi + k) % n).find(|&p| !self.out[p]).unwrap_or(pi)
    }
    /// The seat before `pi` in turn order.
    pub fn prev_seat(&self, pi: usize) -> usize {
        let n = self.players.len();
        (1..=n).map(|k| (pi + n - k) % n).find(|&p| !self.out[p]).unwrap_or(pi)
    }
    /// The opponent furthest from winning (fewest points; lowest seat on ties): who a forced point goes to.
    pub fn trailing_foe(&self, pi: usize) -> usize {
        self.opps(pi)
            .into_iter()
            .min_by_key(|&p| (self.players[p].points, p))
            .unwrap_or_else(|| (pi + 1) % self.players.len().max(1))
    }
    /// The opponent closest to winning (most points, then most units on battlefields; lowest seat on ties).
    pub fn leader_foe(&self, pi: usize) -> usize {
        let os = self.opps(pi);
        let key =
            |p: usize| (self.players[p].points, self.bfs.iter().filter(|b| b.ctrl == Some(p)).count(), usize::MAX - p);
        os.iter().copied().max_by_key(|&p| key(p)).unwrap_or_else(|| (pi + 1) % self.players.len().max(1))
    }
    /// Points go to the whole team in 2v2 (491.8.d).
    pub(crate) fn add_points(&mut self, pi: usize, k: i32) {
        for p in 0..self.players.len() {
            if self.same_team(p, pi) {
                self.players[p].points += k;
            }
        }
    }
    /// Someone on this team already scored this battlefield this turn (472; 491.8.b in 2v2).
    pub fn team_scored(&self, pi: usize, bi: usize) -> bool {
        (0..self.players.len()).any(|p| self.same_team(p, pi) && self.scored[p].contains(&bi))
    }
    /// Can `pi` bring units to this battlefield? With more than two players, combat is only ever between
    /// two of them: a battlefield where two others are involved, or a showdown `pi` isn't part of, is
    /// closed to them, and so is one where a teammate has units.
    pub fn bf_open(&self, pi: usize, bi: usize) -> bool {
        if !self.mode.multi() {
            return true;
        }
        let Some(b) = self.bfs.get(bi) else { return false };
        if let Some(sd) = &self.showdown {
            if sd.bf == bi && sd.att != pi && sd.def != pi {
                return false;
            }
        }
        let mut others: Vec<usize> = b.units.iter().map(|u| u.ctrl).filter(|&c| c != pi).collect();
        if let Some(c) = b.contested {
            if c != pi {
                others.push(c);
            }
            if let Some(d) = b.ctrl {
                if d != pi {
                    others.push(d);
                }
            }
        }
        others.sort();
        others.dedup();
        if b.units.iter().any(|u| u.ctrl != pi && self.same_team(u.ctrl, pi)) {
            return false;
        }
        others.len() < 2
    }
    /// Choose one of your opponents (asks only when there's more than one). `why` finishes "Choose an opponent …".
    pub(crate) fn pick_opp(&mut self, pi: usize, why: &str) -> R<usize> {
        let os = self.opps(pi);
        let o = match os.len() {
            0 => (pi + 1) % self.players.len(),
            1 => os[0],
            _ => {
                let names: Vec<String> =
                    os.iter().map(|&o| format!("{} · {} pts", self.players[o].name, self.players[o].points)).collect();
                match self.ask(Req::Mode { p: pi, options: names, prompt: format!("Choose an opponent {why}") })? {
                    Ans::Mode(k) => os[k.min(os.len() - 1)],
                    _ => os[0],
                }
            }
        };
        self.last_opp = Some(o);
        Ok(o)
    }
}

impl Game {
    // ------------------------------------------------------------------ setup (110-118, 487)
    pub fn new(decks: [DeckId; 2], names: [&str; 2], seed: u64, first: Option<usize>) -> Game {
        Game::with_decks([decks[0].list(), decks[1].list()], names, seed, first)
    }
    /// Start a game with any two playable decks (CR 110-118; 1v1 setup 487).
    pub fn with_decks(decks: [DeckList; 2], names: [&str; 2], seed: u64, first: Option<usize>) -> Game {
        Game::with_mode(decks.to_vec(), &names, seed, first, Mode::Duel)
    }
    /// Start a game for any mode: one deck and name per seat, seats in turn order (2v2: teams alternate).
    pub fn with_mode(decks: Vec<DeckList>, names: &[&str], seed: u64, first: Option<usize>, mode: Mode) -> Game {
        let n = decks.len();
        let mut g = Game {
            seed: seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407),
            next_id: 1,
            log: vec![],
            log_n: 0,
            fx: vec![],
            fx_n: 0,
            players: vec![],
            bfs: vec![],
            chain: vec![],
            trig_q: vec![],
            chain_starter: None,
            showdown: None,
            pending: None,
            winner: None,
            win_reason: String::new(),
            turn_num: 0,
            phase: Phase::Mulligan,
            step: Step::Pre,
            mull: vec![false; n],
            scored: vec![vec![]; n],
            end_ready: vec![0; n],
            priority: None,
            passes: 0,
            first: 0,
            active: 0,
            reveal_facedown: vec![false; n],
            played_ctx: Default::default(),
            named_tag: Default::default(),
            animated: vec![None; n],
            paying_for: std::cell::Cell::new(None),
            paying_from_hand: std::cell::Cell::new(true),
            granted_acts: vec![],
            granted_trigs: vec![],
            dead: Default::default(),
            mighty_now: vec![],
            excess: vec![0; n],
            double_dmg: vec![],
            combat_hurt: vec![],
            ksante: vec![],
            held: Default::default(),
            borrowed_gear: vec![],
            brush: vec![],
            extra_tags: Default::default(),
            buffed_now: vec![],
            mover: None,
            jhin: vec![],
            spell_by: None,
            replay: vec![],
            replay_idx: 0,
            rec: Default::default(),
            trash_taken: vec![],
            ask_src: None,
            tells: vec![],
            quiet: false,
            mode,
            team: (0..n).map(|i| mode.team_of(i)).collect(),
            out: vec![false; n],
            ally_held: vec![],
            last_opp: None,
        };
        for (i, deck) in decks.iter().enumerate().take(n) {
            let p = g.make_player(i, deck, names.get(i).copied().unwrap_or("Player"));
            g.players.push(p);
        }
        let pick_bf = |g: &mut Game, i: usize| {
            let nb = decks[i].bfs.len().max(1);
            let pick = decks[i].bfs[(g.rand() * nb as f64) as usize % nb];
            let uid = g.uid();
            g.bfs.push(Battlefield {
                uid,
                id: pick,
                ctrl: None,
                contested: None,
                units: vec![],
                facedown: None,
                facedown2: None,
            });
        };
        if !mode.multi() {
            // (the order of these random draws keeps old 1v1 seeds and replays the same)
            for i in 0..2 {
                pick_bf(&mut g, i);
            }
            g.first = first.unwrap_or(if g.rand() < 0.5 { 0 } else { 1 });
        } else {
            g.first = first.unwrap_or_else(|| (g.rand() * n as f64) as usize % n);
            // each player in turn order puts in one of theirs at random; in War and 2v2 the first player's sit out
            for k in 0..n {
                let i = (g.first + k) % n;
                if k == 0 && mode != Mode::Ffa3 {
                    continue;
                }
                pick_bf(&mut g, i);
            }
        }
        g.active = g.first;
        for i in 0..n {
            g.draw(i, 4);
        }
        if mode.multi() {
            let (a, b) = (g.sv(g.first, "go"), g.sv(g.prev_seat(g.first), "channel"));
            g.log(
                None,
                format!(
                    "{} · {a} first and skip their first draw. {b} an extra rune on their first turn.",
                    mode.long()
                ),
            );
        } else {
            let (a, b) = (g.sv(g.first, "go"), g.sv(opp(g.first), "channel"));
            g.log(None, format!("{a} first. {b} an extra rune on their first turn."));
        }
        g
    }
    fn make_player(&mut self, idx: usize, dk: &DeckList, name: &str) -> Player {
        let legend = LegendObj { uid: self.uid(), id: dk.legend, exhausted: false, ctrl: idx, empowered: false };
        let mut p = Player {
            human: name == "You",
            idx,
            name: name.to_string(),
            deck_name: dk.name.clone(),
            legend,
            champion: None,
            champion_id: dk.champion,
            deck: vec![],
            hand: vec![],
            trash: vec![],
            rune_deck: vec![],
            runes: vec![],
            base: vec![],
            gear: vec![],
            points: 0,
            discarded: 0,
            played: 0,
            deaths: 0,
            turns: 0,
            xp: 0,
            pool_e: 0,
            pool_p: 0,
            pool_dom: vec![],
            once: vec![],
            banished: vec![],
            hidden_played: 0,
            next_less: 0,
            next_unit_ready: false,
            bf_plays: 0,
            disempower: vec![],
            flow_grant: vec![],
            next_accel: false,
            win_xp: vec![],
            equip_played: false,
            extra_turns: 0,
            enemy_chosen: 0,
            decree: false,
            death_gold: vec![],
            retreat: vec![],
            units_ready: false,
            prevent_dmg: false,
            locked: false,
            next_bonus: 0,
            guillotine: vec![],
            rally: false,
            ward: vec![],
            borrowed: vec![],
            last_spell_energy: 0,
            spent4: false,
            xp_gained: false,
            pool_r: vec![],
            hold_points: 0,
            unit_tax: 0,
            caress: false,
            next_main: vec![],
            gear_deaths: 0,
            drawn: 0,
            trash_ok: vec![],
            spells_played: 0,
            death_channel: vec![],
            forge_e: 0,
            free_hide: false,
            circle_used: false,
            next_less_a: 0,
            reempower: vec![],
            extra_legends: vec![],
            from_banish: vec![],
            fanfare: 0,
            ekko: false,
            doomed: vec![],
            end_bombs: 0,
            next_spell_less: 0,
            played_kinds: 0,
            power_spent: 0,
            banish_on_death: vec![],
            ashe_return: vec![],
            armory: vec![],
            next_buff: false,
            endless: false,
            burned: vec![],
            repeat_next: false,
            chosen_card: None,
            chosen_n: 0,
        };
        for &(id, n) in &dk.main {
            for _ in 0..n {
                let c = Card { uid: self.uid(), id };
                if id == dk.champion && p.champion.is_none() {
                    p.champion = Some(c)
                } else {
                    p.deck.push(c)
                }
            }
        }
        for &(dom, n) in dk.runes.iter() {
            for _ in 0..n {
                let uid = self.uid();
                p.rune_deck.push(Rune { uid, dom, exhausted: false });
            }
        }
        self.shuffle_cards(&mut p.deck);
        let mut rd = std::mem::take(&mut p.rune_deck);
        self.shuffle_vec(&mut rd);
        p.rune_deck = rd;
        p
    }
    pub fn uid(&mut self) -> u32 {
        let u = self.next_id;
        self.next_id += 1;
        u
    }
    pub fn rand(&mut self) -> f64 {
        // splitmix64
        self.seed = self.seed.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }
    fn shuffle_vec<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = (self.rand() * (i + 1) as f64) as usize;
            v.swap(i, j.min(i));
        }
    }
    pub(crate) fn shuffle_cards(&mut self, v: &mut [Card]) {
        self.shuffle_vec(v)
    }

    // ------------------------------------------------------------------ text helpers
    /// Whether this player is a person (asked every choice) rather than the AI.
    pub fn is_you(&self, pi: usize) -> bool {
        self.players[pi].human
    }
    /// Log wording: "You play" for the player named "You", "Opponent plays" for anyone else.
    fn named_you(&self, pi: usize) -> bool {
        self.players[pi].name == "You"
    }
    /// A digest of everything that decides the game (not names or log wording): two copies of a game
    /// that agree on it are in the same position. Multiplayer compares it after every move.
    pub fn state_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for p in &self.players {
            let mut q = p.clone();
            q.name.clear();
            q.deck_name.clear();
            format!("{q:?}").hash(&mut h);
        }
        // tuples over 12 fields have no Debug: two halves
        format!(
            "{:?}",
            (&self.bfs, &self.chain, &self.showdown, self.winner, self.turn_num, &self.phase, &self.step, &self.mull)
        )
        .hash(&mut h);
        format!(
            "{:?}",
            (&self.scored, self.priority, self.passes, self.first, self.active, self.next_id, self.log_n, self.seed)
        )
        .hash(&mut h);
        if let Some(p) = &self.pending {
            format!("{:?}", p.req).hash(&mut h);
        }
        h.finish()
    }
    /// A copy for looking ahead: the same position without the log and fx (see `quiet`).
    pub fn search_copy(&self) -> Game {
        let mut c = self.clone();
        c.log = Vec::new();
        c.fx = Vec::new();
        c.quiet = true;
        c
    }
    /// "You play" / "Opponent plays"
    pub fn sv(&self, pi: usize, verb: &str) -> String {
        if self.named_you(pi) {
            return format!("You {verb}");
        }
        let v = if verb.ends_with('y') && !verb.ends_with("ay") {
            format!("{}ies", &verb[..verb.len() - 1])
        } else if verb.ends_with('s') || verb.ends_with("sh") || verb.ends_with("ch") || verb.ends_with('o') {
            format!("{verb}es")
        } else {
            format!("{verb}s")
        };
        format!("{} {v}", self.players[pi].name)
    }
    pub fn poss(&self, pi: usize) -> String {
        if self.named_you(pi) {
            "Your".into()
        } else {
            format!("{}'s", self.players[pi].name)
        }
    }
    pub fn log(&mut self, pi: Option<usize>, text: impl Into<String>) {
        if self.quiet {
            self.log_n += 1;
            return;
        }
        self.log.push(LogEntry { n: self.log_n, text: text.into(), pi, turn: self.turn_num });
        self.log_n += 1;
        if self.log.len() > 500 {
            self.log.remove(0);
        }
    }
    pub(crate) fn fx(&mut self, kind: FxKind) {
        if self.quiet {
            self.fx_n += 1;
            return;
        }
        self.fx.push(Fx { seq: self.fx_n, kind });
        self.fx_n += 1;
        if self.fx.len() > 300 {
            self.fx.remove(0);
        }
    }
    pub fn bf_name(&self, i: usize) -> &'static str {
        def(self.bfs[i].id).name
    }

    // ------------------------------------------------------------------ lookups
    pub fn units(&self) -> Vec<&Unit> {
        let mut v: Vec<&Unit> = self.players.iter().flat_map(|p| p.base.iter()).collect();
        for b in &self.bfs {
            v.extend(b.units.iter());
        }
        v
    }
    pub fn unit_uids(&self) -> Vec<u32> {
        self.units().iter().map(|u| u.uid).collect()
    }
    pub fn loc_of(&self, uid: u32) -> Option<Loc> {
        for p in &self.players {
            if p.base.iter().any(|u| u.uid == uid) {
                return Some(Loc::Base(p.idx));
            }
        }
        for (i, b) in self.bfs.iter().enumerate() {
            if b.units.iter().any(|u| u.uid == uid) {
                return Some(Loc::Bf(i));
            }
        }
        if let Some(g) = self.gear(uid) {
            if let Some(h) = g.attached {
                return self.loc_of(h);
            }
            return Some(match g.at {
                Some(i) => Loc::Bf(i),
                None => Loc::Base(g.ctrl),
            });
        }
        if let Some(i) = self.bfs.iter().position(|b| b.uid == uid) {
            return Some(Loc::Bf(i));
        }
        None
    }
    pub fn unit(&self, uid: u32) -> Option<&Unit> {
        for p in &self.players {
            if let Some(u) = p.base.iter().find(|u| u.uid == uid) {
                return Some(u);
            }
        }
        for b in &self.bfs {
            if let Some(u) = b.units.iter().find(|u| u.uid == uid) {
                return Some(u);
            }
        }
        None
    }
    pub fn unit_mut(&mut self, uid: u32) -> Option<&mut Unit> {
        for p in self.players.iter_mut() {
            if let Some(u) = p.base.iter_mut().find(|u| u.uid == uid) {
                return Some(u);
            }
        }
        for b in self.bfs.iter_mut() {
            if let Some(u) = b.units.iter_mut().find(|u| u.uid == uid) {
                return Some(u);
            }
        }
        None
    }
    pub(crate) fn take_unit(&mut self, uid: u32) -> Option<(Unit, Loc)> {
        for p in self.players.iter_mut() {
            if let Some(i) = p.base.iter().position(|u| u.uid == uid) {
                return Some((p.base.remove(i), Loc::Base(p.idx)));
            }
        }
        for (bi, b) in self.bfs.iter_mut().enumerate() {
            if let Some(i) = b.units.iter().position(|u| u.uid == uid) {
                return Some((b.units.remove(i), Loc::Bf(bi)));
            }
        }
        None
    }
    pub(crate) fn put_unit(&mut self, u: Unit, dest: Dest) {
        // a battlefield closed to its controller (multiplayer: two others fighting there, or a teammate's units) sends it to base
        let dest = match dest {
            Dest::Bf(i) if !self.bf_open(u.ctrl, i) && !self.bfs[i].units.iter().any(|x| x.ctrl == u.ctrl) => {
                Dest::Base
            }
            d => d,
        };
        match dest {
            Dest::Base => {
                let c = u.ctrl;
                self.players[c].base.push(u)
            }
            Dest::Bf(i) => self.bfs[i].units.push(u),
        }
    }
    pub fn gear(&self, uid: u32) -> Option<&Gear> {
        self.players.iter().flat_map(|p| p.gear.iter()).find(|x| x.uid == uid)
    }
    pub(crate) fn gear_mut(&mut self, uid: u32) -> Option<&mut Gear> {
        self.players.iter_mut().flat_map(|p| p.gear.iter_mut()).find(|x| x.uid == uid)
    }
    /// (card id, controller, exhausted) for any board object with abilities: unit, gear or legend.
    pub fn obj(&self, uid: u32) -> Option<(Cid, usize, bool)> {
        if let Some(u) = self.unit(uid) {
            return Some((u.id, u.ctrl, u.exhausted));
        }
        if let Some(x) = self.gear(uid) {
            return Some((x.id, x.ctrl, x.exhausted));
        }
        self.players
            .iter()
            .flat_map(|p| std::iter::once(&p.legend).chain(p.extra_legends.iter()))
            .find(|l| l.uid == uid)
            .map(|l| (l.id, l.ctrl, l.exhausted))
    }
    pub fn name_of(&self, uid: u32) -> &'static str {
        if let Some(o) = self.obj(uid) {
            return def(o.0).name;
        }
        if let Some(c) = self.chain.iter().find(|c| c.id == uid) {
            if let ChainKind::Spell { card, .. } = &c.kind {
                return def(card.id).name;
            }
        }
        "?"
    }
    pub(crate) fn set_exhausted(&mut self, uid: u32, v: bool) {
        if !v && self.unit(uid).is_some_and(|u| def(u.id).name == "Maduli the Gatekeeper") {
            return;
        }
        let was = self.obj(uid).map(|o| o.2);
        if let Some(u) = self.unit_mut(uid) {
            u.exhausted = v;
        } else if let Some(x) = self.gear_mut(uid) {
            x.exhausted = v;
        } else {
            for p in self.players.iter_mut() {
                if p.legend.uid == uid {
                    p.legend.exhausted = v;
                }
                for l in p.extra_legends.iter_mut() {
                    if l.uid == uid {
                        l.exhausted = v;
                    }
                }
            }
        }
        if v && was == Some(false) {
            if let Some((_, c, _)) = self.obj(uid) {
                self.fire(When::Exhausted, c, Some(uid), None, 0);
            }
        }
        if !v && was == Some(true) {
            if let Some((_, c, _)) = self.obj(uid) {
                self.fire(When::Readied, c, Some(uid), None, 0);
                if self.unit(uid).is_some() {
                    self.fire(When::YouReadyUnit, c, Some(uid), None, 0);
                }
            }
        }
    }
    pub(crate) fn at_bf(&self, uid: u32) -> bool {
        matches!(self.loc_of(uid), Some(Loc::Bf(_)))
    }
    pub fn at_bf_pub(&self, uid: u32) -> bool {
        self.at_bf(uid)
    }
    pub fn attached_to(&self, unit: u32) -> Vec<&Gear> {
        self.players.iter().flat_map(|p| p.gear.iter()).filter(|x| x.attached == Some(unit)).collect()
    }

    // ------------------------------------------------------------------ keywords & might
    pub fn assault(&self, u: &Unit) -> i32 {
        self.kw_n(u, K::Assault(0))
    }
    pub fn shield(&self, u: &Unit) -> i32 {
        self.kw_n(u, K::Shield(0))
    }
    pub fn ganking(&self, u: &Unit) -> bool {
        self.kw_n(u, K::Ganking) > 0
    }
    pub fn tank(&self, u: &Unit) -> bool {
        self.kw_n(u, K::Tank) > 0
    }
    pub fn backline(&self, u: &Unit) -> bool {
        self.kw_n(u, K::Backline) > 0
    }
    pub fn deflect(&self, u: &Unit) -> i32 {
        self.kw_n(u, K::Deflect(0))
    }
    pub fn role_of(&self, u: &Unit, loc: Option<Loc>) -> Option<Role> {
        let sd = self.showdown.as_ref()?;
        if !sd.combat {
            return None;
        }
        match loc.or_else(|| self.loc_of(u.uid)) {
            Some(Loc::Bf(i)) if i == sd.bf => Some(if u.ctrl == sd.att { Role::Att } else { Role::Def }),
            _ => None,
        }
    }
    /// Might with an optional forced role/location (for forecasts).
    pub fn might_with(&self, u: &Unit, role: Option<Option<Role>>, at: Option<usize>) -> i32 {
        let loc = match at {
            Some(i) => Some(Loc::Bf(i)),
            None => self.loc_of(u.uid),
        };
        let mut m = u.set_might.unwrap_or(def(u.id).might + u.perm)
            + if u.buff { 1 } else { 0 }
            + u.temp
            + self.static_might(u, loc);
        let role = match role {
            Some(r) => r,
            None => self.role_of(u, loc),
        };
        match role {
            Some(Role::Att) => m += self.assault(u),
            Some(Role::Def) => m += self.shield(u),
            None => {}
        }
        if u.minus > 0 {
            let fl = m.min(1);
            m = fl.max(m - u.minus);
        }
        m
    }
    pub fn might(&self, u: &Unit) -> i32 {
        self.might_with(u, None, None)
    }
    pub fn mighty(&self, u: &Unit) -> bool {
        self.might(u) >= 5
    }

    // ------------------------------------------------------------------ runes & costs (164)
    /// How to pay: Energy from ready runes (after the pool), Power by recycling runes of the right
    /// domain (after the pool and Gold tokens, which add any domain).
    pub fn pay_plan(&self, pi: usize, c: &Cost) -> Option<Plan> {
        let p = &self.players[pi];
        let runes = &p.runes;
        let (re, rp) = self.restricted(pi);
        let all_e = p.pool_e + re;
        let pool_e = all_e.min(c.energy.max(0));
        let energy = c.energy.max(0) - pool_e;
        let ready: Vec<&Rune> = runes.iter().filter(|r| !r.exhausted).collect();
        if (ready.len() as i32) < energy {
            return None;
        }
        let mut pool_p = p.pool_p + rp;
        let all_p = pool_p;
        let golds: Vec<u32> =
            p.gear.iter().filter(|x| def(x.id).name == "Gold" && !x.exhausted).map(|x| x.uid).collect();
        let mut gold_used: Vec<u32> = vec![];
        let mut pset: Vec<u32> = vec![];
        let mut need_p = c.power.max(0);
        // domain Power in the pool: the matching domain first, any left over can pay [A]
        let mut used_d: Vec<usize> = vec![];
        for (i, d) in p.pool_dom.iter().enumerate() {
            if need_p > 0 && (Some(*d) == c.dom || Some(*d) == c.dom2 || (c.dom.is_none() && c.dom2.is_none())) {
                used_d.push(i);
                need_p -= 1;
            }
        }
        let take_pool = need_p.min(pool_p);
        need_p -= take_pool;
        pool_p -= take_pool;
        if need_p > 0 {
            let mut dom: Vec<&Rune> = runes
                .iter()
                .filter(|r| {
                    Some(r.dom) == c.dom
                        || (c.dom2.is_some() && Some(r.dom) == c.dom2)
                        || (c.dom.is_none() && c.dom2.is_none())
                })
                .collect();
            dom.sort_by_key(|r| !r.exhausted); // prefer already-exhausted runes for recycling
            let from_runes = (need_p as usize).min(dom.len());
            pset = dom.iter().take(from_runes).map(|r| r.uid).collect();
            let short = need_p - from_runes as i32;
            if short > 0 {
                if (golds.len() as i32) < short {
                    return None;
                }
                gold_used.extend(golds.iter().take(short as usize));
            }
        }
        let mut need_r = c.rainbow.max(0);
        for i in 0..p.pool_dom.len() {
            if need_r > 0 && !used_d.contains(&i) {
                used_d.push(i);
                need_r -= 1;
            }
        }
        let tp = need_r.min(pool_p);
        need_r -= tp;
        pool_p -= tp;
        let mut rest: Vec<&Rune> = runes.iter().filter(|r| !pset.contains(&r.uid)).collect();
        rest.sort_by_key(|r| !r.exhausted);
        let from_runes = (need_r as usize).min(rest.len());
        let rset: Vec<u32> = rest.iter().take(from_runes).map(|r| r.uid).collect();
        let short = need_r - from_runes as i32;
        if short > 0 {
            let left: Vec<u32> = golds.iter().filter(|g| !gold_used.contains(g)).copied().collect();
            if (left.len() as i32) < short {
                return None;
            }
            gold_used.extend(left.iter().take(short as usize));
        }
        let recycle: Vec<u32> = pset.into_iter().chain(rset).collect();
        // Energy can't come from a rune we're recycling unless it's exhausted for energy first (a rune can do both)
        let mut e: Vec<&Rune> = ready.clone();
        e.sort_by_key(|r| !recycle.contains(&r.uid)); // exhaust runes we'll recycle anyway first
        Some(Plan {
            exhaust: e.iter().take(energy as usize).map(|r| r.uid).collect(),
            recycle,
            gold: gold_used,
            pool_e,
            pool_p: all_p - pool_p,
            pool_d: used_d,
        })
    }
    pub(crate) fn apply_pay(&mut self, pi: usize, plan: &Plan) {
        let what = self.paying_for.get();
        let sd = self.showdown.is_some();
        let p = &mut self.players[pi];
        let (mut ne, mut np) = (plan.pool_e, plan.pool_p);
        if let Some(w) = what {
            for r in p.pool_r.iter_mut() {
                if r.0.allows(w, sd) {
                    let a = ne.min(r.1);
                    r.1 -= a;
                    ne -= a;
                    let b = np.min(r.2);
                    r.2 -= b;
                    np -= b;
                }
            }
        }
        p.pool_r.retain(|r| r.1 > 0 || r.2 > 0);
        p.pool_e -= ne;
        p.pool_p -= np;
        let mut k = 0;
        p.pool_dom.retain(|_| {
            let keep = !plan.pool_d.contains(&k);
            k += 1;
            keep
        });
        for r in p.runes.iter_mut() {
            if plan.exhaust.contains(&r.uid) {
                r.exhausted = true;
            }
        }
        let (gone, keep): (Vec<Rune>, Vec<Rune>) =
            std::mem::take(&mut p.runes).into_iter().partition(|r| plan.recycle.contains(&r.uid));
        p.runes = keep;
        let recycled = gone.len();
        p.power_spent += recycled as i32 + plan.pool_p + plan.pool_d.len() as i32 + plan.gold.len() as i32;
        for mut r in gone {
            r.exhausted = false;
            p.rune_deck.push(r);
        }
        for g in plan.gold.clone() {
            self.kill_gear(g);
        }
        if !plan.gold.is_empty() && crate::scripts::fix2::renata_near(self, pi) {
            self.players[pi].pool_e += plan.gold.len() as i32;
            self.log(Some(pi), format!("Renata: Gold adds {} extra Energy", plan.gold.len()));
        }
        if recycled > 0 {
            self.fire(When::YouRecycleRune, pi, None, None, recycled as i32);
        }
    }
    /// Restricted Energy/Power usable for the current payment.
    pub fn restricted(&self, pi: usize) -> (i32, i32) {
        let Some(w) = self.paying_for.get() else { return (0, 0) };
        let sd = self.showdown.is_some();
        self.players[pi].pool_r.iter().filter(|r| r.0.allows(w, sd)).fold((0, 0), |a, r| (a.0 + r.1, a.1 + r.2))
    }
    /// What a card's play cost is spent on.
    pub fn spend_of(id: Cid) -> Spend {
        match def(id).ctype {
            CType::Spell => Spend::Spells,
            CType::Gear => Spend::Gear,
            _ => Spend::Units,
        }
    }
    pub(crate) fn channel(&mut self, pi: usize, n: usize, exhausted: bool) -> usize {
        let mut k = 0;
        for _ in 0..n {
            if self.players[pi].rune_deck.is_empty() {
                break;
            }
            let mut r = self.players[pi].rune_deck.remove(0);
            r.exhausted = exhausted;
            self.players[pi].runes.push(r);
            k += 1;
        }
        if k > 0 {
            self.fx(FxKind::Channel(pi));
        }
        if k > 0
            && self.units().iter().any(|u| u.ctrl == pi && def(u.id).name == "Seraphic Wyvern")
            && !self.players[pi].rune_deck.is_empty()
        {
            let mut r = self.players[pi].rune_deck.remove(0);
            r.exhausted = true;
            self.players[pi].runes.push(r);
            k += 1;
        }
        k
    }
    /// The cost to play a card (before targets' Deflect).
    pub fn base_cost(&self, pi: usize, id: Cid, discount: bool, accelerate: bool) -> Cost {
        let d = def(id);
        let mut e = d.energy;
        let mut pw = d.power;
        e -= self.cost_reduction(pi, id);
        if discount {
            e -= d.script.play.paid_discount;
            e += d.script.play.extra_energy;
            pw += d.script.play.extra_power;
            let z = self.ezreal(pi);
            if d.script.play.extra_energy > 0 {
                e -= z.min(d.script.play.extra_energy);
            } else if d.script.play.extra_power > 0 {
                pw -= z.min(d.script.play.extra_power);
            }
        }
        if d.ctype == CType::Spell {
            let n = self.spell_discount(pi);
            if n > 0 && e > 1 {
                e = (e - n).max(1);
            }
        }
        e -= self.players[pi].next_less;
        pw -= self.players[pi].next_less_a;
        if d.ctype == CType::Spell {
            e -= self.players[pi].next_spell_less;
        }
        if d.ctype == CType::Unit && self.players[pi].ekko {
            e -= 2;
            pw -= 1;
        }
        e = e.max(0);
        pw = pw.max(0); // 356.6
        if accelerate {
            e += 1 - self.ezreal(pi).min(1);
            pw += 1;
        }
        if d.ctype == CType::Unit && !d.token {
            e += self.players[pi].unit_tax;
        }
        let mut c = Cost { energy: e, power: pw, dom: d.domain, dom2: d.domains[1], rainbow: 0 };
        for s in &d.script.stats {
            if let script::Stat::SelfCost(f) = s {
                f(self, pi, &mut c);
            }
        }
        self.apply_cost_mods(pi, id, &mut c);
        c
    }
    /// Cost changes from cards on the board.
    pub fn apply_cost_mods(&self, pi: usize, id: Cid, c: &mut Cost) {
        for (src, sid, _, _) in self.listeners() {
            for s in &def(sid).script.stats {
                if let script::Stat::CostMod(f) = s {
                    f(self, src, pi, id, c);
                }
            }
        }
        c.energy = c.energy.max(0);
        c.power = c.power.max(0);
        c.rainbow = c.rainbow.max(0);
    }
    /// Hunters' Circle: the first unit or gear a player plays there on their turn costs [1] less.
    pub fn circle_discount(&self, pi: usize, id: Cid, dest: Dest) -> bool {
        let Dest::Bf(i) = dest else { return false };
        let d = def(id);
        i < self.bfs.len()
            && def(self.bfs[i].id).name == "Hunters' Circle"
            && self.active == pi
            && !self.players[pi].circle_used
            && matches!(d.ctype, CType::Unit | CType::Gear)
    }
    /// Rek'Sai, Breacher: friendly units played from anywhere but the hand have Accelerate.
    pub fn breacher(&self, pi: usize) -> bool {
        self.units().iter().any(|u| u.ctrl == pi && def(u.id).name == "Rek'Sai, Breacher")
    }
    /// Marai Spire: Repeat costs cost 1 less while you control it.
    pub fn marai(&self, pi: usize) -> i32 {
        self.bfs.iter().filter(|b| b.ctrl == Some(pi) && def(b.id).name == "Marai Spire").count() as i32
    }
    /// Ezreal, Prodigy: optional additional costs cost 1 less (each copy).
    pub fn ezreal(&self, pi: usize) -> i32 {
        self.units().iter().filter(|u| u.ctrl == pi && def(u.id).name == "Ezreal, Prodigy").count() as i32
    }
    /// The cost of an activated ability (before Deflect).
    pub fn ability_cost(&self, pi: usize, src: u32, src_id: Cid, idx: usize, a: &script::Act) -> Cost {
        let mut c = Cost {
            energy: a.cost.energy,
            power: a.cost.power,
            dom: def(src_id).domain,
            dom2: def(src_id).domains[1],
            rainbow: a.cost.any_power,
        };
        for (l, lid, _, _) in self.listeners() {
            for s in &def(lid).script.stats {
                if let script::Stat::AbilityCostMod(f) = s {
                    f(self, l, pi, src, idx, &mut c);
                }
            }
        }
        c.energy = c.energy.max(0);
        c.power = c.power.max(0);
        c.rainbow = c.rainbow.max(0);
        c
    }
    pub(crate) fn ability_spend(&self, src: u32) -> Option<Spend> {
        if self.gear(src).is_some() {
            Some(Spend::GearAbilities)
        } else if self.unit(src).is_some() {
            Some(Spend::UnitStuff)
        } else {
            None
        }
    }

    // ------------------------------------------------------------------ timing (309, 313, 381)
    pub fn has_priority(&self, pi: usize) -> bool {
        self.phase == Phase::Main && self.pending.is_none() && self.winner.is_none() && self.priority == Some(pi)
    }
    pub fn is_open_main(&self, pi: usize) -> bool {
        self.has_priority(pi)
            && pi == self.active
            && self.step == Step::Main
            && self.chain.is_empty()
            && self.showdown.is_none()
    }
    pub fn timing_ok(&self, pi: usize, t: Timing) -> bool {
        if !self.has_priority(pi) {
            return false;
        }
        if !self.chain.is_empty() {
            return t == Timing::Reaction;
        }
        if self.showdown.is_some() {
            return t != Timing::Normal;
        }
        pi == self.active && self.step == Step::Main
    }
    fn timing_reason(&self, pi: usize) -> String {
        if !self.has_priority(pi) {
            return if self.active == pi { "Waiting…".into() } else { "Opponent's turn".into() };
        }
        if !self.chain.is_empty() {
            return "Only Reactions can be played now".into();
        }
        if self.showdown.is_some() {
            return "Only Actions and Reactions in a showdown".into();
        }
        "Not now".into()
    }

    // ------------------------------------------------------------------ targeting
    /// Objects a choice can pick (spell target slot, ability target), from `pi`'s point of view.
    pub fn options_for(&self, t: &script::Tg, ctx: &Ctx) -> Vec<u32> {
        let mut v: Vec<u32> = if t.f.kind == Kind::Spell {
            self.chain.iter().rev().map(|c| c.id).filter(|&id| self.fmatch(&t.f, ctx, id)).collect()
        } else {
            self.all_objects().into_iter().filter(|&id| self.fmatch(&t.f, ctx, id)).collect()
        };
        v.retain(|&id| self.can_choose(ctx.pi, id));
        v
    }
    pub fn loc_options(&self, pi: usize) -> Vec<Dest> {
        let mut v = vec![Dest::Base];
        for (i, b) in self.bfs.iter().enumerate() {
            if b.ctrl == Some(pi) {
                v.push(Dest::Bf(i));
            }
        }
        v
    }

    // ------------------------------------------------------------------ play info (UI + AI)
    pub fn card_in_hand(&self, pi: usize, uid: u32) -> Option<Card> {
        let p = &self.players[pi];
        p.hand.iter().find(|c| c.uid == uid).cloned().or_else(|| p.champion.clone().filter(|c| c.uid == uid))
    }
    /// A card in the trash that can be played with Flow.
    pub fn card_in_trash_flow(&self, pi: usize, uid: u32) -> Option<Card> {
        let p = &self.players[pi];
        p.trash
            .iter()
            .find(|c| {
                c.uid == uid
                    && (def(c.id).kw.flow.is_some()
                        || p.flow_grant.contains(&c.uid)
                        || p.endless
                        || self.trash_cost(pi, c).is_some())
            })
            .cloned()
            .or_else(|| {
                if p.from_banish.contains(&uid) {
                    p.banished.iter().find(|c| c.uid == uid).cloned()
                } else {
                    None
                }
            })
    }
    /// A special cost to play this card from the trash (Undying Legion, Death from Below, ...).
    pub fn trash_cost(&self, pi: usize, c: &Card) -> Option<Cost> {
        def(c.id).script.stats.iter().find_map(|s| {
            if let script::Stat::TrashPlay(f) = s {
                f(self, pi, c.uid)
            } else {
                None
            }
        })
    }
    fn play_ctx(&self, pi: usize, card: &Card, from_hidden: Option<usize>) -> Ctx {
        Ctx {
            pi,
            src: card.uid,
            id: card.id,
            bf: from_hidden,
            from_hidden: from_hidden.is_some(),
            from_hand: from_hidden.is_none(),
            ..Default::default()
        }
    }
    pub fn play_info(&self, pi: usize, card: &Card, from_hidden: Option<usize>) -> PlayInfo {
        let d = def(card.id);
        let sc = &d.script;
        let mut r = PlayInfo::default();
        self.paying_for.set(Some(Self::spend_of(card.id)));
        if self.winner.is_some() {
            r.reason = "Game over".into();
            return r;
        }
        if !d.scripted {
            r.reason = "Not scripted yet".into();
            return r;
        }
        let from_trash = self.players[pi].trash.iter().any(|c| c.uid == card.uid);
        let dt = self.timing_of(pi, card.id);
        let mut timing = if from_hidden.is_some() { Timing::Reaction } else { dt };
        // Ambush: a Reaction when played to a battlefield where you have units (816)
        let ambush_bfs: Vec<usize> = if self.kw_card(card.id, K::Ambush) {
            (0..self.bfs.len())
                .filter(|&i| {
                    self.bfs[i].units.iter().any(|u| u.ctrl == pi)
                        || (self.ambush_anywhere(card.id) && self.bfs[i].units.iter().any(|u| self.foe(pi, u.ctrl)))
                })
                .collect()
        } else {
            vec![]
        };
        if !ambush_bfs.is_empty() && !self.timing_ok(pi, timing) && self.timing_ok(pi, Timing::Reaction) {
            timing = Timing::Reaction;
        }
        if !self.timing_ok(pi, timing) {
            r.reason = self.timing_reason(pi);
            return r;
        }
        if self.players[pi].locked {
            r.reason = "You can't play cards this turn".into();
            return r;
        }
        let reacting = !self.timing_ok(pi, dt) && from_hidden.is_none();
        if let Some(bi) = from_hidden {
            if self.bfs[bi].units.iter().any(|u| self.foe(pi, u.ctrl) && def(u.id).name == "Noxus Saboteur") {
                r.reason = "Noxus Saboteur: Hidden cards can't be revealed here".into();
                return r;
            }
        }
        for s in &sc.stats {
            if let script::Stat::PlayIf(f) = s {
                if !f(self, pi) {
                    r.reason = "Can't be played yet".into();
                    return r;
                }
            }
        }
        if d.ctype == CType::Spell
            && self.units().iter().any(|u| {
                self.foe(pi, u.ctrl)
                    && def(u.id).name == "Fallen Feline"
                    && matches!(self.loc_of(u.uid), Some(Loc::Bf(_)))
                    && self.named_tag.get(&u.uid).is_some_and(|n| n == d.name)
            })
        {
            r.reason = "Fallen Feline named this spell".into();
            return r;
        }
        if let Some(bi) = from_hidden {
            match &self.bfs[bi].facedown {
                Some(f) if f.owner == pi => {
                    if f.turn >= self.turn_num {
                        r.reason = "Hidden this turn: playable from your next turn on".into();
                        return r;
                    }
                }
                _ => {
                    r.reason = "No card".into();
                    return r;
                }
            }
        }
        if d.ctype == CType::Unit {
            let mut locs: Vec<Dest> =
                if reacting { ambush_bfs.iter().map(|&i| Dest::Bf(i)).collect() } else { self.loc_options(pi) };
            if !reacting && sc.stats.iter().any(|s| matches!(s, script::Stat::PlayToOpenBf)) {
                for i in 0..self.bfs.len() {
                    if self.bfs[i].units.is_empty()
                        && !self.bfs[i].ctrl.is_some_and(|c| self.foe(pi, c))
                        && self.bf_open(pi, i)
                        && !locs.contains(&Dest::Bf(i))
                    {
                        locs.push(Dest::Bf(i));
                    }
                }
            }
            if !reacting {
                for &i in &ambush_bfs {
                    if !locs.contains(&Dest::Bf(i)) {
                        locs.push(Dest::Bf(i));
                    }
                }
            }
            if from_hidden.is_none() {
                let mut extra: Vec<Dest> = vec![];
                for s in &sc.stats {
                    if let script::Stat::ExtraPlayLocs(f) = s {
                        extra.extend(f(self, pi, card.id));
                    }
                }
                for (src, sid, ctrl, _) in self.listeners() {
                    if ctrl == pi {
                        for s in &def(sid).script.stats {
                            if let script::Stat::FriendlyPlayLocs(f) = s {
                                extra.extend(f(self, src, pi, card.id));
                            }
                        }
                    }
                }
                if self.players[pi].caress {
                    extra.extend((0..self.bfs.len()).map(Dest::Bf));
                }
                if d.has_tag("Dragon") {
                    if let Some(i) = self.bfs.iter().position(|b| def(b.id).name == "Dragon Roost") {
                        extra.push(Dest::Bf(i));
                    }
                }
                for l in extra {
                    if !locs.contains(&l) {
                        locs.push(l);
                    }
                }
            }
            for s in &sc.stats {
                if let script::Stat::OnlyPlayTo(f) = s {
                    locs.retain(|l| f(self, pi, *l));
                }
            }
            let warden = self.listeners().any(|(src, sid, ctrl, _)| {
                self.foe(pi, ctrl)
                    && ctrl < self.players.len()
                    && def(sid)
                        .script
                        .stats
                        .iter()
                        .any(|s| matches!(s, script::Stat::OppUnitsToBase(c) if self.cond(c, &self.obj_ctx(src))))
            });
            if warden {
                locs.retain(|l| *l == Dest::Base);
            }
            if let Some(bi) = from_hidden {
                locs = vec![if self.bfs[bi].ctrl == Some(pi) { Dest::Bf(bi) } else { Dest::Base }];
            }
            locs.retain(|l| !matches!(l, Dest::Bf(i) if def(self.bfs[*i].id).script.stats.iter().any(|s| matches!(s, script::Stat::NoPlayHere))));
            locs.retain(|l| !matches!((l, &self.showdown), (Dest::Bf(i), Some(sd)) if *i == sd.bf && !reacting && from_hidden.is_none()));
            if locs.is_empty() {
                r.reason = "Nowhere to play this".into();
                return r;
            }
            r.locs = Some(locs);
        }
        if d.ctype == CType::Gear && d.kw.deploy {
            let locs: Vec<Dest> = (0..self.bfs.len()).filter(|&i| self.bfs[i].ctrl == Some(pi)).map(Dest::Bf).collect();
            if locs.is_empty() {
                r.reason = "Deploy: play this to a battlefield you control".into();
                return r;
            }
            r.locs = Some(locs);
        }
        if sc.play.kill_friendly || sc.play.exhaust_friendly {
            let s: Vec<u32> = self
                .units()
                .iter()
                .filter(|u| {
                    u.ctrl == pi
                        && (!sc.play.exhaust_friendly || !u.exhausted)
                        && sc.play.sac_ok.is_none_or(|f| f(self, u.uid))
                })
                .map(|u| u.uid)
                .collect();
            if s.is_empty() {
                r.reason = if sc.play.kill_friendly {
                    "Needs a friendly unit to kill".into()
                } else {
                    "Needs a ready friendly unit to exhaust".into()
                };
                return r;
            }
            r.sac = Some(s);
        }
        if let Some(t0) = sc.targets.first() {
            let ctx = self.play_ctx(pi, card, from_hidden);
            let mut options = self.options_for(t0, &ctx);
            if let Some(bi) = from_hidden {
                if t0.f.kind != Kind::Spell && !t0.free_hidden {
                    options.retain(|&id| self.loc_of(id) == Some(Loc::Bf(bi)));
                }
            } // 811
            let n = sc.targets.iter().take_while(|t| format!("{:?}", t.f) == format!("{:?}", t0.f)).count().min(2);
            let min = if t0.optional { 0 } else { n };
            let empty = options.len() < min;
            r.tg = Some(TgInfo {
                n,
                min,
                options,
                prompt: format!("{}{}", t0.prompt, if from_hidden.is_some() { " (here only)" } else { "" }),
            });
            if empty && d.ctype == CType::Spell {
                r.reason = if from_hidden.is_some() {
                    "No valid targets at this battlefield".into()
                } else {
                    "No valid targets".into()
                };
                return r;
            }
            // later required choices (Facebreaker's enemy at the same battlefield, Riposte's spell) need options too
            // and only first choices that leave the later ones possible are offered (Switcheroo's other unit there)
            if d.ctype == CType::Spell && sc.targets.iter().skip(n).any(|t| !t.optional) {
                let o0 = r.tg.as_ref().unwrap().options.clone();
                // (the same hidden-card restriction dispatch applies, slot by slot: 811.1.d.4)
                let works = |o: u32| {
                    sc.targets.iter().skip(n).filter(|t| !t.optional).all(|tk| {
                        let mut c2 = ctx.clone();
                        c2.targets = vec![o; n];
                        self.options_for(tk, &c2).iter().any(|&x| {
                            x != o
                                && match from_hidden {
                                    Some(bi) if tk.f.kind != Kind::Spell && !tk.free_hidden => {
                                        self.loc_of(x) == Some(Loc::Bf(bi))
                                    }
                                    _ => true,
                                }
                        })
                    })
                };
                if o0.is_empty() {
                    if !works(0) {
                        r.reason = "No valid targets".into();
                        return r;
                    }
                } else {
                    let good: Vec<u32> = o0.into_iter().filter(|&o| works(o)).collect();
                    if good.is_empty() {
                        r.reason = "No valid targets".into();
                        return r;
                    }
                    if let Some(t) = r.tg.as_mut() {
                        t.options = good;
                    }
                }
            }
        }
        if from_hidden.is_some() {
            r.ok = true;
            r.free = true;
            // an optional extra Power/Energy cost can still be paid (Pyke, Dockside Butcher)
            if sc.play.extra_power > 0 || sc.play.extra_energy > 0 {
                let c = Cost {
                    energy: sc.play.extra_energy,
                    power: sc.play.extra_power,
                    dom: d.domain,
                    dom2: d.domains[1],
                    rainbow: 0,
                };
                r.can_discount = self.pay_plan(pi, &c).is_some();
                r.extra_label = Some("Pay the extra cost".into());
            }
            return r;
        }
        if from_trash {
            self.paying_from_hand.set(false);
        }
        let tcost = if from_trash { self.trash_cost(pi, card) } else { None };
        let c0 = if let Some(c) = tcost {
            c
        } else if from_trash && d.kw.flow.is_none() {
            self.base_cost(pi, card.id, false, false)
        } else if from_trash {
            let (e, p, a) = d.kw.flow.unwrap_or((0, 0, 0));
            let mut c = Cost { energy: e, power: p, dom: d.domain, dom2: d.domains[1], rainbow: a };
            self.apply_cost_mods(pi, card.id, &mut c);
            c
        } else {
            self.base_cost(pi, card.id, false, false)
        };
        self.paying_from_hand.set(true);
        let mut can0 = self.pay_plan(pi, &c0).is_some();
        // Dragon Roost: a Dragon played there costs [A][A] more unless it could go there anyway
        if let Some(locs) = r.locs.as_mut() {
            let mut c2 = c0.clone();
            c2.rainbow += 2;
            let roost_ok = self.pay_plan(pi, &c2).is_some();
            locs.retain(|l| roost_ok || !matches!(l, Dest::Bf(i) if def(self.bfs[*i].id).name == "Dragon Roost" && d.has_tag("Dragon") && self.bfs[*i].ctrl != Some(pi)));
            if locs.is_empty() {
                r.reason = "Not enough runes".into();
                return r;
            }
        }
        if !can0 && !from_trash {
            if let Some(locs) = r.locs.clone() {
                let here: Vec<Dest> = locs.into_iter().filter(|l| self.circle_discount(pi, card.id, *l)).collect();
                let mut c1 = c0.clone();
                c1.energy = (c1.energy - 1).max(0);
                if !here.is_empty() && self.pay_plan(pi, &c1).is_some() {
                    can0 = true;
                    r.locs = Some(here);
                }
            }
        }
        r.cost = Some(c0.clone());
        if (d.accelerate || (self.players[pi].next_accel && d.ctype == CType::Unit)) && !from_trash
            || (from_trash && d.ctype == CType::Unit && self.breacher(pi))
        {
            r.can_accel = self.pay_plan(pi, &self.base_cost(pi, card.id, false, true)).is_some();
        }
        let pm = &sc.play;
        if !from_trash {
            if pm.discard_extra > 0 {
                let others: Vec<u32> =
                    self.players[pi].hand.iter().filter(|c| c.uid != card.uid).map(|c| c.uid).collect();
                if others.len() as i32 >= pm.discard_extra {
                    r.can_discount = self.pay_plan(pi, &self.base_cost(pi, card.id, true, false)).is_some();
                    r.discard_opts = others;
                }
            } else if pm.extra_energy > 0 || pm.extra_power > 0 {
                r.can_discount = self.pay_plan(pi, &self.base_cost(pi, card.id, true, false)).is_some();
                r.extra_label = Some(format!(
                    "Pay the extra cost ({}{})",
                    if pm.extra_energy > 0 { format!("{} Energy ", pm.extra_energy) } else { String::new() },
                    if pm.extra_power > 0 { format!("{} Power", pm.extra_power) } else { String::new() }
                ));
            } else if pm.spend_buff_free {
                r.can_discount = self.units().iter().any(|u| u.ctrl == pi && u.buff);
                r.extra_label = Some("Spend a buff (play for free)".into());
            } else if let Some(x) = pm.extra {
                if (x.avail)(self, pi, card.id) {
                    let mut c = c0.clone();
                    (x.best)(self, pi, card.id, &mut c);
                    r.can_discount = self.pay_plan(pi, &c).is_some();
                    r.extra_label = Some(x.label.into());
                }
            } else if let Some(rc) = self.repeat_of(pi, card.id) {
                let mut c = c0.clone();
                self.add_repeat_cost(pi, card.id, &mut c, rc);
                r.can_discount = self.pay_plan(pi, &c).is_some();
                r.extra_label = Some("Repeat".into());
            }
        }
        let required = pm.extra.is_some_and(|x| x.required);
        if required && !r.can_discount {
            r.reason = format!("Can't pay the additional cost ({})", pm.extra.unwrap().label);
            return r;
        }
        if !can0 && !(r.can_discount && (pm.paid_discount > 0 || pm.extra.is_some())) {
            r.reason = "Not enough runes".into();
            return r;
        }
        r.must_discount = !can0 || required;
        r.ok = true;
        r
    }
    pub fn hide_info(&self, pi: usize, card: &Card) -> Result<Vec<usize>, String> {
        if !def(card.id).hidden {
            return Err("Not Hidden".into());
        }
        if !def(card.id).scripted {
            return Err("Not scripted yet".into());
        }
        if !self.is_open_main(pi) {
            return Err("Hide cards during your main phase".into());
        }
        if self.card_in_hand(pi, card.uid).is_none() {
            return Err("Not in hand".into());
        }
        let bfs: Vec<usize> = (0..self.bfs.len())
            .filter(|&i| {
                self.bfs[i].ctrl == Some(pi)
                    && (self.bfs[i].facedown.is_none() || (self.bfs[i].facedown2.is_none() && self.extra_hide(i)))
            })
            .collect();
        if bfs.is_empty() {
            return Err("Control a battlefield (with no hidden card) to hide".into());
        }
        if !self.players[pi].free_hide
            && self.pay_plan(pi, &Cost { rainbow: 1, ..Default::default() }).is_none()
            && !(self.teemo_hide(pi) && self.pay_plan(pi, &Cost { energy: 1, ..Default::default() }).is_some())
        {
            return Err("Need 1 rune to recycle".into());
        }
        Ok(bfs)
    }
    pub fn abilities_of(&self, uid: u32) -> Vec<AbEntry> {
        let Some((id, ctrl, _)) = self.obj(uid) else { return vec![] };
        let entry = |src: u32, sid: Cid, i: usize, a: &script::Act, borrowed: Option<&'static str>| AbEntry {
            payer: uid,
            src,
            src_id: sid,
            idx: i,
            borrowed,
            ab: AbInfo {
                label: a.label.to_string(),
                energy: a.cost.energy,
                exhaust: a.cost.exhaust,
                has_targets: !a.targets.is_empty(),
                harm: a.targets.first().is_some_and(|t| t.harm),
                mana: a.mana,
                recycle: a.cost.recycle_trash > 0 || a.cost.kill_self || a.cost.xp > 0,
                xp: a.cost.xp,
            },
        };
        let d = def(id);
        let gives_away = d.script.stats.iter().any(|s| {
            matches!(s, script::Stat::LegendGetsActs | script::Stat::AllLegendsGetActs | script::Stat::UnitsHereGetActs)
        });
        let mut out: Vec<AbEntry> = if gives_away {
            vec![]
        } else {
            d.script.acts.iter().enumerate().map(|(i, a)| entry(uid, id, i, a, None)).collect()
        };
        let is_legend = self.players.iter().any(|p| p.legend.uid == uid);
        for (src, sid, sctrl, sbf) in self.listeners() {
            let sd = def(sid);
            let give = sd.script.stats.iter().any(|s| match s {
                script::Stat::LegendGetsActs => is_legend && sctrl == ctrl && src != uid,
                script::Stat::AllLegendsGetActs => is_legend,
                script::Stat::UnitsHereGetActs => {
                    self.unit(uid).is_some() && sbf.is_some() && self.loc_of(uid) == sbf.map(Loc::Bf)
                }
                _ => false,
            });
            if give {
                for (i, a) in sd.script.acts.iter().enumerate() {
                    out.push(entry(src, sid, i, a, Some(sd.name)));
                }
            }
        }
        for &(u, sid, i) in &self.granted_acts {
            if u == uid {
                if let Some(a) = def(sid).script.acts.get(i) {
                    out.push(entry(uid, sid, AB_GRANTED + i, a, Some(def(sid).name)));
                }
            }
        }
        if let Some(c) = d.kw.equip {
            if self.gear(uid).is_some() {
                out.push(AbEntry {
                    payer: uid,
                    src: uid,
                    src_id: id,
                    idx: AB_EQUIP,
                    borrowed: None,
                    ab: AbInfo {
                        label: "Equip".into(),
                        energy: c.energy,
                        exhaust: false,
                        has_targets: true,
                        harm: false,
                        mana: false,
                        recycle: c.xp > 0,
                        xp: c.xp,
                    },
                });
            }
        }
        if let Some(c) = d.kw.empower {
            if !self.is_empowered(uid) || (d.name == "Kayle, Justified" && self.unit(uid).is_some_and(|u| u.emp_n < 3))
            {
                out.push(AbEntry {
                    payer: uid,
                    src: uid,
                    src_id: id,
                    idx: AB_EMPOWER,
                    borrowed: None,
                    ab: AbInfo {
                        label: "Empower".into(),
                        energy: c.energy,
                        exhaust: c.exhaust,
                        has_targets: false,
                        harm: false,
                        mana: false,
                        recycle: false,
                        xp: c.xp,
                    },
                });
            }
        }
        if d.name == "Heimerdinger, Inventor" {
            let p = &self.players[ctrl];
            let mut srcs: Vec<(u32, Cid)> = vec![(p.legend.uid, p.legend.id)];
            srcs.extend(p.gear.iter().map(|x| (x.uid, x.id)));
            srcs.extend(self.units().iter().filter(|u| u.ctrl == ctrl && u.uid != uid).map(|u| (u.uid, u.id)));
            for (s, sid) in srcs {
                for (i, a) in def(sid).script.acts.iter().enumerate() {
                    if a.cost.exhaust {
                        out.push(entry(s, sid, i, a, Some(def(sid).name)));
                    }
                }
            }
        }
        out
    }
    pub(crate) fn act_of(&self, src_id: Cid, idx: usize) -> Option<script::Act> {
        let d = def(src_id);
        match idx {
            AB_EQUIP => d.kw.equip.map(|c| script::Act {
                label: "Equip",
                cost: script::ACost { exhaust: false, ..c },
                eff: script::Eff::Attach(script::O::T(0)),
                timing: Timing::Normal,
                once_turn: false,
                targets: vec![script::tg(script::unit().friendly(), "Attach to which unit?", false)],
                cond: None,
                mana: false,
            }),
            AB_EMPOWER => d.kw.empower.map(|c| script::Act {
                label: "Empower",
                cost: c,
                eff: script::Eff::Empower(script::O::Me),
                timing: Timing::Normal,
                once_turn: false,
                targets: vec![],
                cond: None,
                mana: false,
            }),
            i if (AB_GRANTED..AB_GRANTED + 100).contains(&i) => d.script.acts.get(i - AB_GRANTED).cloned(),
            i => d.script.acts.get(i).cloned(),
        }
    }
    pub fn ability_info(&self, pi: usize, e: &AbEntry) -> Result<Option<TgInfo>, String> {
        let Some((_, ctrl, exh)) = self.obj(e.payer) else { return Err("Gone".into()) };
        if ctrl != pi {
            return Err("Not yours".into());
        }
        let Some(a) = self.act_of(e.src_id, e.idx) else { return Err("No such ability".into()) };
        if !self.timing_ok(pi, a.timing) {
            return Err(if a.timing == Timing::Normal {
                "Use this during your main phase (not in showdowns)".into()
            } else {
                "Not now".into()
            });
        } // 381
        if a.cost.exhaust && exh {
            return Err("Exhausted".into());
        }
        if a.once_turn && self.players[pi].once.contains(&(e.src, 2000 + e.idx as u32)) {
            return Err("Already used this turn".into());
        }
        let ctx = Ctx { pi, src: e.src, id: e.src_id, ..Default::default() };
        if let Some(c) = &a.cond {
            if !self.cond(c, &ctx) {
                return Err("Condition not met".into());
            }
        }
        self.paying_for.set(self.ability_spend(e.src));
        let cost = self.ability_cost(pi, e.src, e.src_id, e.idx, &a);
        if self.pay_plan(pi, &cost).is_none() && !(a.cost.exhaust_friendly && a.cost.energy == 0 && a.cost.power == 0) {
            // "[A] or exhaust a friendly unit": either cost works
            if !(e.idx == AB_EQUIP
                && a.cost.exhaust_friendly
                && self.units().iter().any(|u| u.ctrl == pi && !u.exhausted))
            {
                return Err("Not enough runes".into());
            }
        }
        if a.cost.exhaust_friendly
            && e.idx != AB_EQUIP
            && !self.units().iter().any(|u| u.ctrl == pi && !u.exhausted && !(u.uid == e.payer && a.cost.exhaust))
        {
            return Err("Needs a ready friendly unit to exhaust".into());
        }
        if self.players[pi].trash.len() < a.cost.recycle_trash {
            return Err("Trash is empty".into());
        }
        if self.players[pi].xp < a.cost.xp {
            return Err("Not enough XP".into());
        }
        if let Some(t) = a.targets.first() {
            let mut options = self.options_for(t, &ctx);
            if options.is_empty() {
                return Err("No valid targets".into());
            }
            // only targets that leave it payable: Hextech Gauntlets' cost depends on the unit, Deflect
            // adds to it, and Blade of the Ruined King needs another friendly unit to kill
            if !a.cost.exhaust_friendly {
                options.retain(|&x| self.pay_plan(pi, &self.ability_target_cost(pi, e, &cost, x)).is_some());
            }
            if options.is_empty() {
                return Err("Not enough runes".into());
            }
            if e.idx == AB_EQUIP && def(e.src_id).name == "Blade of the Ruined King" {
                options.retain(|&x| self.units().iter().any(|u| u.ctrl == pi && u.uid != x));
            }
            if options.is_empty() {
                return Err("Needs another friendly unit to kill".into());
            }
            return Ok(Some(TgInfo { n: 1, min: 1, options, prompt: t.prompt.into() }));
        }
        Ok(None)
    }
    /// An ability's cost once its target is known (the same for the offer and the payment).
    fn ability_target_cost(&self, pi: usize, e: &AbEntry, base: &Cost, t: u32) -> Cost {
        let mut c = base.clone();
        if e.idx == AB_EQUIP && def(e.src_id).name == "Hextech Gauntlets" {
            if let Some(u) = self.unit(t) {
                c.energy = (3 - self.might(u)).max(0);
            }
        }
        c.rainbow += self.deflect_tax(pi, t);
        c
    }
    pub fn can_move_to(&self, uid: u32, dest: Dest) -> bool {
        // 144.4
        let Some(loc) = self.loc_of(uid) else { return false };
        let Some(u) = self.unit(uid) else { return false };
        if u.no_move {
            return false;
        }
        if dest == Dest::Base && self.base_blocked(uid) {
            return false;
        }
        let anywhere = |i: usize| def(self.bfs[i].id).name == "Baron Pit";
        match (loc, dest) {
            (Loc::Bf(_), Dest::Base) => true,
            (Loc::Base(_), Dest::Base) => false,
            (Loc::Base(_), Dest::Bf(i)) => i < self.bfs.len() && self.bf_open(u.ctrl, i),
            (Loc::Bf(a), Dest::Bf(b)) => {
                a != b && b < self.bfs.len() && (self.ganking(u) || anywhere(b)) && self.bf_open(u.ctrl, b)
            }
        }
    }
    /// Something stops this unit moving to base (Vilemaw's Lair, Minotaur Reckoner, Determined Sentry).
    pub fn base_blocked(&self, uid: u32) -> bool {
        let Some(u) = self.unit(uid) else { return false };
        if def(u.id).name == "Determined Sentry" {
            return true;
        }
        if self.units().iter().any(|v| def(v.id).name == "Minotaur Reckoner") {
            return true;
        }
        matches!(self.loc_of(uid), Some(Loc::Bf(i)) if def(self.bfs[i].id).name == "Vilemaw's Lair")
    }
    /// Extra Power an opponent pays to move `n` units to a battlefield (Gravity Field, Mageseeker Investigator).
    pub fn move_tax(&self, pi: usize, n: usize, dest: Dest) -> Cost {
        let Dest::Bf(bi) = dest else { return Cost::default() };
        let mut c = Cost::default();
        if self
            .opps(pi)
            .iter()
            .any(|&o| self.players[o].gear.iter().any(|x| x.at == Some(bi) && def(x.id).name == "Gravity Field"))
        {
            c.energy += 1;
            c.rainbow += 1;
        }
        let inv = self.bfs[bi]
            .units
            .iter()
            .filter(|u| self.foe(pi, u.ctrl) && def(u.id).name == "Mageseeker Investigator")
            .count();
        if inv > 0 && n > 1 {
            c.rainbow += (n as i32 - 1) * inv as i32;
        }
        c
    }
    pub fn movable_units(&self, pi: usize) -> Vec<u32> {
        if !self.is_open_main(pi) {
            return vec![];
        }
        self.units().iter().filter(|u| u.ctrl == pi && !u.exhausted && !u.no_move).map(|u| u.uid).collect()
    }

    // ------------------------------------------------------------------ choices (replay)
    fn auto_answer(&self, req: &Req) -> Option<Ans> {
        match req {
            Req::Discard { p, n, .. } if self.players[*p].hand.len() <= *n => {
                Some(Ans::Cards(self.players[*p].hand.iter().map(|c| c.uid).collect()))
            }
            Req::PickUnit { options, .. } if options.is_empty() => Some(Ans::Uid(None)),
            Req::PickUnit { options, optional: false, .. } if options.len() == 1 => Some(Ans::Uid(Some(options[0]))),
            Req::PickCard { options, .. } if options.is_empty() => Some(Ans::Uid(None)),
            Req::PickCard { options, optional: false, .. } if options.len() == 1 => Some(Ans::Uid(Some(options[0]))),
            Req::PickLoc { options, .. } if options.len() == 1 => Some(Ans::Loc(options[0])),
            Req::Mode { options, .. } if options.len() == 1 => Some(Ans::Mode(0)),
            _ => None,
        }
    }
    pub fn sanitize(&self, req: &Req, a: Ans) -> Ans {
        match req {
            Req::Discard { p, n, .. } => {
                let hand = &self.players[*p].hand;
                let mut ids: Vec<u32> = if let Ans::Cards(v) = a { v } else { vec![] };
                ids.dedup();
                ids.retain(|id| hand.iter().any(|c| c.uid == *id));
                if ids.len() != *n {
                    ids = hand.iter().take(*n).map(|c| c.uid).collect();
                }
                Ans::Cards(ids)
            }
            Req::YesNo { .. } => Ans::Bool(matches!(a, Ans::Bool(true))),
            Req::PickUnit { options, optional, .. } => match a {
                Ans::Uid(Some(x)) if options.contains(&x) => Ans::Uid(Some(x)),
                _ => Ans::Uid(if *optional { None } else { options.first().copied() }),
            },
            Req::PickCard { options, optional, .. } => match a {
                Ans::Uid(Some(x)) if options.contains(&x) => Ans::Uid(Some(x)),
                _ if *optional => Ans::Uid(None),
                _ => Ans::Uid(options.first().copied()),
            },
            Req::PickLoc { options, .. } => match a {
                Ans::Loc(d) if options.contains(&d) => Ans::Loc(d),
                _ => Ans::Loc(options[0]),
            },
            Req::Assign { list, total, .. } => match a {
                Ans::Assign(m) if assign_error(list, *total, &m).is_none() => Ans::Assign(m),
                _ => Ans::Assign(auto_assign(list, *total)),
            },
            Req::Mode { options, .. } => match a {
                Ans::Mode(i) if i < options.len() => Ans::Mode(i),
                _ => Ans::Mode(0),
            },
        }
    }
    pub(crate) fn ask(&mut self, req: Req) -> R<Ans> {
        if let Some(a) = self.auto_answer(&req) {
            return Ok(a);
        }
        if self.replay_idx < self.replay.len() {
            let a = self.replay[self.replay_idx].clone();
            self.replay_idx += 1;
            return Ok(self.sanitize(&req, a));
        }
        Err(Stop::Need(req))
    }
    pub fn pending_req(&self) -> Option<&Req> {
        self.pending.as_ref().map(|p| &p.req)
    }

    /// Perform an action. Returns an error message if it's illegal (state unchanged).
    pub fn dispatch(&mut self, pi: usize, action: Action) -> Result<(), String> {
        if self.winner.is_some() {
            return Err("Game over".into());
        }
        self.trash_taken.clear();
        self.ask_src = None;
        if action == Action::Concede {
            // any time: a half-finished action (anyone's) is undone first, then the player leaves
            if self.out.get(pi).copied().unwrap_or(true) {
                return Err("Already out".into());
            }
            let rec = std::mem::take(&mut self.rec);
            if let Some(p) = self.pending.take() {
                *self = (*p.snapshot).clone();
            }
            let r = self.concede_now(pi);
            self.rec = rec;
            self.rec.push(crate::replay::Input::Act { p: pi, a: action });
            return match r {
                Ok(()) | Err(Stop::Win) => Ok(()),
                Err(Stop::Illegal(m)) => Err(m),
                Err(Stop::Need(req)) => {
                    self.pending = Some(Box::new(Pending {
                        snapshot: Box::new(self.clone()),
                        player: self.active,
                        action: Action::Pass,
                        answers: vec![],
                        req,
                    }));
                    Ok(())
                }
            };
        }
        if self.pending.is_some() {
            return Err("Answer the prompt first".into());
        }
        self.paying_for.set(None);
        self.spell_by = None;
        let snap = Box::new(self.clone());
        let rec = std::mem::take(&mut self.rec);
        let r = self.run(snap, pi, action.clone(), vec![]);
        self.rec = rec;
        if r.is_ok() {
            self.rec.push(crate::replay::Input::Act { p: pi, a: action });
        }
        r
    }
    /// Answer the pending choice.
    pub fn answer(&mut self, pi: usize, a: Ans) -> Result<(), String> {
        let Some(p) = self.pending.take() else { return Err("No prompt".into()) };
        if p.req.player() != pi {
            self.pending = Some(p);
            return Err("Not your prompt".into());
        }
        let Pending { snapshot, player, action, mut answers, req } = *p;
        // recorded even when the action then turns out illegal: the prompt is gone either way
        self.rec.push(crate::replay::Input::Ans { p: pi, a: a.clone() });
        let a = self.sanitize(&req, a);
        answers.push(a);
        let rec = std::mem::take(&mut self.rec);
        let r = self.run(snapshot, player, action, answers);
        self.rec = rec;
        r
    }
    fn run(&mut self, snap: Box<Game>, pi: usize, action: Action, answers: Vec<Ans>) -> Result<(), String> {
        let mut g = (*snap).clone();
        g.replay = answers.clone();
        g.replay_idx = 0;
        let r = g.handle(pi, &action);
        g.replay.clear();
        g.replay_idx = 0;
        match r {
            Ok(()) | Err(Stop::Win) => {
                *self = g;
                Ok(())
            }
            Err(Stop::Illegal(m)) => Err(m),
            Err(Stop::Need(req)) => {
                g.pending = Some(Box::new(Pending { snapshot: snap, player: pi, action, answers, req }));
                *self = g;
                Ok(())
            }
        }
    }

    // ------------------------------------------------------------------ core game actions
    pub(crate) fn draw(&mut self, pi: usize, n: usize) {
        for _ in 0..n {
            if !self.burn_out_if_empty(pi) {
                return;
            }
            let c = self.players[pi].deck.remove(0);
            self.players[pi].hand.push(c);
            self.fx(FxKind::Draw(pi));
            self.players[pi].drawn += 1;
            if self.players[pi].drawn == 2 {
                self.fire(When::YouDrawSecond, pi, None, None, 0);
            }
            if self.players[pi].hand.len() >= 10 {
                if let Some(z) =
                    self.players[pi].gear.iter().find(|x| def(x.id).name == "Zero Point Inflection").map(|x| x.uid)
                {
                    let all: Vec<u32> = self.players[pi].hand.iter().map(|c| c.uid).collect();
                    self.discard_specific(pi, &all);
                    self.kill_gear(z);
                    let o = self.trailing_foe(pi);
                    self.add_points(o, 1);
                    let s = self.sv(o, "score");
                    self.log(Some(pi), format!("Zero Point Inflection overloads: hand discarded, {s} 1"));
                    return;
                }
            }
        }
    }
    /// Before moving a card off an empty Main Deck: burn out (432.1). With an empty trash too, each
    /// further attempt burns out again until an opponent can win (432.3). True if a card is there now.
    pub(crate) fn burn_out_if_empty(&mut self, pi: usize) -> bool {
        for _ in 0..64 {
            if !self.players[pi].deck.is_empty() {
                return true;
            }
            // someone can win now (432.3.c): stop
            let v = self.victory();
            if self.opps(pi).iter().any(|&o| {
                self.players[o].points >= v
                    && self.live().iter().all(|&x| !self.foe(o, x) || self.players[x].points < self.players[o].points)
            }) {
                return false;
            }
            self.burn_out(pi);
        }
        !self.players[pi].deck.is_empty()
    }
    fn burn_out(&mut self, pi: usize) {
        // 432.2
        let mut t = std::mem::take(&mut self.players[pi].trash);
        self.shuffle_cards(&mut t);
        self.players[pi].deck = t;
        // 432.2.c: the player chooses an opponent to gain the point; given here to the one furthest from winning
        let o = self.trailing_foe(pi);
        self.add_points(o, 1);
        let (a, b) = (self.sv(pi, "burn"), self.sv(o, "gain"));
        self.log(Some(pi), format!("{a} out: trash recycled into deck, {b} 1 point."));
    }
    pub(crate) fn discard_n(&mut self, pi: usize, n: usize, prompt: &str) -> R<Vec<Card>> {
        if self.players[pi].hand.is_empty() || n == 0 {
            return Ok(vec![]);
        }
        let k = n.min(self.players[pi].hand.len());
        let Ans::Cards(ids) = self.ask(Req::Discard { p: pi, n: k, prompt: prompt.into() })? else { unreachable!() };
        Ok(self.discard_specific(pi, &ids))
    }
    pub(crate) fn discard_specific(&mut self, pi: usize, ids: &[u32]) -> Vec<Card> {
        let mut cards = vec![];
        for id in ids {
            if let Some(i) = self.players[pi].hand.iter().position(|c| c.uid == *id) {
                let c = self.players[pi].hand.remove(i);
                self.players[pi].trash.push(c.clone());
                self.players[pi].discarded += 1;
                cards.push(c);
            }
        }
        if !cards.is_empty() {
            let names: Vec<&str> = cards.iter().map(|c| def(c.id).name).collect();
            let s = self.sv(pi, "discard");
            self.log(Some(pi), format!("{s} {}", names.join(", ")));
        }
        for c in &cards {
            // 423.1.b
            self.fire_card(When::Discarded, pi, c.id, c.uid, None);
            self.fire(When::YouDiscard, pi, Some(c.uid), None, 0);
        }
        cards
    }
    /// Cards revealed from `owner`'s Main Deck (not just looked at): Undertitan adds [2] to its owner's pool.
    pub(crate) fn revealed(&mut self, owner: usize, cards: &[Card]) {
        for c in cards {
            if def(c.id).name == "Undertitan" {
                self.players[owner].pool_e += 2;
                self.log(Some(owner), "Undertitan is revealed: add 2 Energy");
            }
        }
    }
    pub(crate) fn contest(&mut self, ctrl: usize, bi: usize) {
        let b = &mut self.bfs[bi];
        if b.ctrl != Some(ctrl) && b.contested.is_none() {
            b.contested = Some(ctrl);
        }
    } // 190.3.a
    pub(crate) fn enter_unit(&mut self, pi: usize, card: &Card, dest: Dest, ready: bool, temporary: bool) -> u32 {
        let ready = ready
            || self.enters_ready(pi, card.id, dest)
            || self.units().iter().any(|u| def(u.id).name == "Firebrand Raider" && u.uid != card.uid);
        let temporary = temporary || def(card.id).kw.temporary;
        let u = Unit {
            uid: card.uid,
            id: card.id,
            owner: pi,
            ctrl: pi,
            exhausted: !ready,
            damage: 0,
            buff: false,
            temp: 0,
            minus: 0,
            stunned: false,
            temporary,
            moves: 0,
            copy: false,
            emp_n: 0,
            orig_id: None,
            kws: vec![],
            empowered: false,
            set_might: None,
            no_move: false,
            perm: 0,
        };
        // a battlefield closed to this player (combat between two others there): base instead
        let dest = match dest {
            Dest::Bf(i) if !self.bf_open(pi, i) => Dest::Base,
            d => d,
        };
        self.put_unit(u, dest);
        if let Dest::Bf(i) = dest {
            self.contest(pi, i);
        }
        self.fx(FxKind::Enter(card.uid));
        card.uid
    }
    pub(crate) fn token(&mut self, pi: usize, id: Cid, dest: Dest, ready: bool, temporary: bool) -> u32 {
        let mut id = id;
        if def(id).ctype == CType::Unit
            && def(id).name != "Mech"
            && def(id).might < 3
            && self.units().iter().any(|u| {
                u.ctrl == pi
                    && def(u.id).name == "Heimerdinger, Academy Instructor"
                    && matches!(self.loc_of(u.uid), Some(Loc::Bf(_)))
            })
        {
            id = Cid::named("Mech");
            self.log(Some(pi), "Heimerdinger: a Mech is played instead");
        }
        if def(id).ctype == CType::Unit {
            if let Some(z) = self
                .units()
                .iter()
                .find(|u| {
                    u.ctrl == pi
                        && def(u.id).name == "Zilean, Time Mage"
                        && matches!(self.loc_of(u.uid), Some(Loc::Bf(_)))
                        && !self.players[pi].once.contains(&(u.uid, 6600))
                })
                .map(|u| u.uid)
            {
                self.players[pi].once.push((z, 6600));
                self.log(Some(pi), "Zilean: an extra copy of the token");
                self.token(pi, id, dest, ready, temporary);
            }
        }
        let c = Card { uid: self.uid(), id };
        if def(id).ctype == CType::Gear {
            let at = match dest {
                Dest::Bf(i) => Some(i),
                Dest::Base => None,
            };
            self.players[pi].gear.push(Gear {
                uid: c.uid,
                id,
                owner: pi,
                ctrl: pi,
                exhausted: !ready,
                temporary,
                attached: None,
                at,
                empowered: false,
            });
        } else {
            let ready =
                ready || self.units().iter().any(|u| u.ctrl == pi && def(u.id).name == "Renata Glasc, Industrialist");
            self.enter_unit(pi, &c, dest, ready, temporary);
            if def(id).name == "Sand Soldier" && def(self.players[pi].legend.id).name == "Azir, Emperor of the Sands" {
                self.trig(
                    pi,
                    "Sand Soldier (Weaponmaster)",
                    Trig::Ab { src: c.uid, id, idx: usize::MAX - 2, it: None, bf: None, x: 0 },
                );
            }
        }
        let w = match dest {
            Dest::Base => " in base".to_string(),
            Dest::Bf(i) => format!(" at {}", self.bf_name(i)),
        };
        let s = self.sv(pi, "play");
        self.log(Some(pi), format!("{s} a {} token{w}", def(id).name));
        c.uid
    }
    pub(crate) fn pick_loc(&mut self, pi: usize, options: Vec<Dest>, prompt: &str) -> R<Dest> {
        if options.is_empty() {
            return Ok(Dest::Base);
        }
        let Ans::Loc(d) = self.ask(Req::PickLoc { p: pi, options, prompt: prompt.into() })? else { unreachable!() };
        Ok(d)
    }
    pub(crate) fn trig(&mut self, pi: usize, name: &str, t: Trig) {
        self.trig_q.push((pi, name.to_string(), t));
    }
    /// A unit or gear was played: its own play triggers, Vision, then "when you play a card" listeners.
    pub(crate) fn queue_play_triggers(&mut self, pi: usize, card: &Card, dest: Dest, from_hidden: bool) {
        let d = def(card.id);
        self.fire(When::Play, pi, Some(card.uid), None, 0);
        if let Dest::Bf(i) = dest {
            self.fire(When::PlayToBf, pi, Some(card.uid), Some(i), 0);
            self.fire(When::PlayHere, pi, Some(card.uid), Some(i), 0);
        }
        if from_hidden {
            self.fire(When::PlayFromHidden, pi, Some(card.uid), None, 0);
        }
        let mut vis = d.kw.vision;
        if d.ctype == CType::Unit {
            vis += self
                .units()
                .iter()
                .filter(|u| u.ctrl == pi && u.uid != card.uid && def(u.id).name == "Gemcraft Seer")
                .count() as i32;
            if (d.name == "Mech" || d.has_tag("Mech"))
                && self.units().iter().any(|u| u.ctrl == pi && def(u.id).name == "Forecaster")
            {
                vis += 1;
            }
            vis = vis.min(1.max(d.kw.vision));
        }
        for _ in 0..vis {
            self.trig(pi, &format!("{} (Vision)", d.name), Trig::Vision);
        }
        self.emit_card_played(pi, card.id, card.uid, from_hidden);
    }
    pub(crate) fn emit_card_played(&mut self, pi: usize, id: Cid, uid: u32, from_hidden: bool) {
        let d = def(id);
        self.fire(When::YouPlayAny, pi, Some(uid), None, 0);
        if d.ctype == CType::Spell {
            self.players[pi].spells_played += 1;
        }
        if d.ctype == CType::Spell {
            self.fire(When::YouPlaySpell, pi, Some(uid), None, 0);
            self.fire(When::OppPlaysSpell, pi, Some(uid), None, 0);
        }
        if d.ctype == CType::Unit && self.players[pi].rally {
            self.buff_unit(pi, uid);
        }
        if d.ctype == CType::Unit && self.players[pi].caress {
            self.players[pi].caress = false;
            self.buff_unit(pi, uid);
        }
        if d.ctype == CType::Unit && self.players[pi].next_buff {
            self.players[pi].next_buff = false;
            self.buff_unit(pi, uid);
        }
        if d.ctype == CType::Unit && self.players[pi].fanfare > 0 {
            self.players[pi].fanfare -= 1;
            self.draw(pi, 1);
            self.log(Some(pi), "Fanfare: draw 1");
        }
        if d.ctype == CType::Unit && self.players[pi].ekko {
            self.players[pi].ekko = false;
            self.players[pi].doomed.push(uid);
        }
        if d.ctype == CType::Spell {
            self.players[pi].next_spell_less = 0;
            self.players[pi].repeat_next = false;
        }
        if !d.token {
            self.players[pi].played_kinds |= match d.ctype {
                CType::Unit => 1,
                CType::Gear => 2,
                CType::Spell => 4,
                _ => 0,
            };
        }
        if d.ctype == CType::Gear {
            self.fire(When::OppPlaysGear, pi, Some(uid), None, 0);
        }
        if d.ctype == CType::Unit {
            self.fire(When::YouPlayUnit, pi, Some(uid), None, 0);
            self.fire(When::OppPlaysUnit, pi, Some(uid), None, 0);
        }
        if from_hidden {
            self.fire(When::YouPlayHidden, pi, Some(uid), None, 0);
        }
        if self.active != pi {
            self.fire(When::YouPlayOnOppTurn, pi, Some(uid), None, 0);
        }
    }
    /// Ask a player to choose a card by uid. Cards are looked up in every zone, then in `extra`
    /// (cards an effect is looking at).
    pub(crate) fn ask_card(
        &mut self,
        p: usize,
        options: Vec<u32>,
        optional: bool,
        prompt: impl Into<String>,
        extra: &[Card],
    ) -> R<Ans> {
        let cards: Vec<Cid> = options
            .iter()
            .map(|&u| self.find_card(u).or_else(|| extra.iter().find(|c| c.uid == u).map(|c| c.id)).unwrap_or(Cid(0)))
            .collect();
        self.ask(Req::PickCard { p, options, cards, optional, prompt: prompt.into() })
    }
    /// The card with this uid in any hidden or public zone.
    pub fn find_card(&self, uid: u32) -> Option<Cid> {
        for p in &self.players {
            for z in [&p.hand, &p.trash, &p.deck, &p.banished] {
                if let Some(c) = z.iter().find(|c| c.uid == uid) {
                    return Some(c.id);
                }
            }
        }
        self.obj(uid).map(|o| o.0)
    }
    /// LeBlanc, Everywhere at Once: your Temporary effects at her battlefield don't trigger.
    fn leblanc_here(&self, u: &Unit) -> bool {
        let Some(l @ Loc::Bf(_)) = self.loc_of(u.uid) else { return false };
        self.units().iter().any(|v| {
            v.ctrl == u.ctrl && self.loc_of(v.uid) == Some(l) && def(v.id).name == "LeBlanc, Everywhere at Once"
        })
    }
    pub(crate) fn play_unit_from_effect(&mut self, pi: usize, card: &Card, dest: Dest) {
        let mut r = self.players[pi].units_ready;
        if !r && self.breacher(pi) {
            let d = def(card.id);
            let c = Cost { energy: 1, power: 1, dom: d.domain, dom2: d.domains[1], rainbow: 0 };
            if let Some(plan) = self.pay_plan(pi, &c) {
                self.apply_pay(pi, &plan);
                r = true;
                self.log(Some(pi), format!("Rek'Sai, Breacher: {} is accelerated", d.name));
            }
        }
        self.enter_unit(pi, card, dest, r, false);
        self.players[pi].played += 1;
        self.queue_play_triggers(pi, card, dest, false);
    }
    /// Kill a unit as an effect would (for tests and tools).
    #[doc(hidden)]
    pub fn debug_kill(&mut self, uid: u32) {
        self.kill_unit(uid);
        let _ = self.state_cleanup();
        self.flush_triggers();
    }
    pub(crate) fn kill_unit(&mut self, uid: u32) {
        // 429
        let snap = self.unit(uid).map(|u| (self.might(u), self.mighty(u), u.empowered));
        let Some((u, loc)) = self.take_unit(uid) else { return };
        let d = def(u.id);
        let bf = match loc {
            Loc::Bf(i) => Some(i),
            _ => None,
        };
        if let Some((m, mighty, emp)) = snap {
            let beginning = self.active == u.ctrl && matches!(self.step, Step::Start | Step::Scoring);
            self.dead.insert(
                uid,
                Dead {
                    id: u.id,
                    ctrl: u.ctrl,
                    bf,
                    stunned: u.stunned,
                    buff: u.buff,
                    mighty,
                    empowered: emp,
                    might: m,
                    by_spell: self.spell_by,
                    beginning,
                    token: u.is_token(),
                },
            );
        }
        self.log(Some(u.ctrl), format!("{} dies", d.name));
        self.fx(FxKind::Die { uid: u.uid, name: d.name, pi: u.ctrl });
        // attached equipment stays on the board, unattached (716)
        for p in self.players.iter_mut() {
            for g in p.gear.iter_mut() {
                if g.attached == Some(uid) {
                    g.attached = None;
                    g.at = None;
                }
            }
        }
        let smite = self.players.iter().any(|p| p.banish_on_death.contains(&uid));
        let drive = self
            .players
            .iter()
            .flat_map(|p| p.gear.iter())
            .find(|x| x.attached == Some(uid) && def(x.id).name == "The Zero Drive")
            .map(|x| x.uid);
        if !u.is_token() {
            let card = Card { uid: u.uid, id: u.orig_id.unwrap_or(u.id) };
            if smite {
                self.log(Some(u.ctrl), format!("{} is banished instead (Smite)", d.name));
                self.players[u.owner].banished.push(card);
            } else if let Some(z) = drive {
                self.log(Some(u.ctrl), format!("{} is banished with The Zero Drive", d.name));
                self.held.entry(z).or_default().push(card);
            } else {
                self.players[u.owner].trash.push(card);
            }
        }
        for (holder, gid) in std::mem::take(&mut self.borrowed_gear) {
            if holder != uid {
                self.borrowed_gear.push((holder, gid));
                continue;
            }
            for p in 0..self.players.len() {
                if let Some(i) = self.players[p].gear.iter().position(|x| x.uid == gid) {
                    let mut e = self.players[p].gear.remove(i);
                    let o = e.owner;
                    e.ctrl = o;
                    e.attached = None;
                    e.at = None;
                    self.players[o].gear.push(e);
                    self.log(Some(o), "Akshan is gone: the gear returns");
                }
            }
        }
        self.players[u.ctrl].deaths += 1;
        self.fire_card(When::Die, u.ctrl, u.id, u.uid, bf);
        self.fire(When::FriendlyDies, u.ctrl, Some(u.uid), bf, u.id.0 as i32);
        self.fire(When::EnemyDies, u.ctrl, Some(u.uid), bf, u.id.0 as i32);
        for p in 0..self.players.len() {
            if let Some(i) = self.players[p].death_channel.iter().position(|&x| x == uid) {
                self.players[p].death_channel.remove(i);
                self.channel(p, 1, true);
            }
        }
        for p in 0..self.players.len() {
            if let Some(i) = self.players[p].death_gold.iter().position(|&x| x == uid) {
                self.players[p].death_gold.remove(i);
                self.token(p, Cid::named("Gold"), Dest::Base, false, false);
            }
        }
    }
    pub(crate) fn kill_gear(&mut self, uid: u32) {
        for pi in 0..self.players.len() {
            if let Some(i) = self.players[pi].gear.iter().position(|x| x.uid == uid) {
                let x = self.players[pi].gear.remove(i);
                self.players[pi].gear_deaths += 1;
                if !def(x.id).token {
                    self.players[x.owner].trash.push(Card { uid: x.uid, id: x.id });
                }
                if def(x.id).name != "Gold" {
                    self.log(Some(pi), format!("{} is killed", def(x.id).name));
                }
                self.fire_card(When::Killed, pi, x.id, x.uid, x.at);
                self.fire_card(When::Die, pi, x.id, x.uid, x.at);
                self.fire(When::FriendlyGearDies, pi, Some(x.uid), x.at, x.id.0 as i32);
                return;
            }
        }
    }
    pub(crate) fn bounce(&mut self, uid: u32) {
        if let Some((u, loc)) = self.take_unit(uid) {
            if let Loc::Bf(b) = loc {
                self.fire(When::BouncedHere, u.owner, Some(uid), Some(b), 0);
            }
            for p in self.players.iter_mut() {
                for g in p.gear.iter_mut() {
                    if g.attached == Some(uid) {
                        g.attached = None;
                    }
                }
            }
            if !u.is_token() {
                self.players[u.owner].hand.push(Card { uid: u.uid, id: u.orig_id.unwrap_or(u.id) });
            }
            self.log(Some(u.ctrl), format!("{} returns to its owner's hand", def(u.id).name));
            return;
        }
        for pi in 0..self.players.len() {
            if let Some(i) = self.players[pi].gear.iter().position(|x| x.uid == uid) {
                let x = self.players[pi].gear.remove(i);
                if !def(x.id).token {
                    self.players[x.owner].hand.push(Card { uid: x.uid, id: x.id });
                }
                self.log(Some(pi), format!("{} returns to its owner's hand", def(x.id).name));
                return;
            }
        }
    }
    pub(crate) fn move_unit(&mut self, uid: u32, dest: Dest) {
        // a Move (421)
        if dest == Dest::Base && self.base_blocked(uid) {
            let n = self.name_of(uid);
            self.log(None, format!("{n} can't move to base"));
            return;
        }
        let Some((mut u, from)) = self.take_unit(uid) else { return };
        let origin = match from {
            Loc::Bf(i) => i as i32 + 1,
            _ => 0,
        };
        u.moves += 1;
        let ctrl = u.ctrl;
        let dest = match dest {
            Dest::Bf(i) if !self.bf_open(ctrl, i) => Dest::Base,
            d => d,
        };
        self.put_unit(u, dest);
        if let Dest::Bf(i) = dest {
            self.contest(ctrl, i);
        }
        let bf = match dest {
            Dest::Bf(i) => Some(i),
            _ => None,
        };
        self.fire(When::Move, ctrl, Some(uid), bf, origin);
        if origin > 0 {
            self.fire(When::MoveFromHere, ctrl, Some(uid), Some((origin - 1) as usize), origin);
        }
        self.fire(When::FriendlyMoves, ctrl, Some(uid), bf, origin);
        self.fire(When::EnemyMoves, ctrl, Some(uid), bf, origin);
        if let Some(m) = self.mover {
            if m != ctrl {
                self.fire(When::YouMoveEnemy, m, Some(uid), bf, origin);
            }
        }
        if bf.is_some() {
            self.fire(When::MoveToBf, ctrl, Some(uid), bf, 0);
        }
    }
    pub(crate) fn recall(&mut self, uid: u32) {
        if let Some((u, _)) = self.take_unit(uid) {
            self.put_unit(u, Dest::Base);
        }
    } // 457: not a Move
    pub(crate) fn deal_damage(&mut self, uid: u32, n: i32) {
        if n <= 0 {
            return;
        }
        if self.unit(uid).is_some_and(|u| u.moves >= 2 && def(u.id).name == "Kayn, Unleashed") {
            return;
        }
        let mut n = n;
        if self.double_dmg.contains(&uid) {
            n *= 2;
        }
        for p in 0..self.players.len() {
            if let Some(i) = self.players[p].ward.iter().position(|x| x.0 == uid) {
                let (_, w) = self.players[p].ward.remove(i);
                let stop = w.min(n);
                n -= stop;
                let nm = self.name_of(uid);
                self.log(Some(p), format!("{stop} damage to {nm} is prevented"));
                if w > stop {
                    self.players[p].ward.push((uid, w - stop));
                }
                if n <= 0 {
                    return;
                }
            }
        }
        if self
            .unit(uid)
            .is_some_and(|u| def(u.id).name == "Ambessa, The Wolf" && u.empowered && self.role_of(u, None).is_none())
        {
            return;
        }
        let decree = self.players.iter().any(|p| p.decree) || self.players.iter().any(|p| p.guillotine.contains(&uid));
        if let Some(u) = self.unit_mut(uid) {
            u.damage += n;
            if decree {
                u.damage += 1000;
            }
            self.fx(FxKind::Dmg(uid, n));
        }
    }
    pub(crate) fn predict(&mut self, pi: usize, n: usize) -> R<()> {
        // 437
        self.nocturne(pi)?;
        let mut recycled = false;
        for k in 0..n.max(1) {
            let Some(top) = self.players[pi].deck.get(k).cloned() else { return Ok(()) };
            let yes = matches!(
                self.ask(Req::YesNo {
                    p: pi,
                    prompt: format!("Predict: {} is on top of your deck. Recycle it to the bottom?", def(top.id).name),
                    card: Some(top.id),
                    ai: def(top.id).energy >= 7
                })?,
                Ans::Bool(true)
            );
            if yes {
                if let Some(i) = self.players[pi].deck.iter().position(|c| c.uid == top.uid) {
                    let c = self.players[pi].deck.remove(i);
                    self.players[pi].deck.push(c);
                    recycled = true;
                    let s = self.sv(pi, "recycle");
                    self.log(Some(pi), format!("{s} their top card"));
                }
            }
        }
        if recycled {
            self.fire(When::YouRecycleCard, pi, None, None, 0);
        }
        Ok(())
    }

    // ------------------------------------------------------------------ cleanup (323) & flow
    pub(crate) fn check_win(&mut self) -> R<()> {
        // 194.2: at least the Victory Score and more than every opponent (2v2: teammates share points)
        let live = self.live();
        for &pi in &live {
            let pts = self.players[pi].points;
            if pts >= self.victory() && live.iter().all(|&o| !self.foe(pi, o) || self.players[o].points < pts) {
                let who = match self.ally(pi) {
                    Some(a) if self.mode == Mode::Duo => {
                        format!("{} and {}", self.players[pi].name, self.players[a].name)
                    }
                    _ => self.players[pi].name.clone(),
                };
                return self.set_win(pi, format!("{who} reached {pts} points"));
            }
        }
        // 195: the only player (or team) left
        if self.mode.multi() {
            if let Some(&w) = live.first() {
                if live.iter().all(|&o| self.same_team(o, w)) {
                    return self.set_win(w, "the last left in the game".into());
                }
            }
        }
        Ok(())
    }
    pub(crate) fn set_win(&mut self, pi: usize, why: String) -> R<()> {
        self.winner = Some(pi);
        let s = self.sv(pi, "win");
        self.log(Some(pi), format!("🏆 {s}! ({why})"));
        self.win_reason = why;
        Err(Stop::Win)
    }
    fn flush_triggers(&mut self) {
        if self.trig_q.is_empty() {
            return;
        }
        let q = std::mem::take(&mut self.trig_q);
        if self.chain.is_empty() {
            self.chain_starter = Some(Starter::Trigger);
        }
        // 383.3.d.1: the turn player's first; in a combat the attacker's first (466.2.d.1)
        let act = match &self.showdown {
            Some(sd) if sd.combat => sd.att,
            _ => self.active,
        };
        let ordered: Vec<_> = q.iter().filter(|t| t.0 == act).chain(q.iter().filter(|t| t.0 != act)).cloned().collect();
        for (pi, name, t) in ordered {
            let id = self.uid();
            self.chain.push(ChainItem { id, pi, name, targets: vec![], kind: ChainKind::Trigger(t) });
        }
    }
    pub(crate) fn state_cleanup(&mut self) -> R<()> {
        let now: Vec<(u32, usize)> = self.units().iter().filter(|u| self.mighty(u)).map(|u| (u.uid, u.ctrl)).collect();
        for &(u, c) in &now {
            if !self.mighty_now.contains(&u) {
                self.fire(When::YouUnitMighty, c, Some(u), None, 0);
            }
        }
        self.mighty_now = now.into_iter().map(|x| x.0).collect();
        for p in 0..self.players.len() {
            self.players[p].endless =
                self.players[p].gear.iter().any(|x| x.ctrl == p && def(x.id).name == "Endless Riches");
        }
        for p in 0..self.players.len() {
            if self.players[p].endless {
                let burned = self.players[p].burned.clone();
                let (keep, gone): (Vec<Card>, Vec<Card>) =
                    std::mem::take(&mut self.players[p].trash).into_iter().partition(|c| burned.contains(&c.uid));
                self.players[p].trash = keep;
                self.players[p].banished.extend(gone);
            }
        }
        let bnow: Vec<(u32, usize)> = self.units().iter().filter(|u| u.buff).map(|u| (u.uid, u.ctrl)).collect();
        for (u, c) in std::mem::take(&mut self.buffed_now) {
            if self.unit(u).is_some_and(|x| !x.buff) {
                self.fire(When::YouSpendBuff, c, Some(u), None, 0);
            }
        }
        self.buffed_now = bnow;
        let revert: Vec<u32> = self
            .units()
            .iter()
            .filter(|u| {
                u.orig_id.is_some() && !self.attached_to(u.uid).iter().any(|e| def(e.id).name == "Shady Spectacles")
            })
            .map(|u| u.uid)
            .collect();
        for x in revert {
            if let Some(u) = self.unit_mut(x) {
                u.id = u.orig_id.take().unwrap();
            }
        }
        for p in 0..self.players.len() {
            if !self.players[p].extra_legends.is_empty()
                && !self.units().iter().any(|u| u.ctrl == p && def(u.id).name == "Neeko, Blending In")
            {
                self.players[p].extra_legends.clear();
            }
        }
        for _ in 0..60 {
            self.check_win()?;
            let mut changed = false;
            let dead: Vec<u32> = self
                .units()
                .iter()
                .filter(|u| u.damage > 0 && (u.damage >= self.might(u) || self.elder(u)))
                .map(|u| u.uid)
                .collect();
            for uid in dead {
                if !self.try_save(uid)? {
                    self.kill_unit(uid);
                }
                changed = true;
            }
            // equipment attached to something gone
            for p in 0..self.players.len() {
                for g in self.players[p].gear.clone() {
                    if let Some(h) = g.attached {
                        if self.unit(h).is_none() {
                            if let Some(x) = self.gear_mut(g.uid) {
                                x.attached = None;
                            }
                            changed = true;
                        }
                    }
                }
            }
            for i in 0..self.bfs.len() {
                let busy = self.showdown.as_ref().is_some_and(|s| s.bf == i);
                let b = &self.bfs[i];
                if self.chain.is_empty() && !busy {
                    if let Some(c) = b.ctrl {
                        if !b.units.iter().any(|u| u.ctrl == c) {
                            self.bfs[i].ctrl = None;
                            changed = true;
                        }
                    }
                } // 323.5
                let b = &self.bfs[i];
                if let Some(f) = &b.facedown {
                    if Some(f.owner) != b.ctrl {
                        // 323.6.a
                        let f = self.bfs[i].facedown.take().unwrap();
                        if let Some(f2) = self.bfs[i].facedown2.take() {
                            self.players[f2.owner].trash.push(f2.card);
                        }
                        let msg =
                            format!("{} hidden card at {} goes to the trash", self.poss(f.owner), self.bf_name(i));
                        self.players[f.owner].trash.push(f.card);
                        self.log(Some(f.owner), msg);
                        changed = true;
                    }
                }
                let b = &self.bfs[i];
                if let Some(c) = b.contested {
                    if !busy && !b.units.iter().any(|u| u.ctrl == c) {
                        self.bfs[i].contested = None;
                        changed = true;
                    }
                } // 190.3.b.1
            }
            if !changed {
                break;
            }
        }
        self.flush_triggers();
        Ok(())
    }
    /// After every state change: cleanup, hand out priority, start staged showdowns, continue the turn.
    pub(crate) fn settle(&mut self) -> R<()> {
        self.state_cleanup()?;
        if let Some(top) = self.chain.last() {
            self.priority = Some(top.pi);
            self.passes = 0;
            return Ok(());
        } // 337.4 / 340
        if let Some(sd) = self.showdown.clone() {
            let b = &self.bfs[sd.bf];
            if !sd.combat && b.units.iter().any(|u| u.ctrl != sd.att) && b.units.iter().any(|u| u.ctrl == sd.att) {
                // 323 step 10a
                let d = b.units.iter().find(|u| u.ctrl != sd.att).map(|u| u.ctrl).unwrap_or(sd.def);
                let s = self.showdown.as_mut().unwrap();
                s.combat = true;
                s.def = d;
                self.log(Some(sd.att), format!("⚔ The showdown at {} becomes a combat", self.bf_name(sd.bf)));
                self.fx(FxKind::Combat(sd.bf));
                self.combat_triggers(sd.bf, sd.att);
                self.state_cleanup()?;
                if let Some(top) = self.chain.last() {
                    self.priority = Some(top.pi);
                    self.passes = 0;
                    return Ok(());
                }
            }
            self.priority = Some(sd.focus);
            self.passes = 0;
            return Ok(());
        }
        if self.step == Step::Main {
            if self.begin_staged()? {
                return Ok(());
            }
            self.priority = Some(self.active);
            self.passes = 0;
            return Ok(());
        }
        self.run_steps()
    }
    fn combat_triggers(&mut self, bi: usize, att: usize) {
        let atts: Vec<u32> = self.bfs[bi].units.iter().filter(|u| u.ctrl == att).map(|u| u.uid).collect();
        let defs: Vec<u32> = self.bfs[bi].units.iter().filter(|u| self.foe(att, u.ctrl)).map(|u| u.uid).collect();
        let dfd = self.bfs[bi]
            .units
            .iter()
            .find(|u| self.foe(att, u.ctrl))
            .map(|u| u.ctrl)
            .unwrap_or_else(|| self.next_seat(att));
        for &a in &atts {
            self.fire(When::Attack, att, Some(a), Some(bi), 0);
            self.fire(When::FriendlyAttacks, att, Some(a), Some(bi), 0);
            self.fire(When::EnemyAttacks, att, Some(a), Some(bi), 0);
            // Disarm X: an enemy unit here gets -X this turn (chosen on resolution)
            let dx = self.unit(a).map(|u| self.kw_n(u, K::Disarm(0))).unwrap_or(0);
            if dx > 0 {
                self.trig(
                    att,
                    &format!("{} (Disarm)", self.name_of(a)),
                    Trig::Ab { src: a, id: self.unit(a).unwrap().id, idx: usize::MAX, it: None, bf: Some(bi), x: dx },
                );
            }
        }
        for &d in &defs {
            self.fire(When::Defend, dfd, Some(d), Some(bi), 0);
            self.fire(When::FriendlyDefends, dfd, Some(d), Some(bi), 0);
        }
        self.fire(When::AttackHere, att, None, Some(bi), 0);
        self.fire(When::DefendHere, dfd, None, Some(bi), 0);
    }
    fn begin_staged(&mut self) -> R<bool> {
        // 344, 466
        for i in 0..self.bfs.len() {
            let Some(att) = self.bfs[i].contested else { continue };
            let has_a = self.bfs[i].units.iter().any(|u| u.ctrl == att);
            let has_d = self.bfs[i].units.iter().any(|u| self.foe(att, u.ctrl));
            if !has_a {
                self.bfs[i].contested = None;
                continue;
            }
            // the defender: whoever else has units here, else the controller
            let def_p = self.bfs[i]
                .units
                .iter()
                .find(|u| self.foe(att, u.ctrl))
                .map(|u| u.ctrl)
                .or(self.bfs[i].ctrl.filter(|&c| c != att))
                .unwrap_or_else(|| self.next_seat(att));
            if has_d {
                self.showdown =
                    Some(Showdown { bf: i, combat: true, att, def: def_p, focus: att, passes: 0, plays: 0 });
                self.fx(FxKind::Combat(i));
                let s = self.sv(att, "attack");
                self.log(Some(att), format!("⚔ Combat at {}! {s}.", self.bf_name(i)));
                self.fire(When::ShowdownHere, att, None, Some(i), 0);
                self.combat_triggers(i, att);
            } else {
                self.showdown =
                    Some(Showdown { bf: i, combat: false, att, def: def_p, focus: att, passes: 0, plays: 0 });
                self.log(Some(att), format!("Showdown at {}", self.bf_name(i)));
                self.fire(When::ShowdownHere, att, None, Some(i), 0);
            }
            self.priority = Some(att);
            self.passes = 0;
            self.state_cleanup()?;
            if let Some(top) = self.chain.last() {
                self.priority = Some(top.pi);
            }
            return Ok(true);
        }
        Ok(false)
    }
    pub(crate) fn score(&mut self, pi: usize, bi: usize, how: &str) -> bool {
        // 470-473
        if self.team_scored(pi, bi) {
            return false;
        }
        // 2v2 (471.1.a): what the turn player's teammate held at their scoring step can't be conquered by that team this turn
        let ally_turn = self.mode == Mode::Duo && self.same_team(pi, self.active);
        if how == "conquer" && ally_turn && self.ally_held.contains(&bi) {
            return false;
        }
        self.scored[pi].push(bi);
        // the final point by conquering needs every battlefield scored this turn (2v2: except what the teammate held, 491.8.g.1)
        if how == "conquer"
            && self.players[pi].points >= self.victory() - 1
            && !(0..self.bfs.len()).all(|i| self.team_scored(pi, i) || (ally_turn && self.ally_held.contains(&i)))
        {
            let s = self.sv(pi, "conquer");
            self.log(
                Some(pi),
                format!("{s}, but the final point needs every battlefield scored this turn, so they draw 1 instead"),
            );
            self.draw(pi, 1);
            return false;
        }
        if !self.can_gain_points(pi) {
            self.log(Some(pi), "Tianna Crownguard: no point");
            return false;
        }
        if def(self.bfs[bi].id).name == "Forgotten Monument" && self.players[pi].turns < 3 {
            self.log(Some(pi), "Forgotten Monument: no scoring here before your third turn");
            return false;
        }
        if self.players[pi].turns <= 2 && self.units().iter().any(|u| def(u.id).name == "Otterpus") {
            self.log(Some(pi), "Otterpus: draw 1 instead of scoring");
            self.draw(pi, 1);
            return false;
        }
        self.add_points(pi, 1);
        if how == "hold" {
            self.players[pi].hold_points += 1;
        }
        if how == "conquer" {
            self.fx(FxKind::Conquer { pi, bf: bi });
        }
        self.fire(When::OppScores, pi, None, Some(bi), 1);
        self.fx(FxKind::Score { pi, bf: Some(bi) });
        let s = self.sv(pi, "score");
        let pts = self.players[pi].points;
        self.log(Some(pi), format!("{s} 1 ({how} {}) → {pts}", self.bf_name(bi)));
        self.fire(When::ScoreHere, pi, None, Some(bi), 0);
        true
    }
    /// A card's timing, with granted Action/Reaction (Jarvan IV, Kai'Sa Rebel, Jax Unmatched).
    pub fn timing_of(&self, pi: usize, id: Cid) -> Timing {
        let d = def(id);
        let mine = |n: &str| self.units().iter().any(|u| u.ctrl == pi && def(u.id).name == n);
        if d.ctype == CType::Spell && self.showdown.is_some() && mine("Kai'Sa, Rebel") {
            return Timing::Reaction;
        }
        if d.ctype == CType::Gear && d.equipment && mine("Jax, Unmatched") {
            return Timing::Reaction;
        }
        if d.ctype == CType::Gear && d.kw.deploy && mine("Jarvan IV, Martial Paragon") && d.timing == Timing::Normal {
            return Timing::Action;
        }
        d.timing
    }
    /// A spell's Repeat cost, including granted ones (Syndra, Temporal Portal, The Academy).
    /// Add a Repeat cost to a spell's cost. [C] is Power of the spell's domain, [A] any domain (Ezreal and Marai Spire take 1 off).
    fn add_repeat_cost(&self, pi: usize, id: Cid, c: &mut Cost, (e, p, a): (i32, i32, i32)) {
        let z = self.ezreal(pi) + self.marai(pi);
        c.energy += e - z.min(e);
        let z2 = if e == 0 { z } else { 0 };
        let (p2, a2) = if a > 0 { (p, a - z2.min(a)) } else { (p - z2.min(p), a) };
        if p2 > 0 && c.dom.is_none() {
            let d = def(id);
            c.dom = d.domain;
            c.dom2 = d.domains[1];
        }
        c.power += p2;
        c.rainbow += a2;
    }
    /// Repeat cost: (Energy, [C] Power of the spell's domain, [A] Power of any domain).
    pub fn repeat_of(&self, pi: usize, id: Cid) -> Option<(i32, i32, i32)> {
        let d = def(id);
        if d.kw.repeat.is_some() {
            return d.kw.repeat;
        }
        if d.ctype != CType::Spell {
            return None;
        }
        if self.players[pi].repeat_next {
            return Some((d.energy, d.power, 0));
        }
        if self.showdown.is_some()
            && self.units().iter().any(|u| {
                u.ctrl == pi && def(u.id).name == "Syndra, Transcendent" && self.role_of(u, None).is_some()
                    || (u.ctrl == pi
                        && def(u.id).name == "Syndra, Transcendent"
                        && self.showdown.as_ref().is_some_and(|s| self.loc_of(u.uid) == Some(Loc::Bf(s.bf))))
            })
        {
            return Some((2, 1, 0));
        }
        None
    }
    /// Extra Power to choose an enemy unit or gear with Deflect (Watchful Curator gives gear Deflect; Heisho ignores it).
    /// Pay Deflect for choosing `t` outside of a card's or ability's cost (triggered choices, hidden plays).
    pub(crate) fn pay_deflect(&mut self, pi: usize, t: u32) -> bool {
        let tax = self.deflect_tax(pi, t);
        if tax == 0 {
            return true;
        }
        let Some(plan) = self.pay_plan(pi, &Cost { rainbow: tax, ..Default::default() }) else { return false };
        self.apply_pay(pi, &plan);
        let n = self.name_of(t);
        self.log(Some(pi), format!("Pay {tax} Power for Deflect on {n}"));
        true
    }
    pub fn deflect_tax(&self, pi: usize, t: u32) -> i32 {
        let here = self.loc_of(t).or_else(|| self.gear(t).and_then(|g| g.at).map(Loc::Bf));
        if matches!(here, Some(Loc::Bf(i)) if def(self.bfs[i].id).name == "Heisho, Shell of the World") {
            return 0;
        }
        if let Some(u) = self.unit(t) {
            return if self.foe(pi, u.ctrl) { self.deflect(u) } else { 0 };
        }
        if let Some(g) = self.gear(t) {
            if self.foe(pi, g.ctrl)
                && self.units().iter().any(|u| u.ctrl == g.ctrl && def(u.id).name == "Watchful Curator")
            {
                return 1;
            }
        }
        0
    }
    /// Before looking at or revealing your top cards: Void Hatchling lets you look first; Nocturne may be banished and played.
    pub(crate) fn peek_hooks(&mut self, pi: usize) -> R<()> {
        if self.units().iter().any(|u| u.ctrl == pi && def(u.id).name == "Void Hatchling") {
            self.predict(pi, 1)?;
        }
        self.nocturne(pi)
    }
    pub(crate) fn nocturne(&mut self, pi: usize) -> R<()> {
        let Some(top) = self.players[pi].deck.first().cloned() else { return Ok(()) };
        if def(top.id).name != "Nocturne, Horrifying" {
            return Ok(());
        }
        let yes = matches!(
            self.ask(Req::YesNo {
                p: pi,
                prompt: "Nocturne is on top of your deck: banish him (you may then play him for 1 Power)?".into(),
                card: Some(top.id),
                ai: true
            })?,
            Ans::Bool(true)
        );
        if !yes {
            return Ok(());
        }
        self.players[pi].deck.remove(0);
        let d = def(top.id);
        let c = Cost { rainbow: 1, ..Default::default() };
        if self.pay_plan(pi, &c).is_some()
            && matches!(
                self.ask(Req::YesNo {
                    p: pi,
                    prompt: "Play Nocturne for 1 Power?".into(),
                    card: Some(top.id),
                    ai: true
                })?,
                Ans::Bool(true)
            )
        {
            let plan = self.pay_plan(pi, &c).unwrap();
            self.apply_pay(pi, &plan);
            let o = self.loc_options(pi);
            let dest = self.pick_loc(pi, o, "Play Nocturne where?")?;
            self.log(Some(pi), format!("{} is played from the top of the deck", d.name));
            self.play_unit_from_effect(pi, &top, dest);
        } else {
            self.players[pi].banished.push(top);
        }
        Ok(())
    }
    /// Bandle Tree / Bushwhack Trap: a second card can be hidden here.
    pub fn extra_hide(&self, bi: usize) -> bool {
        def(self.bfs[bi].id).name == "Bandle Tree"
            || self.bfs[bi].ctrl.is_some_and(|c| {
                self.players[c].gear.iter().any(|x| x.at == Some(bi) && def(x.id).name == "Bushwhack Trap")
            })
    }
    /// Teemo, Swift Scout: you may pay [1] to hide instead of [A].
    pub fn teemo_hide(&self, pi: usize) -> bool {
        def(self.players[pi].legend.id).name == "Teemo, Swift Scout"
    }
    /// Elder Dragon: any damage from its controller is lethal to enemy units.
    pub fn elder(&self, u: &Unit) -> bool {
        self.units().iter().any(|d| self.foe(u.ctrl, d.ctrl) && def(d.id).name == "Elder Dragon")
    }
    /// Tianna Crownguard: opponents can't gain points while she's at a battlefield.
    pub fn can_gain_points(&self, pi: usize) -> bool {
        !self.units().iter().any(|u| {
            self.foe(pi, u.ctrl)
                && def(u.id).name == "Tianna Crownguard"
                && matches!(self.loc_of(u.uid), Some(Loc::Bf(_)))
        })
    }
    /// Gain XP (Hunt, "gain N XP", a combat won): every way in counts as "gained XP this turn".
    pub fn gain_xp(&mut self, pi: usize, n: i32, why: &str) {
        if n <= 0 {
            return;
        }
        self.players[pi].xp += n;
        self.players[pi].xp_gained = true;
        let s = self.sv(pi, "gain");
        self.log(Some(pi), format!("{why}: {s} {n} XP ({} in all)", self.players[pi].xp));
    }
    /// Spend XP as a cost; false (and nothing spent) if there isn't enough.
    pub fn spend_xp(&mut self, pi: usize, n: i32, why: &str) -> bool {
        if n <= 0 {
            return true;
        }
        if self.players[pi].xp < n {
            return false;
        }
        self.players[pi].xp -= n;
        let s = self.sv(pi, "spend");
        self.log(Some(pi), format!("{why}: {s} {n} XP ({} left)", self.players[pi].xp));
        true
    }
    fn hunt(&mut self, pi: usize, bi: usize) {
        let n: i32 = self.bfs[bi].units.iter().filter(|u| u.ctrl == pi).map(|u| self.kw_n(u, K::Hunt(0))).sum();
        if n > 0 {
            self.trig(pi, "Hunt", Trig::Hunt(n));
        }
    }
    pub(crate) fn establish(&mut self, pi: usize, bi: usize) {
        // 468.5 / 348
        let was_open = self.bfs[bi].ctrl.is_none();
        self.bfs[bi].ctrl = Some(pi);
        self.bfs[bi].contested = None;
        if self.team_scored(pi, bi) {
            let s = self.sv(pi, "take");
            self.log(Some(pi), format!("{s} {} (already scored this turn)", self.bf_name(bi)));
            return;
        }
        let s = self.sv(pi, "conquer");
        self.log(Some(pi), format!("{s} {}", self.bf_name(bi)));
        self.score(pi, bi, "conquer");
        // 383.4.c.2.c
        let times =
            1 + self.bfs[bi].units.iter().filter(|u| u.ctrl == pi && def(u.id).name == "Red Brambleback").count();
        for _ in 0..times {
            self.fire(When::ConquerHere, pi, None, Some(bi), 0);
            self.fire(When::YouConquer, pi, None, Some(bi), 0);
            let mine: Vec<u32> = self.bfs[bi].units.iter().filter(|u| u.ctrl == pi).map(|u| u.uid).collect();
            for u in mine {
                self.fire(When::Conquer, pi, Some(u), Some(bi), was_open as i32);
            }
        }
        self.hunt(pi, bi);
    }

    // ------------------------------------------------------------------ action handlers
    fn handle(&mut self, pi: usize, a: &Action) -> R<()> {
        match a {
            Action::Mulligan(ids) => self.h_mulligan(pi, ids),
            Action::Play { .. } => self.h_play(pi, a),
            Action::Hide { uid, bf } => self.h_hide(pi, *uid, *bf),
            Action::Move { uids, dest } => self.h_move(pi, uids, *dest),
            Action::Ability { payer, src, idx, targets } => self.h_ability(pi, *payer, *src, *idx, targets),
            Action::Pass => self.h_pass(pi),
            Action::EndTurn => self.h_end_turn(pi),
            Action::Concede => self.concede_now(pi),
        }
    }
    /// 651-652: 1v1, the other player wins; 2v2, the team loses; free-for-all, the player is removed
    /// with everything they own or control, and play goes on.
    fn concede_now(&mut self, pi: usize) -> R<()> {
        let name = self.players[pi].name.clone();
        match self.mode {
            Mode::Duel => {
                let w = 1 - pi.min(1);
                self.log(Some(pi), format!("{name} concedes"));
                return self.set_win(w, format!("{name} conceded"));
            }
            Mode::Duo => {
                let w = self.opps(pi).first().copied().unwrap_or((pi + 1) % self.players.len());
                self.log(Some(pi), format!("{name} concedes for their team"));
                return self.set_win(w, format!("{name} conceded"));
            }
            _ => {}
        }
        self.out[pi] = true;
        self.log(Some(pi), format!("{name} concedes and leaves the game"));
        let live = self.live();
        if live.len() == 1 {
            return self.set_win(live[0], "the last left in the game".into());
        }
        // 652.1, 652.3: what they control or own leaves the game; their battlefield stays (it keeps its abilities here)
        for b in self.bfs.iter_mut() {
            b.units.retain(|u| u.ctrl != pi && u.owner != pi);
            if b.facedown.as_ref().is_some_and(|f| f.owner == pi) {
                b.facedown = None;
            }
            if b.facedown2.as_ref().is_some_and(|f| f.owner == pi) {
                b.facedown2 = None;
            }
            if b.ctrl == Some(pi) {
                b.ctrl = None;
            }
            if b.contested == Some(pi) {
                b.contested = None;
            }
        }
        for p in self.players.iter_mut() {
            p.base.retain(|u| u.owner != pi);
            p.gear.retain(|x| x.owner != pi);
        }
        {
            let p = &mut self.players[pi];
            p.base.clear();
            p.gear.clear();
            p.runes.clear();
            p.hand.clear();
            p.deck.clear();
            p.trash.clear();
            p.rune_deck.clear();
            p.champion = None;
        }
        // 652.4: their spells and abilities are countered
        self.chain.retain(|c| c.pi != pi);
        self.trig_q.retain(|t| t.0 != pi);
        if self.showdown.as_ref().is_some_and(|sd| sd.att == pi || sd.def == pi) {
            self.showdown = None;
        }
        if self.phase == Phase::Mulligan {
            if (0..self.players.len()).all(|i| self.mull[i] || self.out[i]) {
                self.phase = Phase::Main;
                self.active = if self.out[self.first] { self.next_seat(self.first) } else { self.first };
                self.step = Step::Start;
                self.run_steps()?;
            }
            return Ok(());
        }
        // 652.5: the turn, focus and priority move on
        self.passes = 0;
        if self.active == pi {
            self.active = self.next_seat(pi);
            self.chain.clear();
            self.showdown = None;
            self.priority = None;
            self.step = Step::Start;
            return self.run_steps();
        }
        if let Some(f) = self.showdown.as_ref().map(|s| s.focus).filter(|&f| f == pi) {
            let nf = self.next_seat(f);
            if let Some(sd) = self.showdown.as_mut() {
                sd.focus = nf;
                sd.passes = 0;
            }
        }
        if self.priority == Some(pi) {
            self.priority = Some(self.next_seat(pi));
        }
        self.settle()
    }
    fn h_mulligan(&mut self, pi: usize, ids: &[u32]) -> R<()> {
        // 117
        if self.phase != Phase::Mulligan || self.mull[pi] {
            return illegal("Not mulligan time");
        }
        let mut set: Vec<Card> = vec![];
        for id in ids.iter().take(2) {
            if let Some(i) = self.players[pi].hand.iter().position(|c| c.uid == *id) {
                set.push(self.players[pi].hand.remove(i));
            }
        }
        let n = set.len();
        self.draw(pi, n);
        self.shuffle_cards(&mut set);
        self.players[pi].deck.extend(set);
        self.mull[pi] = true;
        let s = if n > 0 { format!("{} {n}", self.sv(pi, "mulligan")) } else { self.sv(pi, "keep") };
        self.log(Some(pi), s);
        if (0..self.players.len()).all(|i| self.mull[i] || self.out[i]) {
            self.phase = Phase::Main;
            self.active = self.first;
            self.step = Step::Start;
            self.run_steps()?;
        }
        Ok(())
    }
    fn h_play(&mut self, pi: usize, a: &Action) -> R<()> {
        // 349-359
        let Action::Play { uid, from_hidden, loc, targets, accelerate, discount, discard_uid, sac } = a.clone() else {
            unreachable!()
        };
        let card = match from_hidden {
            Some(bi) => self.bfs.get(bi).and_then(|b| b.facedown.as_ref()).map(|f| f.card.clone()),
            None => uid.and_then(|u| self.card_in_hand(pi, u).or_else(|| self.card_in_trash_flow(pi, u))),
        };
        let Some(card) = card else { return illegal("Card not found") };
        self.ask_src = Some(card.id);
        self.paying_for.set(Some(Self::spend_of(card.id)));
        let from_trash = from_hidden.is_none() && self.players[pi].trash.iter().any(|c| c.uid == card.uid);
        let info = self.play_info(pi, &card, from_hidden);
        if !info.ok {
            return illegal(info.reason);
        }
        let d = def(card.id);
        let sc = &d.script;
        let dest = if let Some(locs) = &info.locs {
            let l = loc.unwrap_or(locs[0]);
            if !locs.contains(&l) {
                return illegal("Invalid location");
            }
            l
        } else {
            Dest::Base
        };
        // Dragon Roost: a Dragon played there costs [A][A] more unless it could go there anyway
        let roost_tax = matches!(dest, Dest::Bf(i) if def(self.bfs[i].id).name == "Dragon Roost" && d.has_tag("Dragon") && self.bfs[i].ctrl != Some(pi));
        // targets: slot 0.. from the action, any further slots asked now
        let mut ctx0 = self.play_ctx(pi, &card, from_hidden);
        let mut chosen: Vec<u32> = vec![];
        for (k, t) in sc.targets.iter().enumerate() {
            let mut opts = self.options_for(t, &ctx0);
            if let Some(bi) = from_hidden {
                if t.f.kind != Kind::Spell && !t.free_hidden {
                    opts.retain(|&id| self.loc_of(id) == Some(Loc::Bf(bi)));
                }
            }
            opts.retain(|o| !chosen.contains(o));
            let pick = if let Some(&x) = targets.get(k) {
                if !opts.contains(&x) {
                    return illegal(format!("{}: invalid target", t.prompt));
                }
                Some(x)
            } else if k < targets.len().max(info.tg.as_ref().map_or(0, |t| t.min))
                || opts.is_empty() && !t.optional && d.ctype == CType::Spell
            {
                if opts.is_empty() {
                    return illegal("No valid targets");
                }
                None
            } else {
                if opts.is_empty() {
                    None
                } else {
                    let ai = if t.harm { PickAi::Theirs } else { PickAi::Mine };
                    match self.ask(Req::PickUnit {
                        p: pi,
                        options: opts.clone(),
                        optional: t.optional,
                        prompt: format!("{}: {}", d.name, t.prompt),
                        ai,
                    })? {
                        Ans::Uid(x) => x,
                        _ => None,
                    }
                }
            };
            if let Some(x) = pick {
                chosen.push(x);
                ctx0.targets.push(x);
            } else if !t.optional && d.ctype == CType::Spell {
                return illegal(format!("{}: choose a target", t.prompt));
            }
        }
        let targets = chosen;
        if targets.iter().any(|&t| {
            self.unit(t).is_some_and(|u| self.foe(pi, u.ctrl)) || self.gear(t).is_some_and(|g| self.foe(pi, g.ctrl))
        }) {
            self.players[pi].enemy_chosen += 1;
        }
        for &t in &targets {
            if self.unit(t).is_some_and(|u| u.ctrl == pi) || self.gear(t).is_some_and(|g| g.ctrl == pi) {
                self.fire(When::Chosen, pi, Some(t), None, 0);
                self.fire(When::YouChooseFriendly, pi, Some(t), None, 0);
            }
        }
        if d.ctype == CType::Spell {
            for &t in &targets {
                if let (Some(u), Some(Loc::Bf(b))) = (self.unit(t), self.loc_of(t)) {
                    if u.ctrl == pi {
                        self.fire(When::ChosenHere, pi, Some(t), Some(b), 0);
                    }
                }
            }
        }
        let irelia = d.ctype == CType::Spell
            && targets
                .iter()
                .any(|&t| self.unit(t).is_some_and(|u| u.ctrl == pi && def(u.id).name == "Irelia, Graceful"));
        if let Some(s) = &info.sac {
            if !sac.is_some_and(|x| s.contains(&x)) {
                return illegal(if sc.play.kill_friendly {
                    "Choose a friendly unit to kill"
                } else {
                    "Choose a friendly unit to exhaust"
                });
            }
        }
        let mut acc = false;
        let disc: bool;
        if from_hidden.is_none() {
            acc = accelerate && info.can_accel;
            if d.ctype == CType::Unit {
                self.players[pi].next_accel = false;
            }
            disc = (discount || info.must_discount) && info.can_discount;
            if disc && sc.play.discard_extra > 0 && !discard_uid.is_some_and(|x| info.discard_opts.contains(&x)) {
                return illegal("Choose a card to discard");
            }
            let mut cost = if from_trash {
                let mut c = info.cost.clone().unwrap();
                if acc {
                    c.energy += 1;
                    c.power += 1;
                }
                c
            } else if disc
                && self.repeat_of(pi, card.id).is_some()
                && sc.play.discard_extra == 0
                && sc.play.extra_energy == 0
                && sc.play.extra_power == 0
            {
                let mut c = self.base_cost(pi, card.id, false, acc);
                let rc = self.repeat_of(pi, card.id).unwrap();
                self.add_repeat_cost(pi, card.id, &mut c, rc);
                c
            } else if disc && sc.play.spend_buff_free {
                Cost::default()
            } else if let (true, Some(x)) = (disc, sc.play.extra) {
                let mut c = self.base_cost(pi, card.id, false, acc);
                let (de, dp) = (x.pay)(self, pi, card.id)?;
                c.energy = (c.energy + de).max(0);
                c.power = (c.power + dp).max(0);
                c
            } else {
                self.base_cost(
                    pi,
                    card.id,
                    disc && (sc.play.discard_extra > 0 || sc.play.extra_energy > 0 || sc.play.extra_power > 0),
                    acc,
                )
            };
            if disc && sc.play.spend_buff_free {
                let opts: Vec<u32> = self.units().iter().filter(|u| u.ctrl == pi && u.buff).map(|u| u.uid).collect();
                let Ans::Uid(Some(x)) = self.ask(Req::PickUnit {
                    p: pi,
                    options: opts,
                    optional: false,
                    prompt: format!("{}: spend which unit's buff?", d.name),
                    ai: PickAi::Worst,
                })?
                else {
                    return illegal("Choose a buffed unit");
                };
                if let Some(u) = self.unit_mut(x) {
                    u.buff = false;
                }
            }
            if roost_tax {
                cost.rainbow += 2;
            }
            if self.circle_discount(pi, card.id, dest) {
                cost.energy = (cost.energy - 1).max(0);
                self.players[pi].circle_used = true;
            }
            if irelia {
                if cost.energy > 0 {
                    cost.energy -= 1;
                } else if cost.power > 0 {
                    cost.power -= 1;
                }
            }
            // Deflect: choosing an enemy unit with Deflect costs extra power (816)
            for t in &targets {
                cost.rainbow += self.deflect_tax(pi, *t);
            }
            if d.ctype == CType::Spell && targets.iter().any(|&t| self.unit(t).is_some_and(|u| u.ctrl == pi) && matches!(self.loc_of(t), Some(Loc::Bf(i)) if def(self.bfs[i].id).script.stats.iter().any(|s| matches!(s, script::Stat::SpellsHereCheaper)))) {
                if cost.rainbow > 0 { cost.rainbow -= 1; } else if cost.power > 0 { cost.power -= 1; }
            }
            let Some(plan) = self.pay_plan(pi, &cost) else { return illegal("Not enough runes") };
            self.apply_pay(pi, &plan);
            self.players[pi].next_less = 0;
            self.players[pi].next_less_a = 0;
            self.paying_for.set(None);
            if d.ctype == CType::Spell {
                self.players[pi].last_spell_energy = cost.energy;
                if cost.energy >= 4 {
                    self.players[pi].spent4 = true;
                }
            }
            let p = &mut self.players[pi];
            if p.champion.as_ref().is_some_and(|c| c.uid == card.uid) {
                p.champion = None;
            } else if from_trash {
                p.trash.retain(|c| c.uid != card.uid);
                p.banished.retain(|c| c.uid != card.uid);
            } else {
                p.hand.retain(|c| c.uid != card.uid);
                p.banished.retain(|c| c.uid != card.uid);
                p.from_banish.retain(|x| *x != card.uid);
            }
        } else {
            // played for [0] from face down: additional costs and Deflect are still paid (811, 809)
            disc = (discount || info.must_discount) && info.can_discount;
            let mut cost = Cost { dom: d.domain, dom2: d.domains[1], ..Default::default() };
            if disc {
                cost.energy += sc.play.extra_energy;
                cost.power += sc.play.extra_power;
            }
            for t in &targets {
                cost.rainbow += self.deflect_tax(pi, *t);
            }
            if cost.energy + cost.power + cost.rainbow > 0 {
                let Some(plan) = self.pay_plan(pi, &cost) else { return illegal("Not enough runes") };
                self.apply_pay(pi, &plan);
            }
            let Some(b) = from_hidden else { unreachable!("the other branch plays from hand") };
            self.bfs[b].facedown = self.bfs[b].facedown2.take();
            self.players[pi].hidden_played += 1;
        }
        let tn: Vec<&str> = targets.iter().map(|t| self.name_of(*t)).collect();
        let s = self.sv(pi, "play");
        let at = match dest {
            Dest::Bf(i) if matches!(d.ctype, CType::Unit | CType::Gear) => format!(" at {}", self.bf_name(i)),
            _ => String::new(),
        };
        self.log(
            Some(pi),
            format!(
                "{s} {}{}{}{}{at}",
                d.name,
                if from_hidden.is_some() {
                    " from hiding"
                } else if from_trash {
                    " from the trash (Flow)"
                } else {
                    ""
                },
                if acc { " (accelerated)" } else { "" },
                if tn.is_empty() { String::new() } else { format!(" → {}", tn.join(", ")) }
            ),
        );
        self.fx(FxKind::Play { pi, id: card.id });
        if disc && sc.play.discard_extra > 0 {
            self.discard_specific(pi, &[discard_uid.unwrap()]);
        }
        if info.sac.is_some() {
            if sc.play.kill_friendly {
                self.kill_unit(sac.unwrap());
            } else {
                self.set_exhausted(sac.unwrap(), true);
            }
        }
        // Show Off: reveal a qualifying card from hand or pick a friendly one on the board
        let showed = sc.play.show_off
            && (self.players[pi].hand.iter().any(|c| self.show_off_ok(card.id, c.id))
                || self.all_objects().iter().any(|&o| {
                    self.obj(o).is_some_and(|(id, c, _)| c == pi && o != card.uid && self.show_off_ok(card.id, id))
                }));
        let legion = self.players[pi].played > 0;
        self.players[pi].played += 1;
        if let Some(sd) = self.showdown.as_mut() {
            sd.passes = 0;
            sd.plays += 1;
        }
        if matches!(dest, Dest::Bf(_)) && matches!(d.ctype, CType::Unit | CType::Gear) {
            self.players[pi].bf_plays += 1;
        }
        if from_hidden.is_some() || from_trash {
            self.fire(When::YouPlayNotFromHand, pi, Some(card.uid), None, 0);
        }
        if from_trash {
            self.players[pi].flow_grant.retain(|x| *x != card.uid);
        }
        let pctx = PlayCtx {
            targets: targets.clone(),
            src_bf: from_hidden,
            paid: disc,
            repeat: disc && self.repeat_of(pi, card.id).is_some(),
            showed,
            legion,
            from_hand: from_hidden.is_none() && !from_trash,
            flow: from_trash,
        };
        match d.ctype {
            CType::Unit => {
                let acc = acc || self.players[pi].units_ready || std::mem::take(&mut self.players[pi].next_unit_ready);
                self.enter_unit(pi, &card, dest, acc, false);
                self.played_ctx.insert(card.uid, pctx);
                self.queue_play_triggers(pi, &card, dest, from_hidden.is_some());
            } // 337.2
            CType::Gear => {
                let at = match dest {
                    Dest::Bf(i) => Some(i),
                    Dest::Base => None,
                };
                self.players[pi].gear.push(Gear {
                    uid: card.uid,
                    id: card.id,
                    owner: pi,
                    ctrl: pi,
                    exhausted: false,
                    temporary: d.kw.temporary,
                    attached: None,
                    at,
                    empowered: false,
                });
                self.fx(FxKind::Enter(card.uid));
                self.played_ctx.insert(card.uid, pctx);
                if d.kw.quick_draw
                    || (d.equipment && self.units().iter().any(|u| u.ctrl == pi && def(u.id).name == "Jax, Unmatched"))
                {
                    self.trig(
                        pi,
                        &format!("{} (Quick-Draw)", d.name),
                        Trig::Ab { src: card.uid, id: card.id, idx: usize::MAX - 1, it: None, bf: None, x: 0 },
                    );
                }
                self.queue_play_triggers(pi, &card, dest, from_hidden.is_some());
            }
            _ => {
                if self.chain.is_empty() {
                    self.chain_starter = Some(Starter::Play);
                }
                let id = self.uid();
                self.chain.push(ChainItem {
                    id,
                    pi,
                    name: d.name.into(),
                    targets: targets.clone(),
                    kind: ChainKind::Spell { card: card.clone(), ctx: pctx },
                });
                self.emit_card_played(pi, card.id, card.uid, from_hidden.is_some());
            }
        }
        if d.ctype == CType::Gear && d.equipment {
            self.players[pi].equip_played = true;
        }
        if d.ctype == CType::Unit && d.kw.weaponmaster {
            self.trig(
                pi,
                &format!("{} (Weaponmaster)", d.name),
                Trig::Ab { src: card.uid, id: card.id, idx: usize::MAX - 2, it: None, bf: None, x: 0 },
            );
        }
        self.ask_src = None; // the play is done; later prompts belong to whatever raises them
        self.settle()
    }
    fn h_hide(&mut self, pi: usize, uid: u32, bf: usize) -> R<()> {
        let Some(card) = self.card_in_hand(pi, uid) else { return illegal("Card not found") };
        let bfs = match self.hide_info(pi, &card) {
            Ok(v) => v,
            Err(e) => return illegal(e),
        };
        if !bfs.contains(&bf) {
            return illegal("Choose a battlefield you control");
        }
        if !self.players[pi].free_hide {
            let a = Cost { rainbow: 1, ..Default::default() };
            let b = Cost { energy: 1, ..Default::default() };
            let use_e = self.teemo_hide(pi)
                && self.pay_plan(pi, &b).is_some()
                && (self.pay_plan(pi, &a).is_none()
                    || matches!(
                        self.ask(Req::YesNo {
                            p: pi,
                            prompt: "Teemo: pay 1 Energy to hide instead of 1 Power?".into(),
                            card: None,
                            ai: true
                        })?,
                        Ans::Bool(true)
                    ));
            let plan = self.pay_plan(pi, if use_e { &b } else { &a }).unwrap();
            self.apply_pay(pi, &plan);
        }
        self.players[pi].hand.retain(|c| c.uid != uid);
        let f = Facedown { card, owner: pi, turn: self.turn_num };
        if self.bfs[bf].facedown.is_none() {
            self.bfs[bf].facedown = Some(f);
        } else {
            self.bfs[bf].facedown2 = Some(f);
        }
        let s = self.sv(pi, "hide");
        self.log(Some(pi), format!("{s} a card at {}", self.bf_name(bf)));
        self.fx(FxKind::Hide(pi, bf));
        self.fire(When::HideHere, pi, None, Some(bf), 0);
        self.fire(When::YouHide, pi, None, Some(bf), 0);
        self.settle()
    }
    fn h_ability(&mut self, pi: usize, payer: u32, src: u32, idx: usize, targets: &[u32]) -> R<()> {
        // 377
        let abs = self.abilities_of(payer);
        // (games saved before given abilities got their own numbers name one by the giver's number:
        // when the object has no ability of its own with that number, that's the one meant)
        let found = abs.iter().find(|e| e.src == src && e.idx == idx).or_else(|| {
            if idx < AB_EQUIP {
                abs.iter().find(|e| e.src == src && e.idx == AB_GRANTED + idx)
            } else {
                None
            }
        });
        let Some(e) = found.cloned() else { return illegal("No such ability") };
        let idx = e.idx;
        self.ask_src = Some(e.src_id);
        let tg = match self.ability_info(pi, &e) {
            Ok(t) => t,
            Err(m) => return illegal(m),
        };
        if let Some(t) = &tg {
            if targets.len() != 1 || !t.options.contains(&targets[0]) {
                return illegal(t.prompt.clone());
            }
        }
        let a = self.act_of(e.src_id, idx).unwrap();
        self.paying_for.set(self.ability_spend(e.src));
        let mut cost = self.ability_cost(pi, e.src, e.src_id, idx, &a);
        if let Some(&t) = targets.first() {
            cost = self.ability_target_cost(pi, &e, &cost, t);
        }
        for t in targets.iter().skip(1) {
            cost.rainbow += self.deflect_tax(pi, *t);
        }
        // "[A] or exhaust a friendly unit" (Equip on Blade of the Exile and friends)
        let mut paid_by_exhaust = false;
        if a.cost.exhaust_friendly {
            // any ready friendly unit, the source included unless [T] already exhausts it (costs are paid before the effect, so the target is fine too)
            let opts: Vec<u32> = self
                .units()
                .iter()
                .filter(|u| u.ctrl == pi && !u.exhausted && !(u.uid == payer && (a.cost.exhaust || idx == AB_EQUIP)))
                .map(|u| u.uid)
                .collect();
            let either = idx == AB_EQUIP;
            let can_pay = self.pay_plan(pi, &cost).is_some();
            let use_ex = !either
                || !can_pay
                || (!opts.is_empty()
                    && matches!(
                        self.ask(Req::YesNo {
                            p: pi,
                            prompt: format!("{}: exhaust a friendly unit instead of paying runes?", e.ab.label),
                            card: None,
                            ai: true
                        })?,
                        Ans::Bool(true)
                    ));
            if use_ex && !opts.is_empty() {
                let Ans::Uid(Some(x)) = self.ask(Req::PickUnit {
                    p: pi,
                    options: opts,
                    optional: false,
                    prompt: "Exhaust which friendly unit?".into(),
                    ai: PickAi::Worst,
                })?
                else {
                    return illegal("Choose a unit to exhaust");
                };
                self.set_exhausted(x, true);
                paid_by_exhaust = either;
            } else if use_ex {
                return illegal("Needs a ready friendly unit to exhaust");
            }
        }
        if !paid_by_exhaust {
            let Some(plan) = self.pay_plan(pi, &cost) else { return illegal("Not enough runes") };
            self.apply_pay(pi, &plan);
        }
        self.paying_for.set(None);
        if self.gear(e.src).is_some() && e.src == e.payer {
            self.fire(When::YouUseGearAbility, pi, Some(e.src), None, 0);
        }
        if idx != AB_EQUIP && idx != AB_EMPOWER {
            self.fire(When::YouUseAbility, pi, Some(e.src), None, cost.energy);
        }
        if idx == AB_EQUIP && def(e.src_id).name == "Blade of the Ruined King" {
            let opts: Vec<u32> = self
                .units()
                .iter()
                .filter(|u| u.ctrl == pi && Some(u.uid) != targets.first().copied())
                .map(|u| u.uid)
                .collect();
            let Ans::Uid(Some(x)) = self.ask(Req::PickUnit {
                p: pi,
                options: opts,
                optional: false,
                prompt: "Blade of the Ruined King: kill a friendly unit (Equip cost)".into(),
                ai: PickAi::Worst,
            })?
            else {
                return illegal("Kill a friendly unit to equip");
            };
            self.kill_unit(x);
        }
        if a.cost.exhaust {
            self.set_exhausted(payer, true);
        }
        if a.cost.recycle_trash > 0 {
            let cs: Vec<Card> = self.players[pi].trash.drain(0..a.cost.recycle_trash).collect();
            self.players[pi].deck.extend(cs);
        }
        if a.cost.xp > 0 {
            let why =
                if idx == AB_EQUIP { format!("Equip {}", def(e.src_id).name) } else { def(e.src_id).name.to_string() };
            self.spend_xp(pi, a.cost.xp, &why);
        }
        if a.once_turn {
            self.players[pi].once.push((src, 2000 + idx as u32));
        }
        if a.cost.kill_self {
            if self.unit(src).is_some() {
                self.kill_unit(src);
            } else {
                self.kill_gear(src);
            }
        }
        if targets.iter().any(|&t| {
            self.unit(t).is_some_and(|u| self.foe(pi, u.ctrl)) || self.gear(t).is_some_and(|g| self.foe(pi, g.ctrl))
        }) {
            self.players[pi].enemy_chosen += 1;
        }
        for &t in targets {
            if self.unit(t).is_some_and(|u| u.ctrl == pi) {
                self.fire(When::Chosen, pi, Some(t), None, 0);
                self.fire(When::YouChooseFriendly, pi, Some(t), None, 0);
            }
        }
        let name = format!("{}: {}", def(e.src_id).name, e.ab.label);
        self.fx(FxKind::Activate { pi, src, id: e.src_id, targets: targets.to_vec() });
        if a.mana {
            // Add abilities resolve at once (no chain)
            let mut ctx = Ctx { pi, src, id: e.src_id, targets: targets.to_vec(), ..Default::default() };
            self.run_eff(&a.eff, &mut ctx)?;
            self.ask_src = None;
            return self.settle();
        }
        let s = self.sv(pi, "use");
        let tn = targets.first().map(|t| format!(" → {}", self.name_of(*t))).unwrap_or_default();
        self.log(Some(pi), format!("{s} {name}{tn}"));
        if self.chain.is_empty() {
            self.chain_starter = Some(Starter::Play);
        }
        let id = self.uid();
        self.chain.push(ChainItem {
            id,
            pi,
            name,
            targets: targets.to_vec(),
            kind: ChainKind::Ability { src: payer, ab_src: e.src_id, idx, targets: targets.to_vec() },
        });
        if let Some(sd) = self.showdown.as_mut() {
            sd.passes = 0;
            sd.plays += 1;
        }
        self.ask_src = None;
        self.settle()
    }
    fn h_pass(&mut self, pi: usize) -> R<()> {
        if !self.has_priority(pi) {
            return illegal("Not your priority");
        }
        if !self.chain.is_empty() {
            // 338-339
            self.passes += 1;
            if self.passes as usize >= self.live().len() {
                return self.resolve_top();
            }
            self.priority = Some(self.next_seat(pi));
            return Ok(());
        }
        let n_live = self.live().len() as u32;
        if let Some(sd) = self.showdown.as_mut() {
            // 347
            sd.passes += 1;
            let (n, f0) = (n_live, sd.focus);
            if sd.passes >= n {
                return self.end_showdown();
            }
            let f = self.next_seat(f0);
            if let Some(sd) = self.showdown.as_mut() {
                sd.focus = f;
            }
            self.priority = Some(f);
            self.passes = 0;
            return Ok(());
        }
        illegal("Nothing to pass. End your turn instead")
    }
    fn resolve_top(&mut self) -> R<()> {
        // 340
        let item = self.chain.pop().unwrap();
        let starter = self.chain_starter;
        self.passes = 0;
        self.resolve_item(item)?;
        if self.chain.is_empty() {
            if starter != Some(Starter::Trigger) {
                if let Some(f0) = self.showdown.as_ref().map(|s| s.focus) {
                    let f = self.next_seat(f0);
                    if let Some(sd) = self.showdown.as_mut() {
                        sd.focus = f;
                        sd.passes = 0;
                    }
                }
            } // 346
            self.chain_starter = None;
        }
        self.settle()
    }
    fn resolve_item(&mut self, item: ChainItem) -> R<()> {
        // the card behind any prompt this raises (kept while a prompt is pending)
        let prev = self.ask_src;
        self.ask_src = match &item.kind {
            ChainKind::Trigger(Trig::Ab { id, .. }) => Some(*id),
            ChainKind::Trigger(_) => None,
            ChainKind::Ability { ab_src, .. } => Some(*ab_src),
            ChainKind::Spell { card, .. } => Some(card.id),
        };
        let r = self.resolve_item_inner(item);
        if r.is_ok() {
            self.ask_src = prev;
        }
        r
    }
    fn resolve_item_inner(&mut self, item: ChainItem) -> R<()> {
        let pi = item.pi;
        self.spell_by = if matches!(item.kind, ChainKind::Spell { .. }) { Some(pi) } else { None };
        match item.kind {
            ChainKind::Trigger(t) => {
                if let Trig::Ab { src, id, .. } = &t {
                    self.fx(FxKind::Resolve { pi, id: *id, src: *src, targets: vec![], spell: false });
                }
                self.resolve_trigger(pi, t)
            }
            ChainKind::Ability { src, ab_src, idx, targets } => {
                let Some(a) = self.act_of(ab_src, idx) else { return Ok(()) };
                let mut ctx = Ctx { pi, src, id: ab_src, targets: targets.clone(), ..Default::default() };
                // targets that became illegal are dropped; with none left the ability does nothing (fizzles)
                if let Some(t) = a.targets.first() {
                    let ok: Vec<u32> = targets.iter().copied().filter(|&x| self.fmatch(&t.f, &ctx, x)).collect();
                    if ok.is_empty() && !targets.is_empty() {
                        self.log(Some(pi), format!("{} fizzles", item.name));
                        return Ok(());
                    }
                }
                self.fx(FxKind::Resolve { pi, id: ab_src, src, targets: targets.clone(), spell: false });
                let _ = &mut ctx;
                self.run_eff(&a.eff, &mut ctx)
            }
            ChainKind::Spell { card, ctx } => {
                let d = def(card.id);
                let sc = &d.script;
                let mut c = Ctx {
                    pi,
                    src: card.uid,
                    id: card.id,
                    targets: vec![],
                    bf: ctx.src_bf,
                    paid: ctx.paid,
                    repeat: ctx.repeat,
                    showed: ctx.showed,
                    legion: ctx.legion,
                    from_hidden: ctx.src_bf.is_some(),
                    from_hand: ctx.from_hand,
                    ..Default::default()
                };
                // re-check targets (CR 358): a target that's gone or no longer legal is dropped
                let mut any_lost = false;
                for (k, t) in ctx.targets.iter().enumerate() {
                    let slot = sc.targets.get(k);
                    let ok = slot.is_none_or(|s| {
                        self.fmatch(&s.f, &c, *t) || (s.f.kind == Kind::Spell && self.chain.iter().any(|x| x.id == *t))
                    });
                    if ok {
                        c.targets.push(*t);
                    } else {
                        c.targets.push(0);
                        any_lost = true;
                    }
                }
                if !ctx.targets.is_empty() && c.targets.iter().all(|&t| t == 0) && any_lost {
                    self.log(Some(pi), format!("{} fizzles (no legal target)", d.name));
                    self.spell_to_trash(pi, card, &ctx);
                    return Ok(());
                }
                let aimed: Vec<u32> = c.targets.iter().copied().filter(|&t| t != 0).collect();
                self.fx(FxKind::Resolve { pi, id: card.id, src: card.uid, targets: aimed, spell: true });
                if let Some(e) = &sc.spell {
                    let e = e.clone();
                    self.run_eff(&e, &mut c)?;
                    if ctx.repeat {
                        let mut c2 = c.clone();
                        c2.prev.clear();
                        self.run_eff(&e, &mut c2)?;
                    } // Repeat (813)
                }
                self.spell_to_trash(pi, card, &ctx);
                Ok(())
            }
        }
    }
    fn spell_to_trash(&mut self, pi: usize, card: Card, ctx: &PlayCtx) {
        if let Some(i) = self.jhin.iter().position(|&x| x == card.uid) {
            self.jhin.remove(i);
            crate::scripts::fix2::jhin_bank(self, pi, card);
            return;
        }
        if ctx.flow || def(card.id).script.stats.iter().any(|s| matches!(s, script::Stat::BanishSelf)) {
            self.players[pi].banished.push(card);
        } else {
            self.players[pi].trash.push(card);
        }
    }
    fn resolve_trigger(&mut self, pi: usize, t: Trig) -> R<()> {
        match t {
            Trig::Ab { src, id, idx, it, bf, x } => {
                let pc = self.played_ctx.get(&src).cloned().unwrap_or_default();
                let mut ctx = Ctx {
                    pi,
                    src,
                    id,
                    targets: pc.targets.clone(),
                    it,
                    bf,
                    x,
                    paid: pc.paid,
                    showed: pc.showed,
                    legion: pc.legion,
                    from_hidden: pc.src_bf.is_some(),
                    from_hand: pc.from_hand,
                    ..Default::default()
                };
                if idx == usize::MAX {
                    // Disarm
                    let opts: Vec<u32> = bf
                        .map(|b| self.bfs[b].units.iter().filter(|u| self.foe(pi, u.ctrl)).map(|u| u.uid).collect())
                        .unwrap_or_default();
                    if let Ans::Uid(Some(t)) = self.ask(Req::PickUnit {
                        p: pi,
                        options: opts,
                        optional: false,
                        prompt: format!("Disarm {x}: give an enemy unit here -{x} Might this turn"),
                        ai: PickAi::Theirs,
                    })? {
                        if let Some(u) = self.unit_mut(t) {
                            u.minus += x;
                        }
                    }
                    return Ok(());
                }
                if idx == usize::MAX - 1 {
                    // Quick-Draw: attach to a unit you control
                    let opts: Vec<u32> = self.units().iter().filter(|u| u.ctrl == pi).map(|u| u.uid).collect();
                    if let Ans::Uid(Some(t)) = self.ask(Req::PickUnit {
                        p: pi,
                        options: opts,
                        optional: false,
                        prompt: format!("{}: attach to which unit?", def(id).name),
                        ai: PickAi::Mine,
                    })? {
                        self.attach(src, t);
                    }
                    return Ok(());
                }
                if idx == usize::MAX - 2 {
                    return self.weaponmaster(pi, src);
                }
                let Some(tr) = def(id).script.trigs.get(idx).cloned() else { return Ok(()) };
                let _ = &mut ctx;
                self.run_eff(&tr.eff, &mut ctx)?;
            }
            Trig::Vision => self.predict(pi, 1)?,
            Trig::Hunt(n) => {
                self.gain_xp(pi, n, "Hunt");
            }
            Trig::TempUnit(uid) => {
                if self.unit(uid).is_some() {
                    self.kill_unit(uid);
                }
            }
            Trig::TempGear(uid) => self.kill_gear(uid),
            Trig::EndReady(n) => {
                let mut k = n;
                for r in self.players[pi].runes.iter_mut() {
                    if r.exhausted && k > 0 {
                        r.exhausted = false;
                        k -= 1;
                    }
                }
                let s = self.sv(pi, "ready");
                self.log(Some(pi), format!("{s} {} rune(s)", n - k));
            }
        }
        Ok(())
    }
    /// Weaponmaster: you may pay an Equipment's Equip cost, less 1 Power of any domain, to attach it to me.
    fn weaponmaster(&mut self, pi: usize, me: u32) -> R<()> {
        let eq: Vec<u32> = self.players[pi]
            .gear
            .iter()
            .filter(|x| def(x.id).kw.equip.is_some() && x.attached != Some(me))
            .map(|x| x.uid)
            .collect();
        let afford: Vec<u32> = eq
            .into_iter()
            .filter(|&g| {
                let c = def(self.gear(g).unwrap().id).kw.equip.unwrap();
                if self.players[pi].xp < c.xp {
                    return false;
                }
                let mut cost = Cost {
                    energy: c.energy,
                    power: c.power,
                    dom: def(self.gear(g).unwrap().id).domain,
                    dom2: None,
                    rainbow: c.any_power,
                };
                if cost.rainbow > 0 {
                    cost.rainbow -= 1;
                } else if cost.power > 0 {
                    cost.power -= 1;
                }
                self.pay_plan(pi, &cost).is_some()
            })
            .collect();
        if afford.is_empty() || self.unit(me).is_none() {
            return Ok(());
        }
        let Ans::Uid(Some(g)) = self.ask(Req::PickUnit {
            p: pi,
            options: afford,
            optional: true,
            prompt: "Weaponmaster: attach an Equipment to this unit (its Equip cost, 1 Power less)?".into(),
            ai: PickAi::Best,
        })?
        else {
            return Ok(());
        };
        let gid = self.gear(g).unwrap().id;
        let c = def(gid).kw.equip.unwrap();
        let mut cost =
            Cost { energy: c.energy, power: c.power, dom: def(gid).domain, dom2: None, rainbow: c.any_power };
        if cost.rainbow > 0 {
            cost.rainbow -= 1;
        } else if cost.power > 0 {
            cost.power -= 1;
        }
        if let Some(plan) = self.pay_plan(pi, &cost) {
            if !self.spend_xp(pi, c.xp, "Weaponmaster") {
                return Ok(());
            }
            self.apply_pay(pi, &plan);
            self.attach(g, me);
        }
        Ok(())
    }
    pub(crate) fn attach(&mut self, gear: u32, unit: u32) {
        if self.unit(unit).is_none() {
            return;
        }
        let gn = self.name_of(gear);
        let un = self.name_of(unit);
        if let Some(x) = self.gear_mut(gear) {
            x.attached = Some(unit);
            x.at = None;
        }
        let c = self.unit(unit).map(|u| u.ctrl).unwrap_or(0);
        self.log(Some(c), format!("{gn} is attached to {un}"));
        self.fire(When::AttachedTo, c, Some(unit), None, gear as i32);
    }
    fn h_move(&mut self, pi: usize, uids: &[u32], dest: Dest) -> R<()> {
        // 144
        if !self.is_open_main(pi) {
            return illegal("Move units during your main phase");
        }
        if uids.is_empty() {
            return illegal("Select units");
        }
        for &id in uids {
            let Some(u) = self.unit(id) else { return illegal("Unit not found") };
            if u.ctrl != pi {
                return illegal("Not your unit");
            }
            if u.exhausted {
                return illegal(format!("{} is exhausted", def(u.id).name));
            }
            if !self.can_move_to(id, dest) {
                return illegal(format!("{} can't move there", def(u.id).name));
            }
        }
        let tax = self.move_tax(pi, uids.len(), dest);
        if tax.energy > 0 || tax.rainbow > 0 {
            let Some(plan) = self.pay_plan(pi, &tax) else {
                return illegal(format!("Moving there costs {} Energy and {} Power more", tax.energy, tax.rainbow));
            };
            self.apply_pay(pi, &plan);
        }
        let names: Vec<&str> = uids.iter().map(|id| self.name_of(*id)).collect();
        let to = match dest {
            Dest::Base => "base".to_string(),
            Dest::Bf(i) => self.bf_name(i).to_string(),
        };
        let s = self.sv(pi, "move");
        self.log(Some(pi), format!("{s} {} to {to}", names.join(", ")));
        self.fx(FxKind::Move(pi));
        for &id in uids {
            self.set_exhausted(id, true);
        }
        if uids.len() >= 3 {
            self.fire(When::YouExhaustThree, pi, None, None, uids.len() as i32);
        }
        for &id in uids {
            self.move_unit(id, dest);
        }
        self.settle() // 455
    }
    fn end_showdown(&mut self) -> R<()> {
        // 348
        let sd = self.showdown.clone().unwrap();
        if sd.combat {
            self.resolve_combat(&sd)?;
        } else {
            self.showdown = None;
            let mine = self.bfs[sd.bf].units.iter().any(|u| u.ctrl == sd.att);
            let others = self.bfs[sd.bf].units.iter().any(|u| u.ctrl != sd.att);
            if mine && !others {
                self.establish(sd.att, sd.bf);
            } else {
                self.bfs[sd.bf].contested = None;
            }
        }
        self.showdown = None;
        self.settle()
    }
    fn assign_list(&self, uids: &[u32], role: Role) -> Vec<AssignEntry> {
        uids.iter()
            .filter_map(|id| self.unit(*id))
            .map(|u| {
                let m = self.might_with(u, Some(Some(role)), None);
                AssignEntry {
                    uid: u.uid,
                    name: def(u.id).name,
                    might: m,
                    damage: u.damage,
                    lethal: (m - u.damage).max(1),
                    tank: self.tank(u),
                    backline: self.backline(u),
                }
            })
            .collect()
    }
    fn resolve_combat(&mut self, sd: &Showdown) -> R<()> {
        // 467-468
        let (att, dfd, bi) = (sd.att, sd.def, sd.bf);
        let a: Vec<u32> = self.bfs[bi].units.iter().filter(|u| u.ctrl == att).map(|u| u.uid).collect();
        let d: Vec<u32> = self.bfs[bi].units.iter().filter(|u| u.ctrl == dfd).map(|u| u.uid).collect();
        if !a.is_empty() && !d.is_empty() {
            let sum = |g: &Game, ids: &[u32]| {
                ids.iter()
                    .filter_map(|i| g.unit(*i))
                    .map(|u| if u.stunned || g.no_combat_damage(u) { 0 } else { g.might(u).max(0) })
                    .sum::<i32>()
            };
            let (ad, dd) = (sum(self, &a), sum(self, &d));
            let (x, y) = (self.sv(att, "deal"), self.sv(dfd, "deal"));
            self.log(Some(att), format!("Combat at {}: {x} {ad}, {y} {dd}", self.bf_name(bi)));
            // 467.2.c: starting with the Attacker, each player assigns their damage (not dealt yet)
            let mut dl = self.assign_list(&d, Role::Def);
            let mut al = self.assign_list(&a, Role::Att);
            let surfer =
                |g: &Game, ids: &[u32]| ids.iter().any(|&x| g.unit(x).is_some_and(|u| def(u.id).name == "Dune Surfer"));
            if surfer(self, &a) {
                for e in dl.iter_mut() {
                    e.tank = false;
                }
            }
            if surfer(self, &d) {
                for e in al.iter_mut() {
                    e.tank = false;
                }
            }
            let dragon = |g: &Game, p: usize| g.units().iter().any(|u| u.ctrl == p && def(u.id).name == "Elder Dragon");
            if dragon(self, att) {
                for e in dl.iter_mut() {
                    e.lethal = 1;
                }
            }
            if dragon(self, dfd) {
                for e in al.iter_mut() {
                    e.lethal = 1;
                }
            }
            let lethal: std::collections::HashMap<u32, i32> =
                dl.iter().chain(al.iter()).map(|e| (e.uid, e.lethal)).collect();
            let amap = if ad > 0 {
                match self.ask(Req::Assign {
                    p: att,
                    total: ad,
                    list: dl,
                    attacker: true,
                    bf: bi,
                    prompt: format!("Assign {ad} combat damage to the defenders"),
                })? {
                    Ans::Assign(m) => m,
                    _ => vec![],
                }
            } else {
                vec![]
            };
            let dmap = if dd > 0 {
                match self.ask(Req::Assign {
                    p: dfd,
                    total: dd,
                    list: al,
                    attacker: false,
                    bf: bi,
                    prompt: format!("Assign {dd} combat damage to the attackers"),
                })? {
                    Ans::Assign(m) => m,
                    _ => vec![],
                }
            } else {
                vec![]
            };
            let ex = |m: &Vec<(u32, i32)>| {
                m.iter().map(|(u, n)| (n - lethal.get(u).copied().unwrap_or(1)).max(0)).sum::<i32>()
            };
            self.excess = vec![0; self.players.len()];
            self.excess[att] = ex(&amap);
            self.excess[dfd] = ex(&dmap);
            let hurt: Vec<u32> = amap.iter().chain(dmap.iter()).filter(|x| x.1 > 0).map(|x| x.0).collect();
            self.combat_hurt = hurt;
            for (uid, n) in amap.into_iter().chain(dmap) {
                self.deal_damage(uid, n);
            } // 467.2.d
            for _ in 0..60 {
                let dead: Vec<u32> = self.bfs[bi]
                    .units
                    .iter()
                    .filter(|u| u.damage > 0 && (u.damage >= self.might(u) || self.elder(u)))
                    .map(|u| u.uid)
                    .collect();
                if dead.is_empty() {
                    break;
                }
                for id in dead {
                    if !self.try_save(id)? {
                        self.kill_unit(id);
                    }
                }
            }
        }
        let a_left = self.bfs[bi].units.iter().any(|u| u.ctrl == att);
        let d_left = self.bfs[bi].units.iter().any(|u| u.ctrl == dfd);
        // 468.3: you win only if your units are the only ones left. Both left (attackers recalled) or
        // neither left is No Result, so no "win a combat" effects fire.
        let winner = if a_left && !d_left {
            Some(att)
        } else if d_left && !a_left {
            Some(dfd)
        } else {
            None
        };
        if let Some(w) = winner {
            let mine: Vec<u32> = self.bfs[bi].units.iter().filter(|u| u.ctrl == w).map(|u| u.uid).collect();
            for u in mine.clone() {
                self.fire(When::WinCombat, w, Some(u), Some(bi), 0);
            }
            let xp: i32 = self.players[w].win_xp.iter().filter(|(u, _)| mine.contains(u)).map(|x| x.1).sum();
            if xp > 0 {
                self.gain_xp(w, xp, "Winning the combat");
            }
            self.fire(When::YouWinCombat, w, None, Some(bi), 0);
        }
        self.showdown = None;
        let fought: Vec<u32> = a.iter().chain(d.iter()).copied().filter(|&x| self.unit(x).is_some()).collect();
        for x in fought {
            let hurt = self.combat_hurt.contains(&x) as i32;
            let c = self.unit(x).map(|u| u.ctrl).unwrap_or(0);
            self.fire(When::CombatEnds, c, Some(x), Some(bi), hurt);
        }
        for p in self.players.iter_mut() {
            for u in p.base.iter_mut() {
                u.damage = 0;
            }
        } // 468.1.a.1 Heal all Units
        for b in self.bfs.iter_mut() {
            for u in b.units.iter_mut() {
                u.damage = 0;
            }
        }
        let solari =
            a_left && d_left && self.players[att].gear.iter().any(|x| def(x.id).name == "Symbol of the Solari");
        if solari {
            let ids: Vec<u32> = self.bfs[bi].units.iter().map(|u| u.uid).collect();
            for id in ids {
                self.recall(id);
            }
            self.log(Some(att), "Symbol of the Solari: the tie recalls all units");
            self.bfs[bi].contested = None;
        } else if a_left && d_left {
            let ids: Vec<u32> = self.bfs[bi].units.iter().filter(|u| u.ctrl == att).map(|u| u.uid).collect();
            for id in ids {
                self.recall(id);
            }
            self.log(Some(att), "Defenders hold. Attackers are recalled to base");
            self.bfs[bi].ctrl = Some(dfd);
            self.bfs[bi].contested = None;
        } else if a_left {
            self.establish(att, bi);
        } else if d_left {
            self.bfs[bi].ctrl = Some(dfd);
            self.bfs[bi].contested = None;
            let s = self.sv(dfd, "keep");
            self.log(Some(dfd), format!("{s} {}", self.bf_name(bi)));
        } else {
            self.bfs[bi].ctrl = None;
            self.bfs[bi].contested = None;
        }
        Ok(())
    }
    fn h_end_turn(&mut self, pi: usize) -> R<()> {
        if !self.is_open_main(pi) {
            return illegal("You can end your turn when nothing is pending");
        }
        let s = self.sv(pi, "end");
        self.log(Some(pi), format!("{s} turn"));
        let p = &self.players[pi];
        self.tells.push(crate::belief::Tell {
            player: pi,
            turn: self.turn_num,
            ready: p.runes.iter().filter(|r| !r.exhausted).count().min(255) as u8,
            played: p.played.min(255) as u8,
            hand: p.hand.len().min(255) as u8,
        });
        if self.tells.len() > 64 {
            self.tells.drain(..32);
        }
        self.step = Step::Ending;
        self.run_steps()
    }
    /// Turn steps (315-317). Pauses whenever triggers put items on the chain.
    fn run_steps(&mut self) -> R<()> {
        for _ in 0..20 {
            if let Some(top) = self.chain.last() {
                self.priority = Some(top.pi);
                self.passes = 0;
                return Ok(());
            }
            let pi = self.active;
            match self.step {
                Step::Start => {
                    self.turn_num += 1;
                    self.players[pi].turns += 1;
                    self.priority = None;
                    for p in self.players.iter_mut() {
                        p.discarded = 0;
                        p.played = 0;
                        p.deaths = 0;
                        p.once.clear();
                        p.hidden_played = 0;
                        p.next_less = 0;
                        p.next_less_a = 0;
                        p.circle_used = false;
                        p.next_unit_ready = false;
                        p.bf_plays = 0;
                        p.flow_grant.clear();
                        p.next_accel = false;
                        p.win_xp.clear();
                        p.equip_played = false;
                        p.enemy_chosen = 0;
                        p.decree = false;
                        p.death_gold.clear();
                        p.retreat.clear();
                        p.units_ready = false;
                        p.prevent_dmg = false;
                        p.locked = false;
                        p.next_bonus = 0;
                        p.guillotine.clear();
                        p.rally = false;
                        p.ward.clear();
                        p.spent4 = false;
                        p.xp_gained = false;
                        p.hold_points = 0;
                        p.unit_tax = 0;
                        p.caress = false;
                        p.gear_deaths = 0;
                        p.drawn = 0;
                        p.trash_ok.clear();
                        p.spells_played = 0;
                        p.death_channel.clear();
                        p.free_hide = false;
                        p.fanfare = 0;
                        p.ekko = false;
                        p.next_spell_less = 0;
                        p.played_kinds = 0;
                        p.power_spent = 0;
                        p.banish_on_death.clear();
                        p.armory.clear();
                        p.next_buff = false;
                        p.repeat_next = false;
                    }
                    let n = self.players.len();
                    self.reveal_facedown = vec![false; n];
                    self.scored = vec![vec![]; n];
                    // 2v2: what the teammate holds now can't be conquered by this team this turn
                    self.ally_held = match self.ally(pi) {
                        Some(a) if self.mode == Mode::Duo => {
                            (0..self.bfs.len()).filter(|&i| self.bfs[i].ctrl == Some(a)).collect()
                        }
                        _ => vec![],
                    };
                    let t = self.players[pi].turns;
                    let nm = self.players[pi].name.clone();
                    self.log(Some(pi), format!("— {nm}: turn {t} —"));
                    self.fx(FxKind::Turn(pi));
                    // Awaken (315.1)
                    {
                        let p = &mut self.players[pi];
                        for r in p.runes.iter_mut() {
                            r.exhausted = false;
                        }
                        for x in p.gear.iter_mut() {
                            x.exhausted = false;
                        }
                        p.legend.exhausted = false;
                    }
                    let raider = self.units().iter().any(|u| def(u.id).name == "Firebrand Raider");
                    if !raider {
                        for id in self.unit_uids() {
                            if self.unit(id).unwrap().ctrl == pi {
                                if let Some(u) = self.unit_mut(id) {
                                    u.exhausted = false;
                                }
                            }
                        }
                    }
                    // Beginning (315.2.a): Temporary first (816), then other start-of-phase triggers
                    let temps: Vec<(u32, &'static str)> = self
                        .units()
                        .iter()
                        .filter(|u| u.ctrl == pi && u.temporary && !self.leblanc_here(u))
                        .map(|u| (u.uid, def(u.id).name))
                        .collect();
                    for (id, nm) in temps {
                        self.trig(pi, &format!("{nm} (Temporary)"), Trig::TempUnit(id));
                    }
                    let tg: Vec<(u32, &'static str)> =
                        self.players[pi].gear.iter().filter(|x| x.temporary).map(|x| (x.uid, def(x.id).name)).collect();
                    for (id, nm) in tg {
                        self.trig(pi, &format!("{nm} (Temporary)"), Trig::TempGear(id));
                    }
                    self.fire(When::Begin, pi, None, None, 0);
                    // Sealed: no Legend and no Chosen Champion draws one more on the first Beginning Phase (CR 602.4.a.5.b)
                    if self.players[pi].turns == 1
                        && crate::sealed::bare(self.players[pi].legend.id, self.players[pi].champion_id)
                    {
                        let s = self.sv(pi, "draw");
                        self.log(Some(pi), format!("{s} 1 extra (no Legend or Chosen Champion)"));
                        self.draw(pi, 1);
                    }
                    self.step = Step::Scoring;
                    self.state_cleanup()?;
                }
                Step::Scoring => {
                    // 315.2.b
                    for i in 0..self.bfs.len() {
                        if self.bfs[i].ctrl == Some(pi) {
                            let s = self.sv(pi, "hold");
                            self.log(Some(pi), format!("{s} {}", self.bf_name(i)));
                            self.score(pi, i, "hold");
                            for c in std::mem::take(&mut self.players[pi].ashe_return) {
                                self.log(Some(pi), format!("{} returns to hand (Ashe)", def(c.id).name));
                                self.players[pi].banished.retain(|x| x.uid != c.uid);
                                self.players[pi].hand.push(c);
                            }
                            let times = 1 + self.bfs[i]
                                .units
                                .iter()
                                .filter(|u| u.ctrl == pi && def(u.id).name == "Blue Sentinel")
                                .count();
                            for _ in 0..times {
                                self.fire(When::HoldHere, pi, None, Some(i), 0);
                                self.fire(When::YouHold, pi, None, Some(i), 0);
                                let mine: Vec<u32> =
                                    self.bfs[i].units.iter().filter(|u| u.ctrl == pi).map(|u| u.uid).collect();
                                for u in mine {
                                    self.fire(When::Hold, pi, Some(u), Some(i), 0);
                                }
                            }
                            self.hunt(pi, i);
                            // Deploy: an opponent holding here kills the gear deployed here
                            let dead: Vec<u32> = self
                                .opps(pi)
                                .iter()
                                .flat_map(|&o| {
                                    self.players[o]
                                        .gear
                                        .iter()
                                        .filter(|x| x.at == Some(i) && x.attached.is_none())
                                        .map(|x| x.uid)
                                        .collect::<Vec<_>>()
                                })
                                .collect();
                            for gid in dead {
                                self.kill_gear(gid);
                            }
                        }
                    }
                    self.step = Step::Channel;
                    self.state_cleanup()?;
                }
                Step::Channel => {
                    let extra = if self.mode.multi() { pi == self.prev_seat(self.first) } else { pi != self.first };
                    let mut n = 2 + if self.players[pi].turns == 1 && extra { 1 } else { 0 };
                    if self.units().iter().any(|u| {
                        def(u.id).name == "Sandstone Chimera" && matches!(self.loc_of(u.uid), Some(Loc::Bf(_)))
                    }) {
                        n = 1;
                    }
                    self.channel(pi, n, false);
                    self.fire(When::YouChannel, pi, None, None, n as i32);
                    self.step = Step::Draw;
                } // 315.3, 487.7
                Step::Draw => {
                    // 315.4
                    let skip = self.mode.multi() && pi == self.first && self.players[pi].turns == 1;
                    if !self.players[pi].endless && !skip {
                        self.draw(pi, 1);
                    }
                    self.step = Step::Main;
                    for p in self.players.iter_mut() {
                        p.pool_e = 0;
                        p.pool_p = 0;
                        p.pool_dom.clear();
                        p.pool_r.clear();
                    } // 316.3
                    self.fire(When::MainStart, pi, None, None, 0);
                    self.state_cleanup()?;
                    if self.chain.is_empty() {
                        self.priority = Some(pi);
                        self.passes = 0;
                        return Ok(());
                    }
                }
                Step::Ending => {
                    // 317.1
                    for x in std::mem::take(&mut self.players[pi].doomed) {
                        if self.unit(x).is_some() {
                            let n = self.name_of(x);
                            self.log(Some(pi), format!("{n} dies at end of turn (Ekko)"));
                            self.kill_unit(x);
                        }
                    }
                    self.players[pi].from_banish.clear();
                    let nb = std::mem::take(&mut self.players[pi].end_bombs);
                    if nb > 0 && !self.bfs.is_empty() {
                        let bi = self.bfs.iter().position(|b| b.ctrl == Some(pi)).unwrap_or(0);
                        for _ in 0..nb {
                            self.token(pi, Cid::named("Bomb"), Dest::Bf(bi), false, false);
                        }
                    }
                    if self.end_ready[pi] > 0 {
                        let n = self.end_ready[pi];
                        self.end_ready[pi] = 0;
                        self.trig(pi, "Ready runes", Trig::EndReady(n));
                    }
                    self.fire(When::EndTurn, pi, None, None, 0);
                    self.step = Step::Expire;
                    self.state_cleanup()?;
                }
                Step::Expire => {
                    // 317.2
                    let clear = |u: &mut Unit| {
                        u.damage = 0;
                        u.temp = 0;
                        u.minus = 0;
                        u.stunned = false;
                        u.set_might = None;
                        u.no_move = false;
                        u.kws.retain(|k| k.1);
                    };
                    for p in self.players.iter_mut() {
                        for u in p.base.iter_mut() {
                            clear(u);
                        }
                        p.pool_e = 0;
                        p.pool_p = 0;
                        p.pool_dom.clear();
                        p.pool_r.clear();
                    }
                    for b in self.bfs.iter_mut() {
                        for u in b.units.iter_mut() {
                            clear(u);
                        }
                    }
                    self.granted_acts.clear();
                    self.granted_trigs.clear();
                    self.dead.clear();
                    self.double_dmg.clear();
                    self.ksante.clear();
                    for p in 0..self.players.len() {
                        for x in std::mem::take(&mut self.players[p].reempower) {
                            if let Some(u) = self.unit_mut(x) {
                                u.empowered = true;
                            }
                        }
                    }
                    for p in 0..self.players.len() {
                        for x in std::mem::take(&mut self.players[p].borrowed) {
                            if let Some((mut u, _)) = self.take_unit(x) {
                                u.ctrl = u.owner;
                                let nm = def(u.id).name;
                                self.put_unit(u, Dest::Base);
                                self.log(Some(p), format!("{nm} returns to its owner and is recalled"));
                            }
                        }
                    }
                    for p in 0..self.players.len() {
                        for x in std::mem::take(&mut self.players[p].disempower) {
                            if let Some(u) = self.unit_mut(x) {
                                u.empowered = false;
                            } else if let Some(g) = self.gear_mut(x) {
                                g.empowered = false;
                            }
                        }
                    }
                    if self.players[pi].extra_turns > 0 {
                        self.players[pi].extra_turns -= 1;
                        let s = self.sv(pi, "take");
                        self.log(Some(pi), format!("{s} an extra turn"));
                    } else {
                        self.active = self.next_seat(pi);
                    }
                    self.step = Step::Start;
                }
                Step::Main => {
                    self.priority = Some(pi);
                    return Ok(());
                }
                Step::Pre => return Ok(()),
            }
        }
        Ok(())
    }
}

// ============================================================================ damage assignment helpers (467.2.c)
/// Kill as many as possible (Tank first, Backline last, smallest lethal first); excess on the last unit.
pub fn auto_assign(list: &[AssignEntry], total: i32) -> Vec<(u32, i32)> {
    let rank = |x: &AssignEntry| {
        if x.tank {
            0
        } else if x.backline {
            2
        } else {
            1
        }
    };
    let mut order: Vec<&AssignEntry> = list.iter().collect();
    order.sort_by_key(|x| (rank(x), x.lethal));
    let mut map: Vec<(u32, i32)> = vec![];
    let mut left = total;
    for x in &order {
        if left <= 0 {
            break;
        }
        let n = x.lethal.min(left);
        map.push((x.uid, n));
        left -= n;
    }
    if left > 0 {
        if let Some(last) = order.last() {
            if let Some(e) = map.iter_mut().find(|e| e.0 == last.uid) {
                e.1 += left;
            } else {
                map.push((last.uid, left));
            }
        }
    }
    map
}
/// None if the assignment is legal, otherwise the reason.
pub fn assign_error(list: &[AssignEntry], total: i32, map: &[(u32, i32)]) -> Option<&'static str> {
    let amt = |uid: u32| map.iter().filter(|e| e.0 == uid).map(|e| e.1).sum::<i32>();
    if map.iter().any(|e| e.1 < 0) {
        return Some("Bad amount");
    }
    if map.iter().any(|e| e.1 > 0 && !list.iter().any(|x| x.uid == e.0)) {
        return Some("Unknown unit");
    }
    if list.iter().map(|x| amt(x.uid)).sum::<i32>() != total {
        return Some("Assign all of your damage");
    }
    if list.iter().filter(|x| amt(x.uid) > 0 && amt(x.uid) < x.lethal).count() > 1 {
        return Some("Finish lethal damage on one unit before starting another");
    }
    let all_full = list.iter().all(|x| amt(x.uid) >= x.lethal);
    if !all_full && list.iter().any(|x| amt(x.uid) > x.lethal) {
        return Some("No extra damage until every unit has lethal assigned");
    }
    // 467.2.c.8: a unit with both Tank and Backline follows one of them, the assigner's choice,
    // so the assignment is fine if some choice for those units satisfies every ordering rule.
    let both: Vec<usize> = (0..list.len()).filter(|&i| list[i].tank && list[i].backline).collect();
    let mut first_err = None;
    for mask in 0..(1u32 << both.len().min(8)) {
        let flags: Vec<(bool, bool)> = (0..list.len())
            .map(|i| match both.iter().position(|&b| b == i) {
                Some(k) => {
                    if mask >> k & 1 == 1 {
                        (true, false)
                    } else {
                        (false, true)
                    }
                }
                None => (list[i].tank, list[i].backline),
            })
            .collect();
        let tank_bad = (0..list.len()).any(|i| flags[i].0 && amt(list[i].uid) < list[i].lethal)
            && (0..list.len()).any(|i| !flags[i].0 && amt(list[i].uid) > 0);
        let back_bad = (0..list.len()).any(|i| flags[i].1 && amt(list[i].uid) > 0)
            && (0..list.len()).any(|i| !flags[i].1 && amt(list[i].uid) < list[i].lethal);
        if !tank_bad && !back_bad {
            return None;
        }
        if first_err.is_none() {
            first_err = Some(if tank_bad {
                "Tank units must be assigned lethal damage first"
            } else {
                "Backline units are assigned damage last"
            });
        }
    }
    first_err
}
