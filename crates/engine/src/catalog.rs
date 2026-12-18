//! The bundled card snapshot (`data/cards.json`): every Riftbound card, one record per
//! distinct card (CR 132.4), with all of its printings. Built by `tools/build_cards.py`
//! from a scrape of the official Card Gallery with errata applied.
//!
//! The catalog answers "what is this card"; `cards.rs` answers "how does it play".
//! A catalog card is playable once it has a scripted `Cid` (see [`CardData::cid`]).

use crate::cards::{Cid, Dom};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Debug, Deserialize)]
pub struct Meta {
    pub source: String,
    pub scraped: String,
    pub printings: usize,
    pub cards: usize,
}

#[derive(Debug, Deserialize)]
pub struct CardData {
    /// Earliest standard printing, Piltover Archive style ("OGN-030").
    pub key: String,
    pub name: String,
    pub subtitle: String,
    /// Full card name: "Jinx, Demolitionist".
    pub full: String,
    #[serde(rename = "type")]
    pub ctype: String,
    /// Extra type labels: Champion, Signature, Token, Basic.
    #[serde(rename = "super")]
    pub supers: Vec<String>,
    pub domains: Vec<String>,
    pub energy: Option<i32>,
    pub power: Option<i32>,
    pub might: Option<i32>,
    pub tags: Vec<String>,
    pub rarity: String,
    /// Rules text with the gallery's symbol codes ([S] Might, [A] any rune, [C] this card's rune, [T] exhaust, [2] energy).
    pub text: String,
    pub errata: bool,
    pub printings: Vec<String>,
    /// Official card image URL for each printing (same order as `printings`).
    #[serde(default)]
    pub images: Vec<String>,
}

#[derive(Deserialize)]
struct File {
    meta: Meta,
    cards: Vec<CardData>,
}

pub struct Catalog {
    pub meta: Meta,
    pub cards: Vec<CardData>,
    by_code: HashMap<String, usize>,
    by_name: HashMap<String, usize>,
    by_short: HashMap<String, Vec<usize>>,
}

static CAT: OnceLock<Catalog> = OnceLock::new();

pub fn catalog() -> &'static Catalog {
    CAT.get_or_init(|| {
        // live content's card data if there is one (and it reads), else the bundled data
        let f: File = crate::content::get()
            .and_then(|o| o.cards)
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_else(|| serde_json::from_str(include_str!("../data/cards.json")).expect("bundled cards.json"));
        let mut c = Catalog {
            meta: f.meta,
            cards: f.cards,
            by_code: HashMap::new(),
            by_name: HashMap::new(),
            by_short: HashMap::new(),
        };
        // tokens the gallery doesn't list as cards; the text of the cards that make them defines them
        let tok = |name: &str, ctype: &str, might: Option<i32>, text: &str| CardData {
            key: format!("TOK-{}", name.to_uppercase().replace(' ', "")),
            name: name.into(),
            subtitle: String::new(),
            full: name.into(),
            ctype: ctype.into(),
            supers: vec!["Token".into()],
            domains: vec![],
            energy: None,
            power: None,
            might,
            tags: vec![],
            rarity: "Token".into(),
            text: text.into(),
            errata: false,
            printings: vec![],
            images: vec![],
        };
        for t in [
            tok("Mech", "Unit", Some(3), ""),
            tok("Sand Soldier", "Unit", Some(2), ""),
            tok("Tentacle", "Unit", Some(1), ""),
            tok(
                "Shadow Clone",
                "Unit",
                Some(0),
                "When I attack, you may banish a unit from your trash. If you do, give me [Assault 4] this turn.",
            ),
            tok(
                "Bomb",
                "Gear",
                None,
                "[Deploy]\nWhen this dies, deal 2 to an enemy unit here and kill your other Bombs here.",
            ),
        ] {
            c.cards.push(t);
        }
        // Sealed (CR 602): a deck may have no Legend, and may play blank battlefields (602.3.d)
        let blank = |name: &str, ctype: &str, key: &str| CardData {
            key: key.into(),
            name: name.into(),
            subtitle: String::new(),
            full: name.into(),
            ctype: ctype.into(),
            supers: vec!["Blank".into()],
            domains: vec![],
            energy: None,
            power: None,
            might: None,
            tags: vec![],
            rarity: "Blank".into(),
            text: String::new(),
            errata: false,
            printings: vec![],
            images: vec![],
        };
        c.cards.push(blank(crate::sealed::NO_LEGEND, "Legend", "BLK-LEGEND"));
        c.cards.push(blank(crate::sealed::BLANK_BF, "Battlefield", "BLK-FIELD"));
        for (i, d) in c.cards.iter().enumerate() {
            for p in &d.printings {
                c.by_code.insert(p.to_ascii_uppercase(), i);
            }
            c.by_name.insert(norm_name(&d.full), i);
            c.by_short.entry(norm_name(&d.name)).or_default().push(i);
        }
        c
    })
}

