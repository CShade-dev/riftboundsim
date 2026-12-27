//! The board's choreography: what the engine's effects look like.
//!
//! The engine reports what happened (`g.fx`: a card resolving, damage, a death, a champion entering,
//! a conquest...). [`App::cine_fx`] turns each batch into a short sequence on the board, in order:
//! - a **spell** shows its card in the middle when it's a big one, then its effect travels from the
//!   card (or the caster's legend) to every unit it hits, in the spell's own look (a meteor, a beam,
//!   a rocket, lightning from above...): see [`spell_look`];
//! - a **champion** played makes an entrance: its card large in the middle, its name, an effect of its
//!   own ([`theme_of`]), then it flies to its place and lands;
//! - a **legend** using or triggering its ability flares, and its effect reaches its targets;
//! - a **combat** clashes at its battlefield; a **conquest** sends a shockwave; points fly to the score.
//!
//! The damage numbers, the hit jolts and the deaths that a spell causes wait until its effect lands
//! (`cine_fx` returns the delay for each), and the AI waits for a sequence to finish
//! (`Cine::busy_until`) so a turn reads as a story, not a jump cut. Light effects (Rules › Effects)
//! skip the big cards and keep everything shorter.

use super::*;
use crate::vfx::{self, Kind, Style};

#[derive(Clone, Copy, Debug)]
pub(super) struct Theme {
    pub style: Style,
    pub c1: Color32,
    pub c2: Color32,
    pub shot: Kind,
}

const fn rgb(x: u32) -> Color32 {
    Color32::from_rgb((x >> 16) as u8, (x >> 8) as u8, x as u8)
}

/// Every champion's look: their effect, two colours, and what they throw.
const CHAMPS: &[(&str, Style, u32, u32, Kind)] = &[
    ("Ahri", Style::Arcane, 0xFF6FB5, 0x7FE7FF, Kind::Orb),
    ("Akali", Style::Shadow, 0x3DFFB0, 0x1E8F7A, Kind::Spinner),
    ("Akshan", Style::Shots, 0xF5D36B, 0x5FE3D0, Kind::Streak),
    ("Ambessa", Style::Blades, 0xE0453A, 0xE7B65A, Kind::Streak),
    ("Anivia", Style::Frost, 0x9FE3FF, 0xDFF6FF, Kind::Orb),
    ("Annie", Style::Flame, 0xFF7A1A, 0xFF3B2F, Kind::Orb),
    ("Aphelios", Style::Shots, 0x7FD8FF, 0xB18CFF, Kind::Streak),
    ("Ashe", Style::Frost, 0x8FD3FF, 0xE6F7FF, Kind::Streak),
    ("Azir", Style::Sand, 0xF2C45A, 0xC9933A, Kind::Spinner),
    ("Bard", Style::Song, 0xFFD36E, 0x7CE0FF, Kind::Orb),
    ("Blitzcrank", Style::Hextech, 0xFFD23F, 0x6FE4FF, Kind::Orb),
    ("Caitlyn", Style::Shots, 0xB58CFF, 0xF7D66B, Kind::Streak),
    ("Darius", Style::Blades, 0xE53935, 0x8E1B1B, Kind::Spinner),
    ("Diana", Style::Arcane, 0xB8D9FF, 0x8E7BFF, Kind::Orb),
    ("Dr. Mundo", Style::Quake, 0x8BE04E, 0xA05CFF, Kind::Spinner),
    ("Draven", Style::Blades, 0xFF4A3D, 0xFFC34D, Kind::Spinner),
    ("Ekko", Style::Hextech, 0x52FFC8, 0x2BB3A3, Kind::Orb),
    ("Evelynn", Style::Shadow, 0xFF5FB2, 0x8A2BA0, Kind::Spinner),
    ("Ezreal", Style::Arcane, 0xFFD25A, 0x7FE8FF, Kind::Streak),
    ("Fiora", Style::Blades, 0xE6ECF5, 0xFF7FA3, Kind::Streak),
    ("Fizz", Style::Tide, 0x3FD8FF, 0x9A7CFF, Kind::Spinner),
    ("Galio", Style::Radiance, 0xFFD27A, 0x7AB8FF, Kind::Orb),
    ("Gangplank", Style::Blast, 0xFF8A2A, 0xFFD05A, Kind::Orb),
    ("Garen", Style::Blades, 0xFFD25A, 0x4F8CFF, Kind::Spinner),
    ("Graves", Style::Shots, 0xFF9A3C, 0xFFE0A0, Kind::Streak),
    ("Heimerdinger", Style::Hextech, 0x4FE6FF, 0xFFE35A, Kind::Streak),
    ("Hwei", Style::Arcane, 0xE85CFF, 0x4DE0C8, Kind::Orb),
    ("Illaoi", Style::Tide, 0x8CFF7A, 0x2FC2A8, Kind::Orb),
    ("Irelia", Style::Blades, 0xFFB07A, 0xFF6FA8, Kind::Spinner),
    ("Ivern", Style::Bloom, 0x7BE36B, 0xF5DA6B, Kind::Orb),
    ("Janna", Style::Wind, 0x9FEFFF, 0xE8FBFF, Kind::Orb),
    ("Jarvan IV", Style::Radiance, 0xFFD25A, 0x4F7CFF, Kind::Streak),
    ("Jax", Style::Blades, 0xA47CFF, 0xFFCF5A, Kind::Spinner),
    ("Jayce", Style::Hextech, 0x52D6FF, 0xFFCC4A, Kind::Orb),
    ("Jhin", Style::Shots, 0xD8314B, 0xF4C26B, Kind::Streak),
    ("Jinx", Style::Blast, 0xFF4FA3, 0x56C8FF, Kind::Rocket),
    ("K'Sante", Style::Quake, 0xF5C04A, 0x3FD4B0, Kind::Orb),
    ("Kai'Sa", Style::Void, 0xB24BFF, 0xFF4FD8, Kind::Orb),
    ("Karma", Style::Bloom, 0xFF8FC8, 0xFFD27A, Kind::Orb),
    ("Karthus", Style::Shadow, 0x7AFF8C, 0x1F6B3A, Kind::Orb),
    ("Katarina", Style::Blades, 0xFF3352, 0xD8DEE8, Kind::Spinner),
    ("Kayle", Style::Radiance, 0xFFC24A, 0xFFF2C8, Kind::Streak),
    ("Kayn", Style::Shadow, 0x4F6BFF, 0xFF3B3B, Kind::Spinner),
    ("Kennen", Style::Storm, 0xA67CFF, 0xFFE45A, Kind::Spinner),
    ("Kha'Zix", Style::Void, 0x9B5CFF, 0x7BFF5C, Kind::Spinner),
    ("Kog'Maw", Style::Void, 0xA6FF3D, 0x9B4DFF, Kind::Orb),
    ("LeBlanc", Style::Arcane, 0xD94DFF, 0xF5C35A, Kind::Orb),
    ("Lee Sin", Style::Quake, 0xFFC24A, 0xFF8A3A, Kind::Orb),
    ("Leona", Style::Radiance, 0xFFCE3A, 0xFF9A2A, Kind::Orb),
    ("Lillia", Style::Bloom, 0xC9A3FF, 0xFFB3E6, Kind::Orb),
    ("Lucian", Style::Shots, 0xFFF0B3, 0x6FE8FF, Kind::Streak),
    ("Lulu", Style::Bloom, 0xC77DFF, 0x8CF57A, Kind::Orb),
    ("Lux", Style::Radiance, 0xFFF4C2, 0xFF8CE6, Kind::Streak),
    ("Malzahar", Style::Void, 0x8C4DFF, 0xE04DFF, Kind::Orb),
    ("Master Yi", Style::Blades, 0x7CFF4D, 0xF5FF7A, Kind::Streak),
    ("Mel", Style::Radiance, 0xFFD866, 0xFFF6D6, Kind::Orb),
    ("Miss Fortune", Style::Shots, 0xFF4A4A, 0xFFD04A, Kind::Streak),
    ("Mordekaiser", Style::Shadow, 0x6BFF7A, 0x8A93A0, Kind::Spinner),
    ("Morgana", Style::Void, 0x9E5CFF, 0x5A2FA0, Kind::Orb),
    ("Nami", Style::Tide, 0x36D6FF, 0xFF8FD0, Kind::Orb),
    ("Nasus", Style::Sand, 0xF2B84A, 0x8E5CFF, Kind::Spinner),
    ("Neeko", Style::Bloom, 0xFF7AD9, 0x56F0D0, Kind::Orb),
    ("Nidalee", Style::Bloom, 0x6BE35A, 0xF5C04A, Kind::Streak),
    ("Nilah", Style::Tide, 0x4FE3FF, 0xFFD27A, Kind::Spinner),
    ("Nocturne", Style::Shadow, 0x3A4BFF, 0x9B5CFF, Kind::Spinner),
    ("Orianna", Style::Hextech, 0xFFCC4A, 0x6FE0FF, Kind::Orb),
    ("Ornn", Style::Flame, 0xFF7A2A, 0xFFC24A, Kind::Orb),
    ("Poppy", Style::Quake, 0x5A8CFF, 0xFFD25A, Kind::Orb),
    ("Pyke", Style::Tide, 0x2FD9B0, 0x1E8B6A, Kind::Spinner),
    ("Qiyana", Style::Blades, 0xFFD25A, 0x5AE38C, Kind::Spinner),
    ("Rek'Sai", Style::Void, 0xA24DFF, 0xFF8A3A, Kind::Orb),
    ("Rell", Style::Quake, 0xC8D0DC, 0xD94DB0, Kind::Orb),
    ("Renata Glasc", Style::Tide, 0x7BFF5C, 0xE04DD9, Kind::Orb),
    ("Renekton", Style::Blades, 0xFF3B2F, 0xE8B44A, Kind::Spinner),
    ("Rengar", Style::Blades, 0xFF4A3D, 0xFFB03A, Kind::Streak),
    ("Riven", Style::Wind, 0x6BFF9C, 0xDDE6F0, Kind::Spinner),
    ("Rumble", Style::Flame, 0xFF7A2A, 0xFFE35A, Kind::Rocket),
    ("Seraphine", Style::Song, 0xFF8FD6, 0x7FE8FF, Kind::Orb),
    ("Sett", Style::Quake, 0xFF9A3A, 0xFFD25A, Kind::Orb),
    ("Shen", Style::Arcane, 0x5AB8FF, 0x9B7CFF, Kind::Spinner),
    ("Sivir", Style::Blades, 0xFFD25A, 0xFF9A3A, Kind::Spinner),
    ("Sona", Style::Song, 0x6FE8FF, 0xFFD27A, Kind::Orb),
    ("Soraka", Style::Radiance, 0xFFE07A, 0xC9A3FF, Kind::Orb),
    ("Swain", Style::Shadow, 0xE0304A, 0x6A2A4A, Kind::Orb),
    ("Syndra", Style::Void, 0xB24BFF, 0x6A2FB0, Kind::Orb),
    ("Taric", Style::Radiance, 0x6FE8FF, 0xFF8FD6, Kind::Orb),
    ("Teemo", Style::Bloom, 0x8CE35A, 0xF5E35A, Kind::Streak),
    ("Tryndamere", Style::Blades, 0xFF3B2F, 0xFF9A3A, Kind::Spinner),
    ("Twisted Fate", Style::Cards, 0xFFD25A, 0x5A9CFF, Kind::Spinner),
    ("Udyr", Style::Flame, 0xFF8A2A, 0x6FB8FF, Kind::Orb),
    ("Vayne", Style::Shots, 0xDDE6F0, 0xE0304A, Kind::Streak),
    ("Vex", Style::Shadow, 0x8E7BFF, 0x5A5A9A, Kind::Orb),
    ("Vi", Style::Quake, 0xFF6FB5, 0x56C8FF, Kind::Orb),
    ("Viktor", Style::Hextech, 0xFF8A2A, 0xB24BFF, Kind::Streak),
    ("Volibear", Style::Storm, 0x8FE8FF, 0x4F7CFF, Kind::Orb),
    ("Warwick", Style::Blades, 0xFF3B3B, 0xC8102E, Kind::Streak),
    ("Xerath", Style::Storm, 0x56C8FF, 0xFFD25A, Kind::Orb),
    ("Xin Zhao", Style::Blades, 0xFFCF5A, 0xE53935, Kind::Streak),
    ("Yasuo", Style::Wind, 0x8FE8FF, 0xE8FBFF, Kind::Spinner),
    ("Yone", Style::Blades, 0xFF3B5A, 0x5A8CFF, Kind::Streak),
    ("Yuumi", Style::Bloom, 0xFF9AD6, 0xFFD27A, Kind::Orb),
    ("Zed", Style::Shadow, 0xFF3B3B, 0x6A2A3A, Kind::Spinner),
    ("Ziggs", Style::Blast, 0xFFE35A, 0xFF8A2A, Kind::Orb),
    ("Zilean", Style::Arcane, 0xFFD25A, 0x6FB8FF, Kind::Orb),
];

