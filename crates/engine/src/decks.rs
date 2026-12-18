//! Deck import, export and validation.
//!
//! Imports the three formats Riftbound tools share:
//! * **Piltover Archive deck code** (`deckcode.rs`).
//! * **Text list**, as Piltover Archive exports it: `N Card Name` lines in blocks
//!   (legend, champion, main deck, battlefields, runes). Section headers such as
//!   `Legend:` / `Sideboard:` and `3x OGN-030` style lines are accepted too.
//! * **Tabletop Simulator list**: one `SET-NUM-ART` token per copy (`OGN-214-1 OGN-214-1 ...`).
//!   Pixelborn strings (base64 of `$`-joined TTS tokens) decode to the same thing.
//!
//! Construction rules are CR 103 (Core Rules, Oct 2026).

use crate::cards::{Cid, DeckList, Dom};
use crate::catalog::{catalog, CardData};
use crate::deckcode::{self, DeckCode};
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deck {
    pub name: String,
    pub legend: Option<usize>,
    /// The Chosen Champion (one copy, set aside from `main`; counts toward 40 and the copy limit).
    pub champion: Option<usize>,
    /// Main deck minus the Chosen Champion: units, spells and gear.
    pub main: Vec<(usize, u32)>,
    pub bfs: Vec<usize>,
    pub runes: Vec<(usize, u32)>,
    pub side: Vec<(usize, u32)>,
    /// Legends brought alongside the starting legend (Neeko, Blending In).
    pub legends: Vec<usize>,
    /// Printing chosen per card (keeps alt arts on export).
    pub codes: HashMap<usize, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Code,
    Text,
    Tts,
    Pixelborn,
}
impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Format::Code => "Piltover Archive code",
            Format::Text => "Text list",
            Format::Tts => "Tabletop Simulator list",
            Format::Pixelborn => "Pixelborn code",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Imported {
    pub deck: Deck,
    pub format: Format,
    pub problems: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    pub error: bool,
    pub msg: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hint {
    None,
    Legend,
    Champion,
    Main,
    Bf,
    Rune,
    Side,
}

fn cd(i: usize) -> &'static CardData {
    catalog().get(i)
}
/// Most copies of one card a list can hold: far past any legal deck, small enough that a pasted
/// "99999999 Gust" can't make exports (one entry per copy in TTS) run out of memory.
pub const MAX_COPIES: u32 = 99;
fn add(v: &mut Vec<(usize, u32)>, i: usize, n: u32) {
    if n == 0 {
        return;
    }
    match v.iter_mut().find(|x| x.0 == i) {
        Some(x) => x.1 = (x.1 + n.min(MAX_COPIES)).min(MAX_COPIES),
        None => v.push((i, n.min(MAX_COPIES))),
    }
}

// ============================================================================ import
pub fn import(input: &str) -> Result<Imported, String> {
    let t = input.trim();
    if t.is_empty() {
        return Err("Paste a deck code or a deck list.".into());
    }
    if deckcode::looks_like_code(t) {
        return from_code(t);
    }
    if let Some(tokens) = pixelborn(t) {
        return from_tts(&tokens.join(" "), Format::Pixelborn);
    }
    let tts_like = t.split_whitespace().all(|w| tts_token(w).is_some());
    if tts_like {
        return from_tts(t, Format::Tts);
    }
    from_text(t)
}

fn finish(mut deck: Deck, format: Format, mut problems: Vec<String>, order: Vec<(usize, u32, Hint)>) -> Imported {
    // sort the flat list into zones by hint, then by card type
    let mut champ_hint = None;
    let mut champ_any = false;
    for (i, n, h) in order {
        let c = cd(i);
        if c.is_token() {
            problems.push(format!("{} is a token and can't be in a deck", c.full));
            continue;
        }
        if h == Hint::Side {
            add(&mut deck.side, i, n);
            continue;
        }
        if c.is_legend() {
            if deck.legend.is_none() {
                deck.legend = Some(i);
                if n > 1 {
                    problems.push(format!("{n} copies of legend {}; using one", c.full));
                }
            } else if deck.legend != Some(i) && !deck.legends.contains(&i) {
                deck.legends.push(i);
            }
            continue;
        }
        if c.is_battlefield() {
            for _ in 0..n {
                deck.bfs.push(i);
            }
            continue;
        }
        if c.is_rune() {
            add(&mut deck.runes, i, n);
            continue;
        }
        if h == Hint::Champion && champ_hint.is_none() && c.is_champion_unit() {
            champ_hint = Some(i);
            champ_any = true;
        }
        add(&mut deck.main, i, n);
    }
    // Chosen Champion: the hinted card, else the first champion unit that matches the legend (CR 103.3.a)
    let pick = champ_hint.or_else(|| {
        let tag = deck.legend.and_then(|l| cd(l).champion_tag().map(|s| s.to_string()))?;
        deck.main.iter().map(|x| x.0).find(|&i| cd(i).is_champion_unit() && cd(i).tags.contains(&tag))
    });
    if let Some(ch) = pick {
        if let Some(x) = deck.main.iter_mut().find(|x| x.0 == ch) {
            x.1 = x.1.saturating_sub(1);
        }
        deck.main.retain(|x| x.1 > 0);
        deck.champion = Some(ch);
    }
    let _ = champ_any;
    Imported { deck, format, problems }
}