/// Lower-case, unify apostrophes and the " - " / ", " name separators, collapse spaces.
pub fn norm_name(s: &str) -> String {
    let s = s.replace(['’', '‘', '`'], "'").replace(" - ", ", ").replace(" – ", ", ").replace(" — ", ", ");
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Split "OGN-007a" / "ogn-302*" / "VEN-SP1" / "RAD-R01a" into (SET, number, variant).
pub fn split_code(code: &str) -> Option<(String, String, String)> {
    let (set, rest) = code.trim().split_once('-')?;
    if set.len() != 3 || !set.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let rest = rest.trim();
    let up = rest.to_ascii_uppercase();
    let (prefix, tail) = if up.starts_with("SP") {
        ("SP", &rest[2..])
    } else if up.starts_with('R') || up.starts_with('T') {
        (&up[..1], &rest[1..])
    } else {
        ("", rest)
    };
    let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let variant = tail[digits.len()..].to_ascii_lowercase();
    if variant.len() > 1 || !variant.chars().all(|c| c.is_ascii_lowercase() || c == '*') {
        return None;
    }
    Some((set.to_ascii_uppercase(), format!("{prefix}{digits}"), variant))
}

impl Catalog {
    pub fn get(&self, i: usize) -> &CardData {
        &self.cards[i]
    }
    /// Find a card by a printing code. Unknown variants fall back to the base printing.
    pub fn by_code(&self, code: &str) -> Option<usize> {
        let (set, num, var) = split_code(code)?;
        let var = if var == "s" { "*".to_string() } else { var };
        let full = format!("{set}-{num}{var}");
        if let Some(&i) = self.by_code.get(&full) {
            return Some(i);
        }
        // number width differs between sources ("SP1" vs "SP01", "007" vs "7")
        let (pre, digits): (String, String) = (
            num.chars().take_while(|c| c.is_ascii_alphabetic()).collect(),
            num.chars().skip_while(|c| c.is_ascii_alphabetic()).collect(),
        );
        let n: u32 = digits.parse().ok()?;
        let widths: &[usize] = match pre.as_str() {
            "" => &[3],
            "R" | "T" => &[2],
            _ => &[1, 2],
        };
        for v in [var.as_str(), ""] {
            for &w in widths {
                let k = format!("{set}-{pre}{n:0w$}{v}");
                if let Some(&i) = self.by_code.get(&k) {
                    return Some(i);
                }
            }
        }
        // rune printings the gallery doesn't list (SFD-R05a, UNL-R01...): R01..R06 are always
        // Fury, Calm, Mind, Body, Chaos, Order, the same order as VEN/RAD runes
        if pre == "R" && (1..=6).contains(&n) {
            for k in [format!("VEN-R{n:02}"), format!("RAD-R{n:02}")] {
                if let Some(&i) = self.by_code.get(&k) {
                    return Some(i);
                }
            }
        }
        None
    }
    /// Find a card by name: full name ("Jinx, Demolitionist" or "Jinx - Demolitionist"),
    /// or a short name when only one card has it ("Gust").
    pub fn by_name(&self, name: &str) -> Option<usize> {
        let n = norm_name(name);
        if let Some(&i) = self.by_name.get(&n) {
            return Some(i);
        }
        // trailing printing hints: "Order Rune (Alternate Art)", "Darius - Hand of Noxus (Overnumbered)"
        if let Some(p) = n.rfind(" (") {
            if n.ends_with(')') {
                return self.by_name(&n[..p]);
            }
        }
        match self.by_short.get(&n) {
            Some(v) if v.len() == 1 => Some(v[0]),
            _ => None,
        }
    }
    /// The card's id if it's scripted (playable).
    pub fn cid(&self, i: usize) -> Option<Cid> {
        if crate::cards::defs().get(i).is_some_and(|d| d.scripted) {
            Some(Cid(i as u16))
        } else {
            None
        }
    }
    pub fn index_of_cid(&self, id: Cid) -> Option<usize> {
        Some(id.idx())
    }
    pub fn scripted_count(&self) -> usize {
        crate::cards::defs().iter().filter(|d| d.scripted && !d.token).count()
    }
    /// Cards that can go in a deck (no tokens), for progress reporting.
    pub fn deckable(&self) -> impl Iterator<Item = (usize, &CardData)> {
        self.cards.iter().enumerate().filter(|(_, c)| !c.is_token())
    }
}

impl CardData {
    pub fn is_legend(&self) -> bool {
        self.ctype == "Legend"
    }
    pub fn is_battlefield(&self) -> bool {
        self.ctype == "Battlefield"
    }
    pub fn is_rune(&self) -> bool {
        self.ctype == "Rune"
    }
    pub fn is_unit(&self) -> bool {
        self.ctype == "Unit"
    }
    pub fn is_token(&self) -> bool {
        self.ctype == "Token" || self.supers.iter().any(|s| s == "Token") || self.is_blank()
    }
    /// Sealed stand-ins: "No Legend" and "Blank Battlefield" (never in packs, lists or the builder).
    pub fn is_blank(&self) -> bool {
        self.supers.iter().any(|s| s == "Blank")
    }
    pub fn is_signature(&self) -> bool {
        self.supers.iter().any(|s| s == "Signature")
    }
    pub fn is_champion_unit(&self) -> bool {
        self.is_unit() && self.supers.iter().any(|s| s == "Champion")
    }
    pub fn doms(&self) -> Vec<Dom> {
        self.domains.iter().filter_map(|d| Dom::parse(d)).collect()
    }
    /// The champion tag of a legend or champion unit (the tag that names the champion).
    pub fn champion_tag(&self) -> Option<&str> {
        self.tags.iter().find(|t| **t == self.name).map(|s| s.as_str()).or(self.tags.first().map(|s| s.as_str()))
    }
    /// "Your deck can have any number of cards named X."
    pub fn any_number(&self) -> bool {
        self.text.contains("any number of cards named")
    }
    /// [Unique] (825): only one copy of this name in a deck.
    pub fn unique(&self) -> bool {
        self.text.contains("[Unique]")
    }
    /// Copies of this name a deck may hold (103.3.b, 825).
    pub fn copy_limit(&self) -> u32 {
        if self.any_number() {
            u32::MAX
        } else if self.unique() {
            1
        } else {
            3
        }
    }
    pub fn set(&self) -> &str {
        &self.key[..3]
    }
    /// Image URL for a printing code (falls back to the card's first printing).
    pub fn image_for(&self, code: &str) -> Option<&str> {
        let i = self.printings.iter().position(|p| p.eq_ignore_ascii_case(code)).unwrap_or(0);
        self.images.get(i).or(self.images.first()).map(|s| s.as_str()).filter(|s| !s.is_empty())
    }
    /// Battlefield scans are landscape.
    pub fn landscape(&self) -> bool {
        self.is_battlefield()
    }
    /// Rules text with symbol codes spelled out, for display.
    pub fn pretty_text(&self) -> String {
        pretty(&self.text, &self.doms())
    }
}

/// Turn gallery symbol codes into words: "[1][C]" -> "1 Energy + Fury", "+2 [S]" -> "+2 Might".
/// `[C]` is a rune of the card's own domain(s).
pub fn pretty(text: &str, doms: &[Dom]) -> String {
    let own =
        if doms.is_empty() { "rune".to_string() } else { doms.iter().map(|d| d.name()).collect::<Vec<_>>().join("/") };
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut last_cost = false;
    while let Some(a) = rest.find('[') {
        out.push_str(&rest[..a]);
        let is_cost = |t: &str| {
            t.chars().all(|c| c.is_ascii_digit()) || matches!(t, "A" | "C" | "R" | "G" | "B" | "O" | "P" | "Y")
        };
        let Some(b) = rest[a..].find(']') else {
            out.push_str(&rest[a..]);
            return out;
        };
        let tok = &rest[a + 1..a + b];
        let word: String = match tok {
            "S" | "M" => "Might".into(),
            "A" => "any-rune".into(),
            "C" => own.clone(),
            "T" | "E" => "Exhaust".into(),
            ">" => "—".into(),
            ">>" => String::new(),
            "R" => "Fury".into(),
            "G" => "Calm".into(),
            "B" => "Mind".into(),
            "O" => "Body".into(),
            "P" => "Chaos".into(),
            "Y" => "Order".into(),
            "ADD" => "add".into(),
            t if t.chars().all(|c| c.is_ascii_digit()) => format!("{t} Energy"),
            t => t.to_string(),
        };
        let cost = is_cost(tok);
        if cost && last_cost && a == 0 {
            out.push_str(" + ");
        }
        last_cost = cost;
        out.push_str(&word);
        rest = &rest[a + b + 1..];
    }
    out.push_str(rest);
    out.replace("— —", "—").replace("  ", " ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snapshot_loads_and_maps_scripted_cards() {
        let c = catalog();
        assert!(c.cards.len() > 1000, "{}", c.cards.len());
        assert!(c.scripted_count() >= 45);
        let j = c.by_name("Jinx - Demolitionist").unwrap();
        assert_eq!(c.get(j).key, "OGN-030");
        assert_eq!(c.cid(j), Some(Cid::named("Jinx, Demolitionist")));
        assert_eq!(c.by_code("ogn-030"), Some(j));
        assert_eq!(c.by_code("OGN-30"), Some(j));
        let rune = c.by_code("OGN-214a").unwrap();
        assert_eq!(c.get(rune).full, "Order Rune");
        assert_eq!(c.by_code("VEN-R01"), c.by_name("Fury Rune"));
        assert!(c.by_code("OGN-302s").is_some() && c.by_code("OGN-302s") == c.by_code("OGN-253"));
        assert_eq!(c.get(c.by_name("Karma, Channeler").unwrap()).champion_tag(), Some("Karma"));
        assert!(c.by_name("Gust").is_some());
    }
    #[test]
    fn every_script_names_a_real_card() {
        let names: Vec<String> = crate::scripts::registry().keys().cloned().collect();
        let c = catalog();
        for n in names {
            assert!(c.by_name(&n).is_some(), "script for unknown card: {n}");
        }
    }
    #[test]
    fn pretty_symbols() {
        assert_eq!(
            pretty("[Accelerate] (You may pay [1][C] as an additional cost.) +2 [S]", &[Dom::Fury]),
            "Accelerate (You may pay 1 Energy + Fury as an additional cost.) +2 Might"
        );
    }
}