/// How a spell's effect gets to its targets.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Way {
    /// it's thrown (an orb, a bolt, a rocket, a blade) from the caster
    Throw,
    /// a beam from the caster
    Beam,
    /// lightning from the sky
    Sky,
    /// a meteor falls on it
    Meteor,
    /// a column of light comes down on it
    Column,
    /// several things rain from above on each target
    Rain(u8),
    /// it just happens where it lands (a curse, a cage)
    At,
    /// the whole board: a burst in the middle and on everything hit
    Nova,
}

/// What a spell looks like.
#[derive(Clone, Copy, Debug)]
pub(super) struct SpellLook {
    pub theme: Theme,
    pub way: Way,
    pub power: f32,
    /// its card shows in the middle first
    pub big: bool,
}

/// The spells with a look of their own (the rest look like what they do, in their domain's colours).
const SPELLS: &[(&str, Style, u32, u32, Kind, Way, f32)] = &[
    ("Falling Star", Style::Blast, 0xFFF0C0, 0xFFB34A, Kind::Meteor, Way::Meteor, 1.4),
    ("Falling Comet", Style::Blast, 0x9FD8FF, 0xFFE9A0, Kind::Meteor, Way::Meteor, 2.0),
    ("Super Mega Death Rocket!", Style::Blast, 0xFF4FA3, 0x56C8FF, Kind::Rocket, Way::Throw, 3.0),
    ("Rocket Barrage", Style::Blast, 0xFF8A2A, 0xFFD05A, Kind::Rocket, Way::Throw, 1.4),
    ("Disintegrate", Style::Flame, 0xFF7A1A, 0xFFE35A, Kind::Streak, Way::Beam, 1.6),
    ("Hextech Ray", Style::Hextech, 0x52D6FF, 0xFFCC4A, Kind::Streak, Way::Beam, 1.4),
    ("Final Spark", Style::Radiance, 0xFFF4C2, 0xFF8CE6, Kind::Streak, Way::Beam, 3.0),
    ("Piercing Light", Style::Radiance, 0xFFF0B3, 0x6FE8FF, Kind::Streak, Way::Beam, 1.2),
    ("Shock Blast", Style::Storm, 0x8FE8FF, 0x4F7CFF, Kind::Streak, Way::Sky, 1.4),
    ("Sky Splitter", Style::Storm, 0xBFF0FF, 0x5A8CFF, Kind::Streak, Way::Sky, 2.6),
    ("Stormbringer", Style::Storm, 0x8FE8FF, 0x4F7CFF, Kind::Streak, Way::Sky, 2.0),
    ("Unchecked Power", Style::Storm, 0xD9A6FF, 0x8FE8FF, Kind::Streak, Way::Sky, 2.4),
    ("Sudden Storm", Style::Storm, 0x8FE8FF, 0xA67CFF, Kind::Streak, Way::Sky, 1.2),
    ("Supernova", Style::Blast, 0xFFF6D6, 0xFFB34A, Kind::Meteor, Way::Meteor, 3.0),
    ("Firestorm", Style::Flame, 0xFF7A1A, 0xFF3B2F, Kind::Meteor, Way::Rain(3), 1.2),
    ("Cannon Barrage", Style::Blast, 0xFF8A2A, 0xFFD05A, Kind::Meteor, Way::Rain(2), 1.0),
    ("Icathian Rain", Style::Void, 0xB24BFF, 0xFF4FD8, Kind::Orb, Way::Rain(4), 0.9),
    ("Bullet Time", Style::Shots, 0xFF4A4A, 0xFFD04A, Kind::Streak, Way::Rain(4), 1.0),
    ("Curtain Call", Style::Shots, 0xD8314B, 0xF4C26B, Kind::Streak, Way::Throw, 1.6),
    ("Fox-Fire", Style::Arcane, 0xFF6FB5, 0x7FE7FF, Kind::Orb, Way::Throw, 1.2),
    ("Void Seeker", Style::Void, 0xB24BFF, 0xFF4FD8, Kind::Orb, Way::Throw, 1.3),
    ("Singularity", Style::Void, 0x8C4DFF, 0xE04DFF, Kind::Orb, Way::At, 2.2),
    ("The Ruination", Style::Void, 0x5AFF9C, 0x1E3A2A, Kind::Orb, Way::Nova, 3.0),
    ("Dragon's Rage", Style::Quake, 0xFFC24A, 0xFF8A3A, Kind::Orb, Way::At, 1.8),
    ("Death from Below", Style::Tide, 0x2FD9B0, 0x1E8B6A, Kind::Spinner, Way::At, 1.8),
    ("Last Caress", Style::Shadow, 0xFF5FB2, 0x8A2BA0, Kind::Orb, Way::At, 1.4),
    ("Siphoning Strike", Style::Blades, 0xF2B84A, 0x8E5CFF, Kind::Spinner, Way::At, 1.4),
    ("Scorched Earth", Style::Flame, 0xFF7A1A, 0xFF3B2F, Kind::Meteor, Way::Rain(2), 1.2),
    ("Incinerate", Style::Flame, 0xFF7A1A, 0xFFB03A, Kind::Orb, Way::Throw, 1.0),
    ("Rune Prison", Style::Arcane, 0x7FE8FF, 0xFFD25A, Kind::Orb, Way::At, 1.0),
    ("Zenith Blade", Style::Radiance, 0xFFCE3A, 0xFF9A2A, Kind::Spinner, Way::Throw, 1.2),
    ("Smite", Style::Radiance, 0xFFE07A, 0xFFF6D6, Kind::Orb, Way::Column, 1.6),
    ("Blast of Power", Style::Radiance, 0xFFD25A, 0x7FE8FF, Kind::Orb, Way::Column, 2.0),
    ("Vengeance", Style::Shadow, 0x8E1B1B, 0xFF3B3B, Kind::Orb, Way::At, 1.6),
    ("Avalanche", Style::Frost, 0x9FE3FF, 0xDFF6FF, Kind::Meteor, Way::Rain(2), 1.4),
    ("Downwell", Style::Tide, 0x36D6FF, 0x9A7CFF, Kind::Orb, Way::Nova, 2.2),
    ("Time Warp", Style::Arcane, 0xFFD25A, 0x6FB8FF, Kind::Orb, Way::Nova, 2.6),
    ("Cataclysmic Duel", Style::Blades, 0xFFD25A, 0xE53935, Kind::Spinner, Way::At, 2.0),
    ("King's Edict", Style::Radiance, 0xFFD25A, 0xE53935, Kind::Orb, Way::Column, 1.8),
    ("Wind Wall", Style::Wind, 0x8FE8FF, 0xE8FBFF, Kind::Orb, Way::At, 1.2),
];