pub fn from_code(code: &str) -> Result<Imported, String> {
    let dc = deckcode::decode(code)?;
    let cat = catalog();
    let mut deck = Deck::default();
    let mut problems = vec![];
    let mut order = vec![];
    let mut resolve = |code: &str, problems: &mut Vec<String>| -> Option<usize> {
        match cat.by_code(code) {
            Some(i) => {
                deck.codes.entry(i).or_insert_with(|| code.to_string());
                Some(i)
            }
            None => {
                problems.push(format!("Unknown card {code}"));
                None
            }
        }
    };
    let champion = dc.champion.as_deref().and_then(|c| resolve(c, &mut problems));
    for (c, n) in &dc.main {
        if let Some(i) = resolve(c, &mut problems) {
            order.push((i, *n, if Some(i) == champion { Hint::Champion } else { Hint::None }));
        }
    }
    for (c, n) in &dc.side {
        if let Some(i) = resolve(c, &mut problems) {
            order.push((i, *n, Hint::Side));
        }
    }
    let legends: Vec<usize> = dc.legends.unwrap_or_default().iter().filter_map(|c| resolve(c, &mut problems)).collect();
    // the chosen champion rides in the main-deck array; if a code ever omits it, add the copy
    if let Some(ch) = champion {
        if !order.iter().any(|o| o.0 == ch && o.2 != Hint::Side) {
            order.push((ch, 1, Hint::Champion));
        }
    }
    let mut im = finish(deck, Format::Code, problems, order);
    for l in legends {
        if !im.deck.legends.contains(&l) {
            im.deck.legends.push(l);
        }
    }
    Ok(im)
}

fn tts_token(w: &str) -> Option<(String, u32)> {
    // SET-NUM-ART, e.g. OGN-214-1, OGN-007a-1, VEN-R01-1, VEN-SP1-1
    let mut parts = w.rsplitn(2, '-');
    let art: u32 = parts.next()?.parse().ok()?;
    let code = parts.next()?;
    crate::catalog::split_code(code)?;
    Some((code.to_string(), art))
}

fn pixelborn(t: &str) -> Option<Vec<String>> {
    if t.contains(char::is_whitespace) || t.len() < 12 {
        return None;
    }
    let bytes = b64(t)?;
    let s = String::from_utf8(bytes).ok()?;
    let v: Vec<String> = s.split('$').filter(|x| !x.is_empty()).map(|x| x.to_string()).collect();
    if v.is_empty() || !v.iter().all(|x| tts_token(x).is_some()) {
        return None;
    }
    Some(v)
}

fn b64(s: &str) -> Option<Vec<u8>> {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut out, mut buf, mut bits) = (vec![], 0u32, 0u32);
    for c in s.bytes() {
        if c == b'=' {
            break;
        }
        let v = A.iter().position(|&x| x == c)? as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
        buf &= (1 << bits) - 1;
    }
    Some(out)
}

pub fn from_tts(t: &str, format: Format) -> Result<Imported, String> {
    let cat = catalog();
    let mut deck = Deck::default();
    let mut problems = vec![];
    let mut order: Vec<(usize, u32, Hint)> = vec![];
    let mut prev_legend = false;
    for w in t.split_whitespace() {
        let Some((code, art)) = tts_token(w) else {
            problems.push(format!("Can't read \"{w}\""));
            continue;
        };
        // art 1 = standard; higher art numbers are alternate arts (as other tools assume)
        let code = if art > 1 && !code.ends_with(|c: char| c.is_ascii_alphabetic() || c == '*') {
            format!("{code}a")
        } else {
            code
        };
        let Some(i) = cat.by_code(&code) else {
            problems.push(format!("Unknown card {code}"));
            continue;
        };
        deck.codes.entry(i).or_insert(code);
        // TTS exports put the Chosen Champion right after the legend
        let hint = if prev_legend && cd(i).is_champion_unit() { Hint::Champion } else { Hint::None };
        prev_legend = cd(i).is_legend();
        match order.last_mut() {
            Some(o) if o.0 == i && o.2 == hint => o.1 += 1,
            _ => order.push((i, 1, hint)),
        }
    }
    if order.is_empty() {
        return Err("No cards found.".into());
    }
    Ok(finish(deck, format, problems, order))
}

