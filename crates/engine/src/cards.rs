//! Card definitions. Every catalog card (`data/cards.json`) has a `CardDef`: its stats come from
//! the catalog, its printed keywords are read from the rules text, and its behavior is the
//! `Script` registered for it in `scripts/`. A card is playable once it has a script.

use crate::catalog::{catalog, norm_name, CardData};
use crate::script::{ACost, Script};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Dom {
    Fury,
    Calm,
    Mind,
    Body,
    Chaos,
    Order,
}

impl Dom {
    pub const ALL: [Dom; 6] = [Dom::Fury, Dom::Calm, Dom::Mind, Dom::Body, Dom::Chaos, Dom::Order];
    pub fn name(self) -> &'static str {
        match self {
            Dom::Fury => "Fury",
            Dom::Calm => "Calm",
            Dom::Mind => "Mind",
            Dom::Body => "Body",
            Dom::Chaos => "Chaos",
            Dom::Order => "Order",
        }
    }
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Dom::Fury => [229, 72, 77],
            Dom::Calm => [72, 190, 128],
            Dom::Mind => [61, 139, 253],
            Dom::Body => [240, 142, 58],
            Dom::Chaos => [160, 108, 243],
            Dom::Order => [227, 179, 65],
        }
    }
    pub fn parse(s: &str) -> Option<Dom> {
        Dom::ALL.into_iter().find(|d| d.name().eq_ignore_ascii_case(s.trim()))
    }
    /// Gallery rune letters: R G B O P Y.
    pub fn from_letter(c: &str) -> Option<Dom> {
        Some(match c {
            "R" => Dom::Fury,
            "G" => Dom::Calm,
            "B" => Dom::Mind,
            "O" => Dom::Body,
            "P" => Dom::Chaos,
            "Y" => Dom::Order,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CType {
    Legend,
    Unit,
    Spell,
    Gear,
    Battlefield,
    Rune,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Timing {
    Normal,
    Action,
    Reaction,
}

/// A card: its index in the catalog.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord, Default)]
pub struct Cid(pub u16);
/// How many cards there are (every `Cid` is below it).
pub fn catalog_len() -> usize {
    catalog().cards.len()
}
impl Cid {
    /// Look a card up by its full name ("Jinx, Demolitionist"). Panics if unknown: for tests and scripts.
    pub fn named(name: &str) -> Cid {
        Cid::find(name).unwrap_or_else(|| panic!("unknown card name: {name}"))
    }
    pub fn find(name: &str) -> Option<Cid> {
        catalog().by_name(name).map(|i| Cid(i as u16))
    }
    pub fn idx(self) -> usize {
        self.0 as usize
    }
}

/// Printed keywords read from the card's text (keywords at the start of a line, not behind a
/// condition like [Level 6][>] or [Empowered][>], which the script handles).
#[derive(Clone, Debug, Default)]
pub struct Kw {
    pub accelerate: bool,
    pub assault: i32,
    pub shield: i32,
    pub tank: bool,
    pub ganking: bool,
    pub deflect: i32,
    pub hidden: bool,
    pub vision: i32,
    pub backline: bool,
    pub ambush: bool,
    pub hunt: i32,
    pub temporary: bool,
    pub deathknell: bool,
    pub deploy: bool,
    pub unique: bool,
    pub weaponmaster: bool,
    pub quick_draw: bool,
    pub disarm: i32,
    pub equip: Option<ACost>,
    pub empower: Option<ACost>,
    /// Flow (energy, power) and Repeat (energy, power) costs.
    /// (Energy, Power of the card's domain [C], Power of any domain [A]).
    pub flow: Option<(i32, i32, i32)>,
    pub repeat: Option<(i32, i32, i32)>,
    pub reaction: bool,
    pub action: bool,
}

#[derive(Debug)]
pub struct CardDef {
    pub id: Cid,
    pub name: &'static str,
    pub short: &'static str,
    pub ctype: CType,
    pub domain: Option<Dom>,
    pub domains: [Option<Dom>; 2],
    pub energy: i32,
    pub power: i32,
    pub might: i32,
    pub champion: bool,
    pub signature: bool,
    pub token: bool,
    pub equipment: bool,
    pub timing: Timing,
    pub hidden: bool,
    pub accelerate: bool,
    pub assault: i32,
    pub shield: i32,
    pub ganking: bool,
    pub tank: bool,
    pub vision: bool,
    pub deathknell: bool,
    pub kw: Kw,
    pub tags: Vec<String>,
    /// Rules text, readable (symbols spelled out).
    pub text: &'static str,
    pub script: Script,
    pub scripted: bool,
}

impl CardDef {
    pub fn has_tag(&self, t: &str) -> bool {
        self.tags.iter().any(|x| x.eq_ignore_ascii_case(t))
    }
}

static DEFS: OnceLock<Vec<CardDef>> = OnceLock::new();

pub fn defs() -> &'static [CardDef] {
    DEFS.get_or_init(|| {
        let cat = catalog();
        let scripts = crate::scripts::registry();
        cat.cards
            .iter()
            .enumerate()
            .map(|(i, c)| build(Cid(i as u16), c, scripts.get(&norm_name(&c.full)).cloned()))
            .collect()
    })
}
pub fn def(id: Cid) -> &'static CardDef {
    &defs()[id.idx()]
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

fn build(id: Cid, c: &CardData, script: Option<Script>) -> CardDef {
    let ctype = match c.ctype.as_str() {
        "Legend" => CType::Legend,
        "Unit" => CType::Unit,
        "Spell" => CType::Spell,
        "Gear" => CType::Gear,
        "Battlefield" => CType::Battlefield,
        "Rune" => CType::Rune,
        _ => CType::Other,
    };
    let doms: Vec<Dom> = c.domains.iter().filter_map(|d| Dom::parse(d)).collect();
    let kw = parse_kw(&c.text, &doms);
    let timing = if kw.reaction {
        Timing::Reaction
    } else if kw.action {
        Timing::Action
    } else {
        Timing::Normal
    };
    let short = if c.supers.iter().any(|s| s == "Champion") || ctype == CType::Legend {
        c.name.clone()
    } else {
        c.name.clone()
    };
    let scripted = script.is_some();
    CardDef {
        id,
        name: leak(c.full.clone()),
        short: leak(short),
        ctype,
        domain: doms.first().copied(),
        domains: [doms.first().copied(), doms.get(1).copied()],
        energy: c.energy.unwrap_or(0),
        power: c.power.unwrap_or(0),
        might: c.might.unwrap_or(0),
        champion: c.supers.iter().any(|s| s == "Champion"),
        signature: c.supers.iter().any(|s| s == "Signature"),
        token: c.supers.iter().any(|s| s == "Token"),
        equipment: c.tags.iter().any(|t| t == "Equipment"),
        timing,
        hidden: kw.hidden,
        accelerate: kw.accelerate,
        assault: kw.assault,
        shield: kw.shield,
        ganking: kw.ganking,
        tank: kw.tank,
        vision: kw.vision > 0,
        deathknell: kw.deathknell,
        kw,
        tags: c.tags.clone(),
        text: leak(c.pretty_text()),
        script: script.unwrap_or_default(),
        scripted,
    }
}

/// Parse a cost written in gallery symbols: "[2][C]", "[A]", "[1][C][C]".
pub fn parse_cost(s: &str, doms: &[Dom]) -> ACost {
    let mut c = crate::script::cost();
    // "Spend 1 XP" (Shepherd's Heirloom's Equip)
    if let Some(i) = s.find("Spend ") {
        if let Some(n) = s[i + 6..].split_whitespace().next().and_then(|w| w.parse::<i32>().ok()) {
            if s[i + 6..].split_whitespace().nth(1) == Some("XP") {
                c.xp = n;
            }
        }
    }
    let mut rest = s;
    while let Some(a) = rest.find('[') {
        let Some(b) = rest[a..].find(']') else { break };
        let sym = &rest[a + 1..a + b];
        if let Ok(n) = sym.parse::<i32>() {
            c.energy += n;
        } else if sym == "A" {
            c.any_power += 1;
        } else if sym == "C" {
            c.power += 1;
        } else if Dom::from_letter(sym).is_some() {
            if doms.contains(&Dom::from_letter(sym).unwrap()) {
                c.power += 1;
            } else {
                c.any_power += 1;
            }
        } else if sym == "T" || sym == "E" {
            c.exhaust = true;
        }
        rest = &rest[a + b + 1..];
    }
    c
}

pub fn parse_kw(text: &str, doms: &[Dom]) -> Kw {
    let mut k = Kw::default();
    for line in text.lines() {
        let l = line.trim();
        // keywords standing at the start of the line, one after another
        let mut rest = l;
        loop {
            if !rest.starts_with('[') {
                break;
            }
            let Some(end) = rest.find(']') else { break };
            let tok = &rest[1..end];
            let after = rest[end + 1..].trim_start();
            if after.starts_with("[>]") || after.starts_with("[>>]") {
                break;
            } // conditional: [Level 6][>] ...
            let (name, num) = match tok.rsplit_once(' ') {
                Some((a, b)) if b.parse::<i32>().is_ok() => (a, b.parse::<i32>().unwrap()),
                _ => (tok, 1),
            };
            match name {
                "Accelerate" => k.accelerate = true,
                "Assault" => k.assault += num,
                "Shield" => k.shield += num,
                "Tank" => k.tank = true,
                "Ganking" => k.ganking = true,
                "Deflect" => k.deflect += num,
                "Hidden" => k.hidden = true,
                "Vision" => k.vision += 1,
                "Backline" => k.backline = true,
                "Ambush" => k.ambush = true,
                "Hunt" => k.hunt += num,
                "Temporary" => k.temporary = true,
                "Deploy" => k.deploy = true,
                "Unique" => k.unique = true,
                "Weaponmaster" => k.weaponmaster = true,
                "Quick-Draw" => k.quick_draw = true,
                "Disarm" => k.disarm += num,
                "Reaction" => k.reaction = true,
                "Action" => k.action = true,
                "Deathknell" => {
                    k.deathknell = true;
                    break;
                }
                "Equip" => {
                    let body = after.trim_start_matches('—').trim();
                    let cost_part = body.split('(').next().unwrap_or("");
                    let mut c = parse_cost(cost_part, doms);
                    if cost_part.contains("exhaust a friendly unit") {
                        c.exhaust_friendly = true;
                    }
                    if let Some(i) = cost_part.find("Recycle ") {
                        if let Some(n) =
                            cost_part[i + 8..].split_whitespace().next().and_then(|w| w.parse::<usize>().ok())
                        {
                            c.recycle_trash = n;
                        }
                    }
                    k.equip = Some(c);
                    break;
                }
                "Empower" => {
                    k.empower = Some(parse_cost(after.split('(').next().unwrap_or(""), doms));
                    break;
                }
                "Flow" => {
                    let c = parse_cost(after.split('(').next().unwrap_or(""), doms);
                    k.flow = Some((c.energy, c.power, c.any_power));
                    break;
                }
                "Repeat" => {
                    let c = parse_cost(after.split('(').next().unwrap_or(""), doms);
                    k.repeat = Some((c.energy, c.power, c.any_power));
                    break;
                }
                _ => break,
            }
            rest = after;
            if rest.starts_with('(') || rest.is_empty() {
                break;
            }
        }
        if l.starts_with("[Deathknell]") {
            k.deathknell = true;
        }
    }
    k
}

// ---------------------------------------------------------------------------- starter decks
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeckId {
    Jinx,
    Viktor,
}

pub struct DeckDef {
    pub name: &'static str,
    pub blurb: &'static str,
    pub legend: &'static str,
    pub champion: &'static str,
    pub domains: [Dom; 2],
    pub main: &'static [(&'static str, usize)],
    pub runes: [(Dom, usize); 2],
    pub bfs: [&'static str; 3],
}

/// A deck the engine can play: every card in it is scripted.
/// Built from the starter decks or from an imported list (`decks::Deck::playable`).
#[derive(Clone, Debug, PartialEq)]
pub struct DeckList {
    pub name: String,
    pub legend: Cid,
    pub champion: Cid,
    /// Main deck including the Chosen Champion's copies.
    pub main: Vec<(Cid, usize)>,
    pub runes: Vec<(Dom, usize)>,
    pub bfs: Vec<Cid>,
}

impl DeckId {
    pub fn list(self) -> DeckList {
        let d = deck(self);
        DeckList {
            name: d.name.to_string(),
            legend: Cid::named(d.legend),
            champion: Cid::named(d.champion),
            main: d.main.iter().map(|(n, k)| (Cid::named(n), *k)).collect(),
            runes: d.runes.to_vec(),
            bfs: d.bfs.iter().map(|n| Cid::named(n)).collect(),
        }
    }
}

pub fn deck(id: DeckId) -> &'static DeckDef {
    use Dom::*;
    static JINX: DeckDef = DeckDef {
        name: "Jinx — Fury / Chaos",
        blurb: "Aggro. Discard for value, hit hard and fast.",
        legend: "Jinx, Loose Cannon",
        champion: "Jinx, Demolitionist",
        domains: [Fury, Chaos],
        main: &[
            ("Jinx, Demolitionist", 1),
            ("Vi, Destructive", 1),
            ("Chemtech Enforcer", 3),
            ("Traveling Merchant", 3),
            ("Flame Chompers", 3),
            ("Cemetery Attendant", 2),
            ("Raging Soul", 3),
            ("Blazing Scorcher", 2),
            ("Undercover Agent", 2),
            ("Brazen Buccaneer", 3),
            ("Magma Wurm", 1),
            ("Rhasa the Sunderer", 1),
            ("Gust", 3),
            ("Fight or Flight", 3),
            ("Get Excited!", 2),
            ("Void Seeker", 2),
            ("Fading Memories", 2),
            ("Scrapheap", 3),
        ],
        runes: [(Fury, 6), (Chaos, 6)],
        bfs: ["Targon's Peak", "Zaun Warrens", "Reaver's Row"],
    };
    static VIKTOR: DeckDef = DeckDef {
        name: "Viktor — Mind / Order",
        blurb: "Go wide with Recruits, win with tricks.",
        legend: "Viktor, Herald of the Arcane",
        champion: "Viktor, Innovator",
        domains: [Mind, Order],
        main: &[
            ("Viktor, Innovator", 1),
            ("Heimerdinger, Inventor", 1),
            ("Soaring Scout", 3),
            ("Ravenbloom Student", 3),
            ("Eager Apprentice", 3),
            ("Noxian Drummer", 3),
            ("Cruel Patron", 3),
            ("Jeweled Colossus", 2),
            ("Wraith of Echoes", 1),
            ("Stupefy", 2),
            ("Cull the Weak", 3),
            ("Hidden Blade", 2),
            ("Smoke Screen", 2),
            ("Back to Back", 2),
            ("Sprite Call", 2),
            ("Consult the Past", 2),
            ("Grand Strategem", 1),
            ("Orb of Regret", 2),
            ("Mushroom Pouch", 2),
        ],
        runes: [(Mind, 6), (Order, 6)],
        bfs: ["Trifarian War Camp", "The Grand Plaza", "Altar to Unity"],
    };
    match id {
        DeckId::Jinx => &JINX,
        DeckId::Viktor => &VIKTOR,
    }
}