fn dom_theme(d: Option<Dom>) -> Theme {
    let (style, a, b, shot) = match d {
        Some(Dom::Fury) => (Style::Flame, 0xFF6A3A, 0xFFB04A, Kind::Orb),
        Some(Dom::Calm) => (Style::Bloom, 0x5FE39A, 0xC9F5A0, Kind::Orb),
        Some(Dom::Mind) => (Style::Arcane, 0x5AB8FF, 0xA8E4FF, Kind::Orb),
        Some(Dom::Body) => (Style::Quake, 0xFF9A3A, 0xFFD27A, Kind::Orb),
        Some(Dom::Chaos) => (Style::Shadow, 0xB07CFF, 0xFF6FD8, Kind::Orb),
        Some(Dom::Order) => (Style::Radiance, 0xFFD25A, 0xFFF0C0, Kind::Orb),
        _ => (Style::Arcane, 0xE9DFC6, 0xFFD27A, Kind::Orb),
    };
    Theme { style, c1: rgb(a), c2: rgb(b), shot }
}

/// A card's look: a champion's or legend's own (by the champion's name), else its domain's.
pub(super) fn theme_of(id: Cid) -> Theme {
    let d = def(id);
    let tag = d.name.split(',').next().unwrap_or(d.name).trim();
    if let Some(&(_, style, a, b, shot)) = CHAMPS.iter().find(|c| c.0 == tag) {
        return Theme { style, c1: rgb(a), c2: rgb(b), shot };
    }
    dom_theme(d.domain.or(d.domains[0]))
}

/// How a spell plays out.
pub(super) fn spell_look(id: Cid) -> SpellLook {
    let d = def(id);
    if let Some(&(_, style, a, b, shot, way, power)) = SPELLS.iter().find(|s| s.0 == d.name) {
        return SpellLook { theme: Theme { style, c1: rgb(a), c2: rgb(b), shot }, way, power, big: true };
    }
    let mut t = dom_theme(d.domain.or(d.domains[0]));
    let cost = d.energy;
    let (way, power) = match d.script.ai {
        script::AiKind::Dmg(n) => {
            t.shot = if n >= 4 { Kind::Meteor } else { Kind::Orb };
            (if n >= 4 { Way::Meteor } else { Way::Throw }, 0.7 + n as f32 * 0.18)
        }
        script::AiKind::Kill => {
            t.style = if d.domain == Some(Dom::Order) { Style::Radiance } else { Style::Void };
            (if t.style == Style::Radiance { Way::Column } else { Way::At }, 1.6)
        }
        script::AiKind::Stun => {
            t.style = Style::Frost;
            (Way::At, 1.0)
        }
        script::AiKind::Bounce | script::AiKind::Flee => {
            t.style = Style::Wind;
            (Way::At, 1.0)
        }
        script::AiKind::Debuff(_) => {
            t.style = Style::Shadow;
            (Way::Throw, 0.9)
        }
        script::AiKind::Pump(_) | script::AiKind::PumpAll => {
            t.style = Style::Radiance;
            (Way::At, 0.9)
        }
        script::AiKind::Counter => {
            t.style = Style::Frost;
            (Way::At, 1.4)
        }
        _ => (Way::At, 0.7),
    };
    let big = cost >= 5
        || matches!(d.script.ai, script::AiKind::Kill | script::AiKind::Counter | script::AiKind::PumpAll)
        || matches!(d.script.ai, script::AiKind::Dmg(n) if n >= 4);
    SpellLook { theme: t, way, power, big }
}