/// Name with punctuation dropped, for one last try at a hand-typed card name.
fn loose(name: &str) -> String {
    crate::catalog::norm_name(name)
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ')
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn loose_match(name: &str) -> Option<usize> {
    let want = loose(name);
    if want.len() < 4 {
        return None;
    }
    let cat = catalog();
    let mut hits = cat.cards.iter().enumerate().filter(|(_, c)| loose(&c.full) == want).map(|(i, _)| i);
    let first = hits.next()?;
    // two different cards that only differ by punctuation: don't guess
    if hits.any(|i| cat.get(i).full != cat.get(first).full) {
        None
    } else {
        Some(first)
    }
}

fn plural_twin(name: &str) -> Option<String> {
    if name.len() < 4 {
        return None;
    }
    Some(match name.strip_suffix('s') {
        Some(stem) if !stem.ends_with('s') => stem.to_string(),
        _ => format!("{name}s"),
    })
}

fn section(line: &str) -> Option<Hint> {
    let l = line.trim().trim_end_matches(':').trim().to_lowercase();
    let l = l.split(" (").next().unwrap_or("").trim().to_string();
    Some(match l.as_str() {
        "legend" | "legends" | "champion legend" => Hint::Legend,
        "champion" | "chosen champion" => Hint::Champion,
        "main" | "main deck" | "maindeck" | "deck" | "units" | "spells" | "gear" | "cards" => Hint::Main,
        "battlefield" | "battlefields" => Hint::Bf,
        "rune" | "runes" | "rune deck" | "runedeck" | "rune pool" => Hint::Rune,
        "sideboard" | "side deck" | "side" | "sidedeck" => Hint::Side,
        _ => return None,
    })
}

pub fn from_text(t: &str) -> Result<Imported, String> {
    let cat = catalog();
    let mut deck = Deck::default();
    let mut problems = vec![];
    let mut order: Vec<(usize, u32, Hint)> = vec![];
    let mut hint = Hint::None;
    // unlabeled Piltover Archive blocks: [legend] [champion] [main] [battlefields] [runes] ([sideboard])
    let mut block: Vec<usize> = vec![]; // indexes into `order` for the current unlabeled block
    let mut blocks: Vec<Vec<usize>> = vec![];
    for raw in t.lines() {
        let line = raw.trim();
        if line.is_empty() {
            if !block.is_empty() {
                blocks.push(std::mem::take(&mut block));
            }
            continue;
        }
        if line.starts_with("//") || line.starts_with('#') {
            continue;
        }
        if let Some(h) = section(line) {
            hint = h;
            if !block.is_empty() {
                blocks.push(std::mem::take(&mut block));
            }
            continue;
        }
        // "Legend: Jinx, Loose Cannon" (Riot's Top Decks pages put the card on the label line)
        let mut line = line;
        if let Some((label, rest)) = line.split_once(':') {
            if let (Some(h), false) = (section(label), rest.trim().is_empty()) {
                hint = h;
                if !block.is_empty() {
                    blocks.push(std::mem::take(&mut block));
                }
                line = rest.trim();
            }
        }
        // "3 Name", "3x Name", "x3 Name", "Name x3", "3 Name (OGN-030)", "3x OGN-030"
        let (n, rest) = count_and_rest(line);
        let mut code_hint = None;
        let mut name = rest.trim().to_string();
        if let (Some(a), true) = (name.rfind('('), name.ends_with(')')) {
            let inside = name[a + 1..name.len() - 1].trim().to_string();
            if crate::catalog::split_code(&inside).is_some() {
                code_hint = Some(inside);
                name = name[..a].trim().to_string();
            }
        }
        let found = code_hint
            .as_deref()
            .and_then(|c| cat.by_code(c))
            .map(|i| (i, code_hint.clone().unwrap()))
            .or_else(|| cat.by_name(&name).map(|i| (i, cat.get(i).key.clone())))
            .or_else(|| cat.by_code(&name).map(|i| (i, name.to_ascii_uppercase())))
            // "Trapping Ground" for Trapping Grounds: lists typed by hand drop or add a plural s
            .or_else(|| plural_twin(&name).and_then(|n| cat.by_name(&n)).map(|i| (i, cat.get(i).key.clone())))
            // "Hunter's Circle" for Hunters' Circle, "Sona Harmonious" for Sona, Harmonious
            .or_else(|| loose_match(&name).map(|i| (i, cat.get(i).key.clone())));
        let Some((i, code)) = found else {
            problems.push(format!("Unknown card \"{name}\""));
            continue;
        };
        deck.codes.entry(i).or_insert(code);
        order.push((i, n, hint));
        if hint == Hint::None {
            block.push(order.len() - 1);
        }
    }
    if !block.is_empty() {
        blocks.push(block);
    }
    if order.is_empty() {
        return Err("No cards found. Lines should look like \"3 Gust\" or \"3x OGN-169\".".into());
    }
    // unlabeled: a one-card block right after the legend block is the champion; a main-card block
    // after the runes/battlefields is the sideboard
    let mut seen_legend_block = false;
    let mut seen_tail = false;
    for (bi, b) in blocks.iter().enumerate() {
        let all = |f: &dyn Fn(&CardData) -> bool| b.iter().all(|&k| f(cd(order[k].0)));
        if all(&|c| c.is_legend()) {
            seen_legend_block = true;
            continue;
        }
        if seen_legend_block
            && bi > 0
            && b.len() == 1
            && order[b[0]].1 == 1
            && cd(order[b[0]].0).is_champion_unit()
            && blocks[bi - 1].iter().all(|&k| cd(order[k].0).is_legend())
        {
            order[b[0]].2 = Hint::Champion;
            continue;
        }
        if all(&|c| c.is_rune() || c.is_battlefield()) {
            seen_tail = true;
            continue;
        }
        if seen_tail && all(&|c| !c.is_legend() && !c.is_rune() && !c.is_battlefield()) {
            for &k in b {
                order[k].2 = Hint::Side;
            }
        }
    }
    Ok(finish(deck, Format::Text, problems, order))
}

fn count_and_rest(line: &str) -> (u32, &str) {
    let l = line.trim();
    let digits: String = l.chars().take_while(|c| c.is_ascii_digit()).collect();
    if !digits.is_empty() {
        let rest = l[digits.len()..].trim_start();
        let rest =
            rest.strip_prefix('x').or_else(|| rest.strip_prefix('X')).filter(|r| r.starts_with(' ')).unwrap_or(rest);
        return (digits.parse().unwrap_or(1), rest.trim());
    }
    if let Some(r) = l.strip_prefix('x').or_else(|| l.strip_prefix('X')) {
        let d: String = r.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !d.is_empty() {
            return (d.parse().unwrap_or(1), r[d.len()..].trim());
        }
    }
    if let Some(p) = l.rfind(" x") {
        if let Ok(n) = l[p + 2..].trim().parse::<u32>() {
            return (n, l[..p].trim());
        }
    }
    (1, l)
}

// ============================================================================ export
impl Deck {
    fn code_of(&self, i: usize) -> String {
        self.codes.get(&i).cloned().unwrap_or_else(|| cd(i).key.clone())
    }
    /// All main-deck cards including the Chosen Champion.
    pub fn main_with_champion(&self) -> Vec<(usize, u32)> {
        let mut v = vec![];
        if let Some(c) = self.champion {
            add(&mut v, c, 1);
        }
        for &(i, n) in &self.main {
            add(&mut v, i, n);
        }
        v
    }
    pub fn main_count(&self) -> u32 {
        self.main.iter().map(|x| x.1).sum::<u32>() + self.champion.is_some() as u32
    }
    pub fn rune_count(&self) -> u32 {
        self.runes.iter().map(|x| x.1).sum()
    }

    pub fn to_code(&self) -> Result<String, String> {
        let mut main: Vec<(String, u32)> = vec![];
        let mut push = |code: String, n: u32| match main.iter_mut().find(|x| x.0 == code) {
            Some(x) => x.1 += n,
            None => main.push((code, n)),
        };
        if let Some(l) = self.legend {
            push(self.code_of(l), 1);
        }
        for (i, n) in self.main_with_champion() {
            push(self.code_of(i), n);
        }
        for &b in &self.bfs {
            push(self.code_of(b), 1);
        }
        for &(r, n) in &self.runes {
            push(self.code_of(r), n);
        }
        let dc = DeckCode {
            main,
            side: self.side.iter().map(|&(i, n)| (self.code_of(i), n)).collect(),
            champion: self.champion.map(|c| self.code_of(c)),
            legends: if self.legends.is_empty() {
                None
            } else {
                Some(self.legends.iter().map(|&l| self.code_of(l)).collect())
            },
        };
        deckcode::encode(&dc)
    }

    /// Piltover Archive text layout.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        let line = |o: &mut String, n: u32, i: usize| o.push_str(&format!("{n} {}\n", cd(i).full));
        if let Some(l) = self.legend {
            line(&mut out, 1, l);
        }
        for &l in &self.legends {
            line(&mut out, 1, l);
        }
        if let Some(c) = self.champion {
            out.push('\n');
            line(&mut out, 1, c);
        }
        if !self.main.is_empty() {
            out.push('\n');
            for &(i, n) in &self.main {
                line(&mut out, n, i);
            }
        }
        if !self.bfs.is_empty() {
            out.push('\n');
            for &b in &self.bfs {
                line(&mut out, 1, b);
            }
        }
        if !self.runes.is_empty() {
            out.push('\n');
            for &(r, n) in &self.runes {
                line(&mut out, n, r);
            }
        }
        if !self.side.is_empty() {
            out.push_str("\nSideboard:\n");
            for &(i, n) in &self.side {
                line(&mut out, n, i);
            }
        }
        out
    }

    pub fn to_tts(&self) -> String {
        let mut v: Vec<String> = vec![];
        let tok = |code: String| -> String {
            match code.strip_suffix('a') {
                Some(b) => format!("{b}-2"),
                None => format!("{}-1", code.trim_end_matches('*')),
            }
        };
        if let Some(l) = self.legend {
            v.push(tok(self.code_of(l)));
        }
        if let Some(c) = self.champion {
            v.push(tok(self.code_of(c)));
        }
        for &(i, n) in &self.main {
            for _ in 0..n {
                v.push(tok(self.code_of(i)));
            }
        }
        for &b in &self.bfs {
            v.push(tok(self.code_of(b)));
        }
        for &(r, n) in &self.runes {
            for _ in 0..n {
                v.push(tok(self.code_of(r)));
            }
        }
        v.join(" ")
    }

    /// Default deck name: the legend's name.
    pub fn title(&self) -> String {
        if !self.name.is_empty() {
            return self.name.clone();
        }
        self.legend.map(|l| cd(l).full.clone()).unwrap_or_else(|| "Untitled deck".into())
    }
    pub fn identity(&self) -> Vec<Dom> {
        self.legend.map(|l| cd(l).doms()).unwrap_or_default()
    }

    // ======================================================================== validation (CR 103)
    pub fn validate(&self) -> Vec<Issue> {
        let mut v = vec![];
        let err = |v: &mut Vec<Issue>, m: String| v.push(Issue { error: true, msg: m });
        let warn = |v: &mut Vec<Issue>, m: String| v.push(Issue { error: false, msg: m });
        let Some(legend) = self.legend else {
            err(&mut v, "No Champion Legend (CR 103.2).".into());
            return v;
        };
        let lg = cd(legend);
        let ident = lg.doms();
        let tag = lg.champion_tag().unwrap_or("").to_string();
        let fits = |c: &CardData| c.doms().iter().all(|d| ident.contains(d)); // 103.2.b.3-5
                                                                              // Chosen Champion (103.3.a)
        match self.champion {
            None => err(&mut v, format!("No Chosen Champion: add a {tag} champion unit (CR 103.3.a).")),
            Some(c) => {
                let ch = cd(c);
                if !ch.is_champion_unit() {
                    err(&mut v, format!("{} isn't a champion unit, so it can't be the Chosen Champion.", ch.full));
                } else if !ch.tags.contains(&tag) {
                    err(
                        &mut v,
                        format!("Chosen Champion {} doesn't match {}'s champion tag ({tag}).", ch.full, lg.full),
                    );
                }
            }
        }
        // size and copies (103.3, 103.3.b)
        let n = self.main_count();
        if n < 40 {
            err(&mut v, format!("Main Deck has {n} cards; it needs at least 40 (CR 103.3)."));
        }
        // copy limits count the Main Deck and the sideboard together (Tournament Rules 403.3, 601.1.c.3)
        let mut by_name: HashMap<&str, u32> = HashMap::new();
        for (i, n) in self.main_with_champion().into_iter().chain(self.side.iter().copied()) {
            *by_name.entry(cd(i).full.as_str()).or_default() += n;
        }
        let mut names: Vec<_> = by_name.iter().collect();
        names.sort();
        for (name, &k) in names {
            let c = cd(catalog().by_name(name).unwrap());
            if c.unique() && k > 1 {
                err(&mut v, format!("{k} copies of {name}; it's Unique, so the limit is 1 (CR 825)."));
            } else if k > 3 && !c.any_number() {
                err(&mut v, format!("{k} copies of {name}; the limit is 3 (CR 103.3.b)."));
            }
        }
        // signatures (103.3.d)
        let sigs: u32 = self.main_with_champion().iter().filter(|x| cd(x.0).is_signature()).map(|x| x.1).sum();
        if sigs > 3 {
            err(&mut v, format!("{sigs} Signature cards; the limit is 3 total (CR 103.3.d)."));
        }
        for (i, _) in self.main_with_champion() {
            let c = cd(i);
            if c.is_signature() && !c.tags.contains(&tag) {
                err(
                    &mut v,
                    format!(
                        "{} is a {} Signature card; this deck's legend is {tag} (CR 103.3.d).",
                        c.full,
                        c.champion_tag().unwrap_or("?")
                    ),
                );
            }
            if !fits(c) {
                err(
                    &mut v,
                    format!(
                        "{} ({}) is outside the deck's Domain Identity ({}) (CR 103.3.c).",
                        c.full,
                        c.domains.join("/"),
                        doms(&ident)
                    ),
                );
            }
            if c.is_legend() || c.is_rune() || c.is_battlefield() {
                err(&mut v, format!("{} can't be in the Main Deck.", c.full));
            }
        }
        // runes (103.4)
        let r = self.rune_count();
        if r != 12 {
            err(&mut v, format!("Rune Deck has {r} runes; it needs exactly 12 (CR 103.4)."));
        }
        for &(i, _) in &self.runes {
            if !fits(cd(i)) {
                err(
                    &mut v,
                    format!("{} doesn't match the deck's Domain Identity ({}) (CR 103.4.a).", cd(i).full, doms(&ident)),
                );
            }
        }
        // battlefields (103.5, 1v1 uses 3)
        if self.bfs.len() != 3 {
            err(&mut v, format!("{} battlefields; 1v1 decks bring 3 (CR 103.5).", self.bfs.len()));
        }
        let mut seen = vec![];
        for &b in &self.bfs {
            if seen.contains(&b) {
                err(&mut v, format!("Duplicate battlefield {} (CR 103.5).", cd(b).full));
            }
            seen.push(b);
            if !fits(cd(b)) {
                err(&mut v, format!("{} is outside the deck's Domain Identity (CR 103.5).", cd(b).full));
            }
        }
        // additional legends (103.1): only when a card asks for them
        if !self.legends.is_empty() {
            let allows = self.main_with_champion().iter().any(|x| cd(x.0).text.contains("different legends"));
            if !allows {
                err(
                    &mut v,
                    format!(
                        "{} extra legend(s) in the list; only one Champion Legend is allowed (CR 103.2).",
                        self.legends.len()
                    ),
                );
            } else if self.legends.len() > 3 {
                err(&mut v, "More than 3 additional legends.".into());
            }
        }
        // sideboard (Tournament Rules 601.1.c: up to 10 cards, Main Deck cards only)
        for (i, since) in self.banned() {
            warn(&mut v, format!("{} is banned in Standard (since {since}).", cd(i).full));
        }
        let side: u32 = self.side.iter().map(|x| x.1).sum();
        if side > 10 {
            warn(&mut v, format!("Sideboard has {side} cards; tournament play allows 10 (TR 601.1.c.1)."));
        }
        for &(i, _) in &self.side {
            let c = cd(i);
            if c.is_legend() || c.is_rune() || c.is_battlefield() {
                err(&mut v, format!("{} can't be in a sideboard: only Main Deck cards (TR 601.1.c.2).", c.full));
            }
        }
        if n > 40 {
            warn(&mut v, format!("Main Deck has {n} cards; tournament play needs exactly 40 (TR 601.1.b)."));
        }
        v
    }
    /// Main-deck cards, battlefields and the legend that are on the Standard ban list.
    pub fn banned(&self) -> Vec<(usize, &'static str)> {
        // the sideboard counts: a banned card can't be registered there either
        let mut ids: Vec<usize> = self
            .legend
            .into_iter()
            .chain(self.main_with_champion().iter().map(|x| x.0))
            .chain(self.bfs.iter().copied())
            .chain(self.side.iter().map(|x| x.0))
            .collect();
        ids.dedup();
        let mut out = vec![];
        for i in ids {
            if out.iter().any(|x: &(usize, &str)| x.0 == i) {
                continue;
            }
            if let Some(d) = crate::bans::banned_since(&cd(i).full) {
                out.push((i, d));
            }
        }
        out
    }
    pub fn is_legal(&self) -> bool {
        !self.validate().iter().any(|i| i.error)
    }

    /// Every distinct card in the deck (legend, champion, main, battlefields, side) that has no script yet.
    pub fn unscripted(&self) -> Vec<usize> {
        let cat = catalog();
        let mut all: Vec<usize> = self
            .legend
            .into_iter()
            .chain(self.champion)
            .chain(self.main.iter().map(|x| x.0))
            .chain(self.bfs.iter().copied())
            .collect();
        all.dedup();
        let mut out = vec![];
        for i in all {
            if cat.cid(i).is_none() && !cd(i).is_rune() && !out.contains(&i) {
                out.push(i);
            }
        }
        out
    }

    /// Engine deck, if every card is scripted.
    pub fn playable(&self) -> Result<DeckList, String> {
        let cat = catalog();
        let missing = self.unscripted();
        if !missing.is_empty() {
            return Err(format!(
                "{} card(s) not scripted yet: {}",
                missing.len(),
                missing.iter().take(6).map(|&i| cd(i).full.as_str()).collect::<Vec<_>>().join(", ")
            ));
        }
        let legend = self.legend.ok_or("No legend")?;
        let champion = self.champion.ok_or("No Chosen Champion")?;
        let cid = |i: usize| -> Cid { cat.cid(i).expect("scripted") };
        let mut runes: Vec<(Dom, usize)> = vec![];
        for &(r, n) in &self.runes {
            let d = cd(r).doms().first().copied().ok_or_else(|| format!("{} has no domain", cd(r).full))?;
            match runes.iter_mut().find(|x| x.0 == d) {
                Some(x) => x.1 += n as usize,
                None => runes.push((d, n as usize)),
            }
        }
        Ok(DeckList {
            name: self.title(),
            legend: cid(legend),
            champion: cid(champion),
            main: self.main_with_champion().into_iter().map(|(i, n)| (cid(i), n as usize)).collect(),
            runes,
            bfs: self.bfs.iter().map(|&b| cid(b)).collect(),
        })
    }

    /// The deck for one of the built-in starter lists.
    pub fn from_list(d: &DeckList) -> Deck {
        let cat = catalog();
        let idx = |id: Cid| cat.index_of_cid(id).expect("scripted card in snapshot");
        let mut deck = Deck {
            name: d.name.clone(),
            legend: Some(idx(d.legend)),
            champion: Some(idx(d.champion)),
            ..Default::default()
        };
        for &(id, n) in &d.main {
            add(&mut deck.main, idx(id), n as u32);
        }
        if let Some(x) = deck.main.iter_mut().find(|x| Some(x.0) == deck.champion) {
            x.1 = x.1.saturating_sub(1);
        }
        deck.main.retain(|x| x.1 > 0);
        deck.bfs = d.bfs.iter().map(|&b| idx(b)).collect();
        for &(dom, n) in &d.runes {
            if let Some(r) = cat.by_name(&format!("{} Rune", dom.name())) {
                add(&mut deck.runes, r, n as u32);
            }
        }
        deck
    }
}