/// A spell's card in the middle of the board, before its effect leaves it.
#[derive(Clone, Copy)]
pub(super) struct Cast {
    pub id: Cid,
    pub pi: usize,
    pub t0: f64,
    /// when the effect leaves the card
    pub release: f64,
    pub theme: Theme,
}

/// A champion's entrance.
#[derive(Clone, Copy)]
pub(super) struct Splash {
    pub uid: u32,
    pub id: Cid,
    pub pi: usize,
    pub t0: f64,
    /// when it flies to its place
    pub end: f64,
    pub theme: Theme,
    pub launched: bool,
}

/// A word over a battlefield for a moment ("COMBAT", "CONQUERED").
#[derive(Clone)]
pub(super) struct BfLabel {
    pub bf: usize,
    pub text: &'static str,
    pub col: Color32,
    pub t0: f64,
}

pub(super) struct Cine {
    pub cast: Vec<Cast>,
    pub splash: Option<Splash>,
    /// units not drawn until then (a champion making its entrance)
    pub hidden: HashMap<u32, f64>,
    /// the AI waits for the board until then
    pub busy_until: f64,
    /// each seat's legend, where it was drawn last frame
    pub legend_at: Vec<Option<Rect>>,
    /// the board's area last frame
    pub board: Rect,
    pub labels: Vec<BfLabel>,
    /// legends flaring: (seat, since, colour)
    pub flares: Vec<(usize, f64, Color32)>,
    /// whether the AI waits for a sequence (off in tests, which step time themselves)
    pub patient: bool,
}

impl Default for Cine {
    fn default() -> Self {
        Cine {
            cast: vec![],
            splash: None,
            hidden: HashMap::new(),
            busy_until: 0.0,
            legend_at: vec![],
            board: Rect::NOTHING,
            labels: vec![],
            flares: vec![],
            patient: false,
        }
    }
}

impl Cine {
    /// A choice waits while a champion's entrance or a spell's card is on screen (it comes right after).
    pub fn holds_prompt(&self, now: f64) -> bool {
        self.splash.as_ref().is_some_and(|s| now < s.end + 0.3) || self.cast.iter().any(|c| now < c.release + 0.2)
    }
    /// Off the board: nothing pending (where things are is kept).
    pub fn reset(&mut self) {
        self.cast.clear();
        self.splash = None;
        self.hidden.clear();
        self.busy_until = 0.0;
        self.labels.clear();
        self.flares.clear();
    }
    pub fn hides(&self, uid: u32, now: f64) -> bool {
        self.hidden.get(&uid).is_some_and(|&t| now < t)
    }
    pub fn flare(&self, pi: usize, now: f64) -> Option<(f32, Color32)> {
        self.flares.iter().rev().find(|f| f.0 == pi && now - f.1 < 0.9).map(|f| (((now - f.1) / 0.9) as f32, f.2))
    }
}

/// Seconds for something thrown `d` px.
fn travel(d: f32) -> f32 {
    0.22 + 0.2 * (d / 700.0).min(1.0)
}

impl App {
    /// Where a unit (or gear) is on the board now (last frame), if it was drawn.
    fn at_uid(&self, uid: u32) -> Option<Pos2> {
        self.rects.get(&uid).map(|r| r.center()).or_else(|| motion::last(motion::uid(uid)).map(|r| r.center()))
    }
    /// Where a seat's effects come from: its legend, else its side of the board.
    fn origin(&self, g: &Game, pi: usize) -> Pos2 {
        if let Some(Some(r)) = self.cine.legend_at.get(pi) {
            return r.center();
        }
        let b = self.cine.board;
        if g.is_you(pi) {
            b.center_bottom() - vec2(0.0, 40.0)
        } else {
            b.center_top() + vec2(0.0, 40.0)
        }
    }
    /// Where a spell's card shows before it goes off (the middle of the board).
    pub(super) fn cast_rect(&self) -> Rect {
        let b = self.cine.board;
        let w = if self.form.phone() { 130.0 } else { 190.0 };
        Rect::from_center_size(b.center() - vec2(0.0, b.height() * 0.06), vec2(w, w * 1.4))
    }
    pub(super) fn splash_rect(&self) -> Rect {
        let b = self.cine.board;
        let phone = self.form.phone();
        // the card, the plate above it and the name below all fit on the board (sideways phones are short)
        let (above, below) = if phone { (40.0, 62.0) } else { (48.0, 84.0) };
        let w = (if phone { 170.0 } else { 236.0 } as f32).min((b.height() - above - below - 8.0).max(60.0) / 1.4);
        Rect::from_center_size(b.center() + vec2(0.0, (above - below) * 0.5), vec2(w, w * 1.4))
    }

    /// Turn a batch of engine effects into the board's sequence; returns how long each effect's own
    /// marks (damage numbers, jolts, death) wait, by its `seq` (they land when the effect reaches them).
    pub(super) fn cine_fx(&mut self, g: &Game, fxs: &[Fx], now: f64) -> HashMap<u64, f64> {
        let mut wait: HashMap<u64, f64> = HashMap::new();
        if self.cine.board.width() < 10.0 || !matches!(self.screen, Screen::Game | Screen::Replay) {
            return wait;
        }
        let light = vfx::quality() == vfx::Quality::Light;
        let you = self.seats().0;
        // one thing after another: a second spell in the same batch starts after the first lands
        let mut t = now;
        let mut i = 0;
        while i < fxs.len() {
            let f = &fxs[i];
            match &f.kind {
                FxKind::Resolve { pi, id, src, targets, spell } => {
                    // the effects it causes, up to the next thing that resolves or starts
                    let mut j = i + 1;
                    let mut hit: Vec<u32> = targets.clone();
                    let mut marks: Vec<(u64, u32)> = vec![];
                    while j < fxs.len()
                        && !matches!(
                            fxs[j].kind,
                            FxKind::Resolve { .. } | FxKind::Activate { .. } | FxKind::Turn(_) | FxKind::Combat(_)
                        )
                    {
                        if let FxKind::Dmg(u, _) | FxKind::Die { uid: u, .. } = fxs[j].kind {
                            marks.push((fxs[j].seq, u));
                            if !hit.contains(&u) {
                                hit.push(u);
                            }
                        }
                        j += 1;
                    }
                    let d = def(*id);
                    let legend = g.players.get(*pi).is_some_and(|p| p.legend.id == *id) || d.ctype == CType::Legend;
                    let land = if *spell {
                        self.cine_spell(g, *pi, *id, &hit, t, now, light)
                    } else if legend {
                        self.cine_legend(g, *pi, *id, &hit, t, now)
                    } else {
                        self.cine_ability(g, *pi, *id, *src, &hit, t, now)
                    };
                    for (seq, u) in marks {
                        let at = land.iter().find(|x| x.0 == u).map(|x| x.1).unwrap_or(t);
                        wait.insert(seq, (at - now).max(0.0));
                    }
                    t = land.iter().map(|x| x.1).fold(t, f64::max) + if *spell { 0.15 } else { 0.0 };
                    i = j;
                    continue;
                }
                FxKind::Activate { pi, src, id, targets } => {
                    // a legend's ability flares as it's used; what it does is shown when it resolves
                    let is_legend = g.players.get(*pi).is_some_and(|p| p.legend.uid == *src);
                    if is_legend {
                        let th = theme_of(*id);
                        self.cine.flares.push((*pi, t, th.c1));
                        let o = self.origin(g, *pi);
                        vfx::burst_later(t - now, th.style, o, th.c1, th.c2, 0.7);
                        for &tg in targets {
                            if let Some(b) = self.at_uid(tg) {
                                vfx::beam(t - now, o, b, 5.0, th.c1, 0.35);
                            }
                        }
                    } else if let Some(o) = self.at_uid(*src) {
                        let th = theme_of(*id);
                        vfx::ring(t - now, o, 8.0, 46.0, 5.0, th.c1, 0.35);
                    }
                }
                FxKind::Play { pi, id } => {
                    let d = def(*id);
                    // a champion unit makes an entrance (the unit enters in the same batch)
                    if d.champion && d.ctype == CType::Unit && !light {
                        let uid = fxs[i..].iter().find_map(|x| match x.kind {
                            FxKind::Enter(u) if g.unit(u).is_some_and(|un| un.id == *id) => Some(u),
                            _ => None,
                        });
                        if let Some(uid) = uid {
                            let th = theme_of(*id);
                            let end = t + 1.05;
                            self.cine.splash =
                                Some(Splash { uid, id: *id, pi: *pi, t0: t, end, theme: th, launched: false });
                            self.cine.hidden.insert(uid, end);
                            let c = self.splash_rect().center();
                            vfx::rays(t - now, c, self.cine.board.width().max(400.0) * 0.6, 14, th.c1, 1.1);
                            vfx::burst_later(t - now + 0.08, th.style, c, th.c1, th.c2, 1.6);
                            vfx::bloom(t - now, c, 260.0, th.c2, 1.0);
                            t = end + 0.35;
                        }
                    }
                }
                FxKind::Combat(bf) => {
                    if let Some(r) = motion::anchor_at(motion::spot(motion::BF, *bf)) {
                        let c = r.center();
                        let (a, b) = (ME, OPP);
                        vfx::burst_later(t - now, Style::Blades, c, a, b, 1.3);
                        vfx::ring(t - now, c, 10.0, r.width().min(r.height() * 1.6) * 0.4, 12.0, GOLD2, 0.45);
                        vfx::shake(t - now, 5.0, 0.3);
                        self.cine.labels.push(BfLabel { bf: *bf, text: "COMBAT", col: GOLD2, t0: t });
                        t += 0.45;
                    }
                }
                FxKind::Dmg(u, n) => {
                    // damage that no spell carried (combat, a trigger): a hit where it lands
                    if let Some(at) = self.at_uid(*u) {
                        let foe_col = if g.unit(*u).is_some_and(|x| x.ctrl == you) { OPP } else { ME };
                        let pw = 0.6 + (*n as f32 * 0.12).min(1.2);
                        vfx::burst_later(
                            t - now,
                            Style::Blades,
                            at,
                            foe_col,
                            vfx::mix(foe_col, Color32::WHITE, 0.5),
                            pw,
                        );
                    }
                }
                FxKind::Conquer { pi, bf } => {
                    if let Some(r) = motion::anchor_at(motion::spot(motion::BF, *bf)) {
                        let col = if *pi == you { ME } else { table_ui::seat_col(g, you, *pi) };
                        let c = r.center();
                        let reach = r.width().min(r.height() * 1.8);
                        vfx::ring(t - now, c, 10.0, reach * 0.6, 24.0, col, 0.7);
                        vfx::ring(t - now + 0.08, c, 6.0, reach * 0.4, 10.0, Color32::WHITE, 0.5);
                        vfx::burst_later(t - now, Style::Radiance, c, col, vfx::mix(col, Color32::WHITE, 0.5), 1.4);
                        vfx::shake(t - now, 7.0, 0.4);
                        self.cine.labels.push(BfLabel { bf: *bf, text: "CONQUERED", col, t0: t });
                        t += 0.5;
                    }
                }
                FxKind::Hide(_, bf) => {
                    if let Some(r) = motion::anchor_at(motion::spot(motion::BF, *bf)) {
                        vfx::burst_later(t - now, Style::Shadow, r.center(), GOLD2, Color32::from_rgb(60, 50, 80), 0.8);
                    }
                }
                _ => {}
            }
            i += 1;
        }
        // the AI waits for the sequence (never long)
        self.cine.busy_until = self.cine.busy_until.max(t.min(now + 3.2));
        self.cine.busy_until = self.cine.busy_until.max(now);
        wait
    }

    /// A spell going off at `t`: returns when it reaches each unit it hits.
    #[allow(clippy::too_many_arguments)]
    fn cine_spell(
        &mut self,
        g: &Game,
        pi: usize,
        id: Cid,
        hit: &[u32],
        t: f64,
        now: f64,
        light: bool,
    ) -> Vec<(u32, f64)> {
        let look = spell_look(id);
        let th = look.theme;
        let dly = |x: f64| (x - now).max(0.0);
        let mut release = t;
        let origin = if look.big && !light {
            release = t + 0.5;
            self.cine.cast.push(Cast { id, pi, t0: t, release, theme: th });
            let c = self.cast_rect().center();
            vfx::rays(dly(t), c, 260.0, 10, th.c1, 0.65);
            vfx::bloom(dly(release), c, 160.0, th.c1, 0.35);
            vfx::burst_later(dly(release), Style::Arcane, c, th.c1, th.c2, 0.7);
            c
        } else {
            self.origin(g, pi)
        };
        let pts: Vec<(u32, Pos2)> = hit.iter().filter_map(|&u| self.at_uid(u).map(|p| (u, p))).collect();
        let hitfx = vfx::Hit { style: th.style, c1: th.c1, c2: th.c2, power: look.power };
        let mut out = vec![];
        if pts.is_empty() {
            // nothing on the board was hit (a draw, a buff for later): a flourish where it was cast
            vfx::burst_later(dly(release), th.style, origin, th.c1, th.c2, 0.8);
            return out;
        }
        if look.way == Way::Nova {
            let c = self.cine.board.center();
            vfx::burst_later(dly(release), th.style, c, th.c1, th.c2, look.power);
            vfx::flash(dly(release), th.c1, 0.35);
        }
        for (k, (u, b)) in pts.iter().enumerate() {
            let start = release + k as f64 * 0.08;
            let (land, _) = match look.way {
                Way::Throw => {
                    let dur = travel((*b - origin).length());
                    let arc = match th.shot {
                        Kind::Orb => 50.0,
                        Kind::Rocket => 90.0,
                        Kind::Spinner => 30.0,
                        _ => 0.0,
                    };
                    let size = if th.shot == Kind::Rocket { 5.0 + look.power * 1.5 } else { 6.0 };
                    vfx::shot_later(dly(start), th.shot, origin, *b, dur, arc, th.c1, th.c2, size, Some(hitfx));
                    (start + dur as f64, ())
                }
                Way::Beam => {
                    vfx::beam(dly(start), origin, *b, 8.0 + look.power * 3.0, th.c1, 0.5);
                    vfx::burst_later(dly(start + 0.12), th.style, *b, th.c1, th.c2, look.power);
                    vfx::shake(dly(start + 0.1), 3.0 * look.power, 0.3);
                    (start + 0.12, ())
                }
                Way::Sky => {
                    vfx::burst_later(dly(start), Style::Storm, *b, th.c1, th.c2, look.power);
                    (start + 0.04, ())
                }
                Way::Meteor => {
                    let top = pos2(b.x - 180.0, self.cine.board.top() - 80.0);
                    let dur = 0.45;
                    vfx::shot_later(
                        dly(start),
                        Kind::Meteor,
                        top,
                        *b,
                        dur,
                        0.0,
                        th.c1,
                        th.c2,
                        7.0 + look.power * 2.5,
                        Some(hitfx),
                    );
                    (start + dur as f64, ())
                }
                Way::Column => {
                    vfx::column(dly(start), b.x, b.y + 30.0, 60.0, th.c1, 0.55);
                    vfx::burst_later(dly(start + 0.15), th.style, *b, th.c1, th.c2, look.power);
                    (start + 0.15, ())
                }
                Way::Rain(n) => {
                    let mut last = start;
                    for r in 0..n {
                        let s = start + r as f64 * 0.09;
                        let from = pos2(b.x - 120.0 + r as f32 * 60.0, self.cine.board.top() - 60.0);
                        let tgt = *b + vec2((r as f32 - n as f32 / 2.0) * 10.0, 0.0);
                        vfx::shot_later(
                            dly(s),
                            th.shot,
                            from,
                            tgt,
                            0.36,
                            0.0,
                            th.c1,
                            th.c2,
                            5.0,
                            Some(vfx::Hit { power: look.power * 0.6, ..hitfx }),
                        );
                        last = s + 0.36;
                    }
                    (last, ())
                }
                Way::At | Way::Nova => {
                    vfx::burst_later(dly(start + 0.05), th.style, *b, th.c1, th.c2, look.power);
                    (start + 0.05, ())
                }
            };
            out.push((*u, land));
        }
        out
    }