fn doms(d: &[Dom]) -> String {
    d.iter().map(|x| x.name()).collect::<Vec<_>>().join("/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::DeckId;

    const PA_TEXT: &str = "1 Viktor, Herald of the Arcane

1 Viktor, Leader

3 Seal of Unity
3 Stupefy
3 Hidden Blade
3 Siphon Power
3 Soaring Scout
3 Cull the Weak
3 Watchful Sentry
3 Faithful Manufactor
3 Vanguard Captain
3 Cruel Patron
3 Machine Evangel
3 Grand Strategem
3 Harnessed Dragon

1 Targon's Peak
1 Trifarian War Camp
1 Obelisk of Power

12 Order Rune
";
    const TTS: &str = "OGN-265-1 OGN-246-1 OGN-245-1 OGN-245-1 OGN-245-1 OGN-095-1 OGN-095-1 OGN-095-1 OGN-213-1 OGN-213-1 OGN-213-1 OGN-266-1 OGN-266-1 OGN-266-1 OGN-216-1 OGN-216-1 OGN-216-1 OGN-209-1 OGN-209-1 OGN-209-1 OGN-096-1 OGN-096-1 OGN-096-1 OGN-211-1 OGN-211-1 OGN-211-1 OGN-218-1 OGN-218-1 OGN-218-1 OGN-208-1 OGN-208-1 OGN-208-1 OGN-239-1 OGN-239-1 OGN-239-1 OGN-233-1 OGN-233-1 OGN-233-1 OGN-234-1 OGN-234-1 OGN-234-1 OGN-289-1 OGN-294-1 OGN-284-1 OGN-214-1 OGN-214-1 OGN-214-1 OGN-214-1 OGN-214-1 OGN-214-1 OGN-214-1 OGN-214-1 OGN-214-1 OGN-214-1 OGN-214-1 OGN-214-1";

    fn viktor_ok(d: &Deck, problems: &[String]) {
        assert!(problems.is_empty(), "{problems:?}");
        let cat = catalog();
        assert_eq!(d.legend, cat.by_name("Viktor, Herald of the Arcane"));
        assert_eq!(d.champion, cat.by_name("Viktor, Leader"));
        assert_eq!(d.main_count(), 40);
        assert_eq!(d.rune_count(), 12);
        assert_eq!(d.bfs.len(), 3);
        assert!(d.is_legal(), "{:?}", d.validate());
    }

    #[test]
    fn imports_piltover_text_list() {
        let im = import(PA_TEXT).unwrap();
        assert_eq!(im.format, Format::Text);
        viktor_ok(&im.deck, &im.problems);
    }

    #[test]
    fn imports_tts_list_and_pixelborn() {
        let im = import(TTS).unwrap();
        assert_eq!(im.format, Format::Tts);
        viktor_ok(&im.deck, &im.problems);
        // the Pixelborn example from the same source is this list base64-encoded with '$'
        let pb = "T0dOLTI2NS0xJE9HTi0yNDYtMSRPR04tMjQ1LTEkT0dOLTI0NS0xJE9HTi0yNDUtMSRPR04tMDk1LTEkT0dOLTA5NS0xJE9HTi0wOTUtMSRPR04tMjEzLTEkT0dOLTIxMy0xJE9HTi0yMTMtMSRPR04tMjY2LTEkT0dOLTI2Ni0xJE9HTi0yNjYtMSRPR04tMjE2LTEkT0dOLTIxNi0xJE9HTi0yMTYtMSRPR04tMjA5LTEkT0dOLTIwOS0xJE9HTi0yMDktMSRPR04tMDk2LTEkT0dOLTA5Ni0xJE9HTi0wOTYtMSRPR04tMjExLTEkT0dOLTIxMS0xJE9HTi0yMTEtMSRPR04tMjE4LTEkT0dOLTIxOC0xJE9HTi0yMTgtMSRPR04tMjA4LTEkT0dOLTIwOC0xJE9HTi0yMDgtMSRPR04tMjM5LTEkT0dOLTIzOS0xJE9HTi0yMzktMSRPR04tMjMzLTEkT0dOLTIzMy0xJE9HTi0yMzMtMSRPR04tMjM0LTEkT0dOLTIzNC0xJE9HTi0yMzQtMSRPR04tMjg5LTEkT0dOLTI5NC0xJE9HTi0yODQtMSRPR04tMjE0LTEkT0dOLTIxNC0xJE9HTi0yMTQtMSRPR04tMjE0LTEkT0dOLTIxNC0xJE9HTi0yMTQtMSRPR04tMjE0LTEkT0dOLTIxNC0xJE9HTi0yMTQtMSRPR04tMjE0LTEkT0dOLTIxNC0xJE9HTi0yMTQtMQ==";
        let im = import(pb).unwrap();
        assert_eq!(im.format, Format::Pixelborn);
        viktor_ok(&im.deck, &im.problems);
    }

    #[test]
    fn code_round_trip_through_all_formats() {
        let a = import(PA_TEXT).unwrap().deck;
        let code = a.to_code().unwrap();
        let b = import(&code).unwrap();
        assert_eq!(b.format, Format::Code);
        viktor_ok(&b.deck, &b.problems);
        assert_eq!(b.deck.to_code().unwrap(), code);
        let c = import(&a.to_text()).unwrap().deck;
        assert_eq!(c.to_code().unwrap(), code);
        let t = import(&a.to_tts()).unwrap().deck;
        assert_eq!(t.to_code().unwrap(), code);
    }

    #[test]
    fn readme_code_is_a_kaisa_deck() {
        let im = import("CIAAAAAAAAAQCAAAA4AACAIAABMQAAILAAAAICIMDMOVOX3AM5UHIAIDAAACO6XYAEAQKAAABX3QDGACUABKIAQAAEBQAAAWDBOQCAQAABMHE").unwrap();
        let d = &im.deck;
        assert!(im.problems.is_empty(), "{:?}", im.problems);
        assert_eq!(cd(d.legend.unwrap()).champion_tag(), Some("Kai'Sa"));
        assert!(d.champion.is_some());
        assert!(!d.side.is_empty());
        eprintln!(
            "main {} runes {} bfs {} side {} issues {:?}",
            d.main_count(),
            d.rune_count(),
            d.bfs.len(),
            d.side.len(),
            d.validate()
        );
    }

    #[test]
    fn riot_top_decks_layout() {
        // playriftbound.com "Top Decks" pages: the legend and champion sit on their label lines
        let t = "Legend: Jinx, Loose Cannon\nChampion: Jinx, Demolitionist\nMain Deck:\n2 Jinx, Demolitionist\n3 Gust\nBattlefields:\n1 Targon's Peak\n1 Trapping Ground\nSideboard:\n1 Hunter's Circle\n1 Blitzcrank Impassive\nRune Pool:\n6 Fury Rune\n6 Chaos Rune\nSideboard:\n2 Gust";
        let im = import(t).unwrap();
        let cat = catalog();
        assert!(im.problems.is_empty(), "{:?}", im.problems);
        assert_eq!(im.deck.legend, cat.by_name("Jinx, Loose Cannon"));
        assert_eq!(im.deck.champion, cat.by_name("Jinx, Demolitionist"));
        assert_eq!(im.deck.rune_count(), 12);
        assert_eq!(im.deck.side.len(), 3, "{:?}", im.deck.side);
        assert!(
            im.deck.side.iter().any(|x| x.0 == cat.by_name("Hunters' Circle").unwrap()),
            "apostrophe in the wrong place still finds the card"
        );
        assert!(
            im.deck.side.iter().any(|x| x.0 == cat.by_name("Blitzcrank, Impassive").unwrap()),
            "a dropped comma still finds the card"
        );
        assert!(
            im.deck.bfs.contains(&cat.by_name("Trapping Grounds").unwrap()),
            "a dropped plural s still finds the card"
        );
    }

    #[test]
    fn labeled_sections_and_loose_lines() {
        let t = "Legend:\n1x Jinx - Loose Cannon\nChampion:\n1 Jinx, Demolitionist\nMain Deck:\n2x Jinx, Demolitionist\n3 x Gust\nGust x0\n3 Void Seeker (OGN-024)\nRunes:\n6 Fury Rune\n6 Chaos Rune\nBattlefields:\n1 Targon's Peak\nSideboard:\n2 Fight or Flight\n3 Nonexistent Card";
        let im = import(t).unwrap();
        let d = &im.deck;
        let cat = catalog();
        assert_eq!(d.champion, cat.by_name("Jinx, Demolitionist"));
        assert_eq!(d.main.iter().find(|x| Some(x.0) == d.champion).map(|x| x.1), Some(2));
        assert_eq!(d.side, vec![(cat.by_name("Fight or Flight").unwrap(), 2)]);
        assert_eq!(im.problems.len(), 1, "{:?}", im.problems);
        let issues = d.validate();
        assert!(issues.iter().any(|i| i.msg.contains("at least 40")));
        assert!(issues.iter().any(|i| i.msg.contains("battlefields")));
    }

    #[test]
    fn validation_catches_construction_errors() {
        let mut d = Deck::from_list(&DeckId::Jinx.list());
        assert!(d.is_legal(), "{:?}", d.validate());
        let cat = catalog();
        let gust = cat.by_name("Gust").unwrap();
        d.main.iter_mut().find(|x| x.0 == gust).unwrap().1 = 4;
        let off = cat.by_name("Stupefy").unwrap(); // Mind
        d.main.push((off, 1));
        let sig = cat.by_name("Icathian Rain").unwrap(); // Kai'Sa signature
        d.main.push((sig, 1));
        d.bfs.push(d.bfs[0]);
        let msgs: Vec<String> = d.validate().into_iter().map(|i| i.msg).collect();
        assert!(msgs.iter().any(|m| m.contains("4 copies of Gust")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("Stupefy") && m.contains("Domain Identity")));
        assert!(msgs.iter().any(|m| m.contains("Icathian Rain") && m.contains("Signature")));
        assert!(msgs.iter().any(|m| m.contains("Duplicate battlefield")));
    }

    #[test]
    fn starter_decks_are_legal_and_playable() {
        for id in [DeckId::Jinx, DeckId::Viktor] {
            let d = Deck::from_list(&id.list());
            assert!(d.is_legal(), "{:?}: {:?}", id, d.validate());
            assert_eq!(d.playable().unwrap().main, id.list().main);
            let back = import(&d.to_code().unwrap()).unwrap().deck;
            assert_eq!(back.playable().unwrap().main.iter().map(|x| x.1).sum::<usize>(), 40);
        }
        // the Viktor precon list (all Origins cards) is fully scripted
        let v = import(PA_TEXT).unwrap().deck;
        assert!(v.unscripted().is_empty(), "{:?}", v.unscripted());
        assert!(v.playable().is_ok());
    }
}