    /// A legend's ability resolving at `t`.
    fn cine_legend(&mut self, g: &Game, pi: usize, id: Cid, hit: &[u32], t: f64, now: f64) -> Vec<(u32, f64)> {
        let th = theme_of(id);
        let dly = |x: f64| (x - now).max(0.0);
        let o = self.origin(g, pi);
        self.cine.flares.push((pi, t, th.c1));
        vfx::burst_later(dly(t), th.style, o, th.c1, th.c2, 0.9);
        let mut out = vec![];
        for (k, &u) in hit.iter().enumerate() {
            let Some(b) = self.at_uid(u) else { continue };
            let s = t + 0.15 + k as f64 * 0.07;
            let dur = travel((b - o).length());
            vfx::shot_later(
                dly(s),
                th.shot,
                o,
                b,
                dur,
                40.0,
                th.c1,
                th.c2,
                6.0,
                Some(vfx::Hit { style: th.style, c1: th.c1, c2: th.c2, power: 1.0 }),
            );
            out.push((u, s + dur as f64));
        }
        out
    }

    /// A unit's or gear's ability (or a card's triggered ability) resolving at `t`: small.
    #[allow(clippy::too_many_arguments)]
    fn cine_ability(
        &mut self,
        g: &Game,
        pi: usize,
        id: Cid,
        src: u32,
        hit: &[u32],
        t: f64,
        now: f64,
    ) -> Vec<(u32, f64)> {
        let th = theme_of(id);
        let dly = |x: f64| (x - now).max(0.0);
        let o = self.at_uid(src).unwrap_or_else(|| self.origin(g, pi));
        vfx::ring(dly(t), o, 6.0, 44.0, 4.0, th.c1, 0.35);
        let mut out = vec![];
        let champ = def(id).champion;
        for (k, &u) in hit.iter().enumerate() {
            let Some(b) = self.at_uid(u) else { continue };
            if u == src {
                vfx::burst_later(dly(t), th.style, b, th.c1, th.c2, 0.6);
                out.push((u, t));
                continue;
            }
            let s = t + 0.1 + k as f64 * 0.06;
            let dur = travel((b - o).length());
            let pw = if champ { 1.1 } else { 0.7 };
            vfx::shot_later(
                dly(s),
                th.shot,
                o,
                b,
                dur,
                30.0,
                th.c1,
                th.c2,
                5.0,
                Some(vfx::Hit { style: th.style, c1: th.c1, c2: th.c2, power: pw }),
            );
            out.push((u, s + dur as f64));
        }
        out
    }

    /// Each frame before drawing: a champion whose entrance is over flies to its place.
    pub(super) fn cine_tick(&mut self, now: f64) {
        let from = self.splash_rect();
        if let Some(s) = self.cine.splash.as_mut() {
            if now >= s.end && !s.launched {
                s.launched = true;
                motion::launch(motion::uid(s.uid), from);
                if let Some(r) = self.rects.get(&s.uid) {
                    let th = s.theme;
                    vfx::burst_later(0.3, th.style, r.center(), th.c1, th.c2, 1.2);
                    vfx::shake(0.3, 6.0, 0.35);
                }
            }
            if now > s.end + 0.6 {
                self.cine.splash = None;
            }
        }
        self.cine.cast.retain(|c| now < c.release + 0.25);
        self.cine.hidden.retain(|_, t| now < *t + 0.1);
        self.cine.labels.retain(|l| now - l.t0 < 1.3);
        self.cine.flares.retain(|f| now - f.1 < 1.0);
    }

    /// The board's moving layer, over the pieces and under any pop-up: effects, a spell's card, a
    /// champion's entrance, deaths, damage numbers, the opponent's play, a turn's banner and the words
    /// over battlefields.
    pub(super) fn draw_cine(&self, p: &Painter, board: Rect, focus: Rect, g: &Game, now: f64, fr: &Frame) {
        let (you, _) = self.seats();
        let phone = self.form.phone();
        for gh in &self.ghosts {
            burn_away(p, gh.rect, gh.id, gh.mine, ((now - gh.t0).max(0.0) / 0.75) as f32, gh.seed);
        }
        self.draw_sparks(p, now);
        vfx::draw(p);
        // words over battlefields
        for l in &self.cine.labels {
            let k = ((now - l.t0) / 1.3) as f32;
            if !(0.0..1.0).contains(&k) {
                continue;
            }
            let Some(r) = motion::anchor_at(motion::spot(motion::BF, l.bf)) else { continue };
            let a = if k < 0.12 {
                k / 0.12
            } else if k > 0.7 {
                (1.0 - k) / 0.3
            } else {
                1.0
            };
            let sz = (if phone { 26.0 } else { 40.0 }) * (1.0 + 0.25 * (1.0 - (k / 0.12).min(1.0)));
            let c = r.center() - vec2(0.0, r.height() * 0.18);
            text_rot(
                p,
                c + vec2(0.0, 3.0),
                Align2::CENTER_CENTER,
                l.text,
                display(sz),
                alpha(Color32::BLACK, a * 0.7),
                0.0,
            );
            text_rot(p, c, Align2::CENTER_CENTER, l.text, display(sz), alpha(l.col, a), 0.0);
        }
        for f in &self.floats {
            if now < f.t0 {
                continue;
            }
            if let Some(r) = fr.rects.get(&f.uid).or(self.rects.get(&f.uid)) {
                let t = ((now - f.t0) / 1.1) as f32;
                let pos = r.center() - vec2(0.0, 30.0 * t + 10.0);
                let sz = (if phone { 26.0 } else { 30.0 }) * (1.0 + 0.45 * (1.0 - t).powi(3));
                text_rot(
                    p,
                    pos + vec2(2.0, 2.0),
                    Align2::CENTER_CENTER,
                    &f.text,
                    figure(sz),
                    alpha(Color32::BLACK, (1.0 - t) * 0.8),
                    0.0,
                );
                text_rot(p, pos, Align2::CENTER_CENTER, &f.text, figure(sz), alpha(f.color, 1.0 - t), 0.0);
            }
        }
        // a spell's card in the middle, then gone in a flash as its effect leaves it
        for c in &self.cine.cast {
            if now < c.t0 {
                continue;
            }
            let r0 = self.cast_rect();
            let into = ((now - c.t0) / 0.16).clamp(0.0, 1.0) as f32;
            let out = ((now - c.release) / 0.22).clamp(0.0, 1.0) as f32;
            let s = (0.55 + 0.45 * ease_back(into)) * (1.0 + 0.2 * out);
            let a = into * (1.0 - out);
            if a <= 0.01 {
                continue;
            }
            let from = self.origin(g, c.pi);
            let ctr = from + (r0.center() - from) * ease_back(into).min(1.0);
            let r = Rect::from_center_size(ctr, r0.size() * s);
            glow(p, r, 12.0, 0.0, c.theme.c1, 26.0, a);
            card_face(p, r, c.id, CardLook { glow: Some(c.theme.c1), alpha: a, ..Default::default() });
        }
        // a champion's entrance: the card, its name, its colours
        if let Some(s) = &self.cine.splash {
            let k = ((now - s.t0) / (s.end - s.t0)) as f32;
            if (0.0..1.0).contains(&k) {
                let r0 = self.splash_rect();
                let into = (((now - s.t0) / 0.28) as f32).clamp(0.0, 1.0);
                let a = into.min(((1.0 - k) / 0.12).clamp(0.0, 1.0)).max(if k > 0.9 { 0.0 } else { into });
                // the board dims behind it
                p.rect_filled(
                    board,
                    0.0,
                    alpha(Color32::BLACK, 0.45 * into * (1.0 - ((k - 0.85) / 0.15).clamp(0.0, 1.0))),
                );
                let sc = 0.7 + 0.3 * ease_back(into);
                let r = Rect::from_center_size(r0.center(), r0.size() * sc);
                glow(p, r, 14.0, 0.0, s.theme.c1, 34.0, into);
                card_face(p, r, s.id, CardLook { glow: Some(s.theme.c1), alpha: a.max(0.0), ..Default::default() });
                let d = def(s.id);
                let (name, title) = d.name.split_once(',').map(|(a, b)| (a.trim(), b.trim())).unwrap_or((d.name, ""));
                let ny = r.bottom() + if phone { 26.0 } else { 34.0 };
                let nsz = if phone { 30.0 } else { 46.0 };
                let slide = (1.0 - into) * 30.0;
                let col = if s.pi == you { ME } else { OPP };
                text_rot(
                    p,
                    pos2(r.center().x, ny + 3.0 + slide),
                    Align2::CENTER_CENTER,
                    &name.to_uppercase(),
                    display(nsz),
                    alpha(Color32::BLACK, 0.7 * into),
                    0.0,
                );
                text_rot(
                    p,
                    pos2(r.center().x, ny + slide),
                    Align2::CENTER_CENTER,
                    &name.to_uppercase(),
                    display(nsz),
                    alpha(s.theme.c1, into),
                    0.0,
                );
                if !title.is_empty() {
                    let ty = ny + nsz * 0.75;
                    text_rot(
                        p,
                        pos2(r.center().x, ty + slide * 0.6),
                        Align2::CENTER_CENTER,
                        title,
                        bold(if phone { 14.0 } else { 18.0 }),
                        alpha(TXT, into),
                        0.0,
                    );
                }
                // a dark plate above the card's glow, so the line reads
                let who = if s.pi == you { "YOUR CHAMPION" } else { "THEIR CHAMPION" };
                let wc = r.center_top() - vec2(0.0, if phone { 26.0 } else { 34.0 } + slide * 0.4);
                let plate = Rect::from_center_size(wc, vec2(if phone { 132.0 } else { 150.0 }, 24.0));
                p.rect_filled(plate, 12.0, alpha(Color32::from_rgb(14, 15, 18), 0.88 * into));
                p.rect_stroke(plate, 12.0, Stroke::new(1.2, alpha(col, 0.8 * into)), egui::StrokeKind::Inside);
                text_rot(p, wc, Align2::CENTER_CENTER, who, bold(13.0), alpha(col, into), 0.0);
            }
        }
        // the opponent's play
        if let Some((id, t0)) = self.spot {
            let t = ((now - t0) / 1.4) as f32;
            if t < 1.0 {
                let a = if t < 0.15 {
                    t / 0.15
                } else if t > 0.8 {
                    (1.0 - t) / 0.2
                } else {
                    1.0
                };
                let base = if phone { vec2(150.0, 210.0) } else { vec2(220.0, 308.0) };
                let sz = base * (0.85 + 0.15 * a);
                let r = Rect::from_center_size(pos2(board.center().x, focus.center().y - 10.0), sz);
                let th = theme_of(id);
                glow(p, r, 12.0, 0.0, th.c1, 22.0, a * 0.8);
                card_face(p, r, id, CardLook { glow: Some(OPP), alpha: a, ..Default::default() });
                text_rot(
                    p,
                    r.center_top() - vec2(0.0, 18.0),
                    Align2::CENTER_CENTER,
                    "OPPONENT PLAYS",
                    bold(if phone { 13.0 } else { 15.0 }),
                    alpha(OPP, a),
                    0.0,
                );
            }
        }
        // the turn's banner: a band of light that sweeps across (the phone has its own)
        if let (true, Some((txt, col, t0))) = (phone, &self.banner) {
            let t = ((now - t0) / 1.3) as f32;
            if t < 1.0 {
                super::phone_board::turn_banner(p, focus.center(), board.width(), txt, *col, t);
            }
        } else if let Some((txt, col, t0)) = &self.banner {
            let t = ((now - t0) / 1.25) as f32;
            if t < 1.0 {
                let a = if t < 0.18 {
                    t / 0.18
                } else if t > 0.7 {
                    (1.0 - t) / 0.3
                } else {
                    1.0
                };
                let h = if phone { 66.0 } else { 86.0 };
                let r = Rect::from_center_size(focus.center(), vec2(board.width(), h));
                p.rect_filled(r, 0.0, alpha(Color32::BLACK, 0.6 * a));
                // the sweep
                let sx = r.left() + r.width() * ((t / 0.6).min(1.0));
                let band = Rect::from_center_size(pos2(sx, r.center().y), vec2(r.width() * 0.35, h));
                glow(p, band.shrink2(vec2(band.width() * 0.3, h * 0.35)), 10.0, 0.0, *col, 30.0, a * 0.7);
                p.line_segment([r.left_top(), r.right_top()], Stroke::new(2.0, alpha(*col, a)));
                p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(2.0, alpha(*col, a)));
                let sz = (if phone { 36.0 } else { 54.0 }) * (1.0 + 0.12 * (1.0 - (t / 0.18).min(1.0)));
                text_rot(
                    p,
                    r.center() + vec2(0.0, 3.0),
                    Align2::CENTER_CENTER,
                    txt,
                    display(sz),
                    alpha(Color32::BLACK, a * 0.6),
                    0.0,
                );
                text_rot(p, r.center(), Align2::CENTER_CENTER, txt, display(sz), alpha(*col, a), 0.0);
            }
        }
    }
}

/// A screenshot scene (RB_SCENE=board RB_FX=what[:freeze]): on the quiet board, something happens
/// for real (through the engine) a moment after the board first shows; with a freeze time the
/// clock stops that many seconds after it, for a still of that instant.
#[derive(Clone)]
pub(super) struct SceneFx {
    pub what: String,
    pub freeze: Option<f64>,
    /// when it happened
    pub at: Option<f64>,
    pub frames: u32,
}

impl App {
    /// `RB_FX` on the board scene.
    pub(super) fn scene_fx_from_env(&mut self) {
        let Ok(v) = std::env::var("RB_FX") else { return };
        let (what, freeze) = match v.split_once(':') {
            Some((w, f)) => (w.to_string(), f.parse().ok()),
            None => (v, None),
        };
        self.scene_fx = Some(SceneFx { what, freeze, at: None, frames: 0 });
    }
    /// The clock a frame uses: a frozen scene stops it.
    pub(super) fn scene_clock(&self, now: f64) -> f64 {
        match &self.scene_fx {
            Some(SceneFx { at: Some(t), freeze: Some(f), .. }) => now.min(t + f),
            _ => now,
        }
    }
    /// Each frame: once the board has been on screen for a few frames, make the scene's thing happen.
    pub(super) fn scene_fx_tick(&mut self, g: &mut Game, now: f64) {
        let Some(s) = self.scene_fx.as_mut() else { return };
        s.frames += 1;
        if s.at.is_some() || s.frames < 8 || self.cine.board.width() < 10.0 {
            return;
        }
        s.at = Some(now);
        let what = s.what.clone();
        let you = self.seats().0;
        let foe = 1 - you;
        for _ in 0..10 {
            let uid = g.uid();
            g.players[you].runes.push(Rune { uid, dom: Dom::Fury, exhausted: false });
        }
        let enemy = g.bfs.iter().flat_map(|b| b.units.iter()).find(|u| u.ctrl == foe).map(|u| u.uid);
        let cast = |a: &mut App, g: &mut Game, name: &str, tgt: Option<u32>| {
            let uid = g.uid();
            let card = Card { uid, id: Cid::named(name) };
            g.players[you].hand.push(card.clone());
            a.select_card(g, card, None, now);
            if let Sel::Card { p, mode, .. } = &mut a.sel {
                if *mode == Mode::Loc {
                    p.loc = Some(Dest::Base);
                }
            }
            if let Some(t) = tgt {
                a.on_hit(g, Hit::Unit(t), now, false);
            } else {
                let act = a.advance(g, true, now);
                a.finish(g, act, now);
            }
        };
        match what.as_str() {
            "champion" => cast(self, g, "Jinx, Demolitionist", None),
            "volibear" => cast(self, g, "Volibear, Furious", None),
            "ahri" => cast(self, g, "Ahri, Alluring", None),
            "star" => cast(self, g, "Falling Star", enemy),
            "rocket" => cast(self, g, "Super Mega Death Rocket!", enemy),
            "beam" => cast(self, g, "Disintegrate", enemy),
            "void" => cast(self, g, "Void Seeker", enemy),
            "sky" => cast(self, g, "Sky Splitter", enemy),
            "legend" => {
                g.players[you].legend.id = Cid::named("Viktor, Herald of the Arcane");
                let l = g.players[you].legend.uid;
                if let Some(e) = g.abilities_of(l).first().cloned() {
                    self.act(g, Action::Ability { payer: e.payer, src: e.src, idx: e.idx, targets: vec![] }, now);
                }
            }
            "combat" | "conquer" => {
                if what == "conquer" {
                    for b in g.bfs.iter_mut() {
                        b.units.retain(|u| u.ctrl == you);
                    }
                }
                let to = g.bfs.iter().position(|b| b.ctrl == Some(foe)).unwrap_or(1);
                let units: Vec<u32> =
                    g.players[you].base.iter().filter(|u| !u.exhausted).map(|u| u.uid).take(2).collect();
                if !units.is_empty() {
                    self.act(g, Action::Move { uids: units, dest: Dest::Bf(to) }, now);
                }
            }
            _ => {}
        }
        // everyone passes (and the choices along the way are made for them), so what was played
        // resolves now: the still shows its effect, not a wait
        for _ in 0..16 {
            if let Some(req) = g.pending_req().cloned() {
                if what == "champion" {
                    break; // its choice is part of the scene
                }
                let ans = ai::ai_choose(g, &req);
                if g.answer(req.player(), ans).is_err() {
                    break;
                }
                continue;
            }
            if g.chain.is_empty() && g.showdown.is_none() {
                break;
            }
            let Some(p) = g.priority else { break };
            if g.dispatch(p, Action::Pass).is_err() {
                break;
            }
        }
        self.changed(g, now);
    }
}

/// The board as an arena: the cloth, the battlefields' own landscapes spread wide behind their
/// zones (each game's table looks like the places it's fought over), light from above and dark
/// edges. Light effects skip the drifting.
pub(super) fn arena(p: &Painter, board: Rect, g: &Game, now: f64, phone: bool) {
    mat(p, board);
    let n = g.bfs.len();
    if n == 0 {
        return;
    }
    // where each battlefield's zone was drawn (last frame): side by side, or one above the other
    let zones: Vec<Option<Rect>> = (0..n).map(|i| motion::anchor_at(motion::spot(motion::BF, i))).collect();
    let across =
        zones.iter().flatten().map(|r| r.center().x).fold((f32::MAX, f32::MIN), |a, x| (a.0.min(x), a.1.max(x)));
    let down = zones.iter().flatten().map(|r| r.center().y).fold((f32::MAX, f32::MIN), |a, y| (a.0.min(y), a.1.max(y)));
    let side_by_side = across.1 - across.0 >= down.1 - down.0;
    let calm = vfx::quality() == vfx::Quality::Light;
    for (i, b) in g.bfs.iter().enumerate() {
        let k = i as f32;
        let region = if side_by_side {
            let w = board.width() / n as f32;
            Rect::from_min_size(pos2(board.left() + k * w, board.top()), vec2(w, board.height()))
        } else {
            let h = board.height() / n as f32;
            Rect::from_min_size(pos2(board.left(), board.top() + k * h), vec2(board.width(), h))
        };
        if let Some((t, sz)) = crate::art::get_cid(b.id) {
            // slow drift, a little zoomed in (the picture breathes)
            let drift = if calm { 0.0 } else { (now * 0.05 + i as f64 * 1.7).sin() as f32 * 0.025 };
            let mut uv = arena_uv(sz, region.width() / region.height());
            uv = uv.shrink2(uv.size() * 0.06).translate(vec2(drift * uv.width(), 0.0));
            let tint = Color32::from_rgba_premultiplied(62, 62, 62, 92);
            p.image(t, region, uv, tint);
        } else {
            let th = theme_of(b.id);
            vfx::light(p, region.center(), region.size() * 0.55, th.c1, 0.10);
        }
    }
    // soften where the two landscapes meet, and fade them into the cloth at the ends
    let fade = Color32::from_rgb(18, 19, 22);
    if side_by_side {
        for i in 1..n {
            let x = board.left() + board.width() * i as f32 / n as f32;
            let w = board.width() * 0.08;
            draw::hgrad(
                p,
                Rect::from_min_max(pos2(x - w, board.top()), pos2(x, board.bottom())),
                alpha(fade, 0.0),
                alpha(fade, 0.7),
            );
            draw::hgrad(
                p,
                Rect::from_min_max(pos2(x, board.top()), pos2(x + w, board.bottom())),
                alpha(fade, 0.7),
                alpha(fade, 0.0),
            );
        }
    } else {
        for i in 1..n {
            let y = board.top() + board.height() * i as f32 / n as f32;
            let h = board.height() * 0.05;
            grad_rr(
                p,
                Rect::from_min_max(pos2(board.left(), y - h), pos2(board.right(), y)),
                0.0,
                0.0,
                alpha(fade, 0.0),
                alpha(fade, 0.7),
            );
            grad_rr(
                p,
                Rect::from_min_max(pos2(board.left(), y), pos2(board.right(), y + h)),
                0.0,
                0.0,
                alpha(fade, 0.7),
                alpha(fade, 0.0),
            );
        }
    }
    // light from above onto the middle of the table, dark edges
    let mid = board.center();
    vfx::light(
        p,
        pos2(mid.x, board.top() + board.height() * 0.36),
        vec2(board.width() * 0.55, board.height() * 0.5),
        Color32::from_rgb(255, 226, 170),
        0.09,
    );
    vfx::vignette(p, board, if phone { 70.0 } else { 140.0 }, 0.62);
}
