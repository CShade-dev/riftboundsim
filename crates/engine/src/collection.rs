//! Your card collection: read from a collection app's export (Runes and the like), and what a
//! deck still needs from it.
//!
//! The reader is deliberately loose, because export formats differ and change. It takes:
//! - plain lists: "3 Jinx, Loose Cannon", "3x OGN-030", "x3 Gust", "Gust x3", "Gust (OGN-169) x2",
//!   "OGN-169 Gust 2", "[OGN-169] Gust ×2"
//! - Tabletop Simulator strings: "OGN-214-1 OGN-214-1 OGN-214-1" (each code is one card)
//! - CSV / TSV / semicolon tables with a header row: a quantity column (quantity, qty, count,
//!   amount, copies, owned...) and a name and/or card code column; set + number columns work too
//!
//! Foils, alt arts, signed and overnumbered printings all count as the card itself. Tokens are
//! skipped. A card listed twice adds up.

use crate::catalog::{catalog, split_code, CardData};
use crate::decks::Deck;
use std::collections::HashMap;

/// Owned copies by catalog index.
pub type Owned = HashMap<usize, u32>;

/// What came out of an export.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parsed {
    pub owned: Owned,
    /// lines that named a card
    pub lines: usize,
    /// lines that looked like a card but matched nothing (first few, as written)
    pub unknown: Vec<String>,
    pub unknown_n: usize,
    /// read as a table (CSV / TSV) rather than a list
    pub table: bool,
    /// token cards listed (Recruit, Sprite, Gold...): not deck cards, so left out
    pub tokens: u32,
}
impl Parsed {
    pub fn cards(&self) -> u32 {
        self.owned.values().sum()
    }
    pub fn kinds(&self) -> usize {
        self.owned.len()
    }
    /// The collection has rune cards in it (if not, runes are taken as owned: few people log basics).
    pub fn has_runes(&self) -> bool {
        has_runes(&self.owned)
    }
}
pub fn has_runes(o: &Owned) -> bool {
    o.keys().any(|&i| catalog().get(i).is_rune())
}

/// Printing words that follow a name in exports; the card is the same.
const VARIANT: &[&str] = &[
    "foil",
    "non-foil",
    "nonfoil",
    "normal",
    "regular",
    "alt art",
    "alternate art",
    "alt-art",
    "showcase",
    "signature",
    "signed",
    "overnumbered",
    "promo",
    "holo",
    "full art",
    "extended art",
    "borderless",
    "english",
    "en",
    "near mint",
    "nm",
    "lp",
    "mp",
];

fn strip_variants(name: &str) -> String {
    let mut s = name.trim().to_string();
    loop {
        let before = s.clone();
        // "(Foil)", "[Foil]", "{Foil}" at the end
        for (o, c) in [('(', ')'), ('[', ']'), ('{', '}')] {
            if s.ends_with(c) {
                if let Some(a) = s.rfind(o) {
                    let inner = s[a + 1..s.len() - 1].trim().to_lowercase();
                    if VARIANT.contains(&inner.as_str())
                        || split_code(&inner).is_some()
                        || inner.chars().all(|c| c.is_ascii_digit() || c == '/')
                    {
                        s = s[..a].trim().to_string();
                    }
                }
            }
        }
        // " - Foil", " / Foil", ", Foil", " Foil"
        let low = s.to_lowercase();
        for v in VARIANT {
            for sep in [" - ", " – ", " / ", ", ", " "] {
                let tail = format!("{sep}{v}");
                if low.ends_with(&tail) && s.len() > tail.len() {
                    s = s[..s.len() - tail.len()].trim().to_string();
                    break;
                }
            }
        }
        if s == before {
            return s;
        }
    }
}

enum Found {
    Card(usize),
    Token,
    Nothing,
}
fn find(name: &str, code: Option<&str>) -> Found {
    let cat = catalog();
    let i = code.and_then(|c| cat.by_code(c)).or_else(|| {
        let n = strip_variants(name);
        if n.is_empty() {
            return None;
        }
        cat.by_name(&n).or_else(|| cat.by_code(&n)).or_else(|| cat.by_name(name))
    });
    match i {
        Some(i) if cat.get(i).is_token() => Found::Token,
        Some(i) => Found::Card(i),
        None => Found::Nothing,
    }
}

/// A card code anywhere in a piece of text: "OGN-030", "ogn-030a", "SFD-R05", "OGN-214-1".
fn code_in(s: &str) -> Option<(String, std::ops::Range<usize>)> {
    let b = s.as_bytes();
    for st in 0..b.len() {
        if st > 0 && b[st - 1].is_ascii_alphanumeric() {
            continue;
        }
        if st + 5 > b.len()
            || b[st + 3] != b'-'
            || !b[st..st + 3].iter().all(|c| c.is_ascii_alphanumeric())
            || !b[st..st + 3].iter().any(|c| c.is_ascii_alphabetic())
        {
            continue;
        }
        let mut e = st + 4;
        while e < b.len() && (b[e].is_ascii_alphanumeric() || b[e] == b'*') {
            e += 1;
        }
        if split_code(&s[st..e]).is_some() {
            // a TTS copy suffix "-1" belongs to the code
            let mut e2 = e;
            if e2 + 1 < b.len() && b[e2] == b'-' && b[e2 + 1].is_ascii_digit() {
                e2 += 2;
                while e2 < b.len() && b[e2].is_ascii_digit() {
                    e2 += 1;
                }
            }
            return Some((s[st..e].to_string(), st..e2));
        }
    }
    None
}

/// The copy count on a list line, and the rest of it.
fn count_of(line: &str) -> (Option<u32>, String) {
    let l = line.trim();
    let num = |s: &str| {
        s.trim().trim_start_matches(['x', 'X', '×']).trim_end_matches(['x', 'X', '×']).trim().parse::<u32>().ok()
    };
    // leading: "3 Name", "3x Name", "x3 Name", "3× Name"
    let first = l.split_whitespace().next().unwrap_or("");
    if let Some(n) = num(first).filter(|_| {
        first.chars().any(|c| c.is_ascii_digit()) && (first.chars().all(|c| c.is_ascii_digit()) || first.len() <= 5)
    }) {
        return (Some(n), l[first.len()..].trim().to_string());
    }
    // trailing: "Name x3", "Name ×3", "Name 3", "Name (3)", "Name: 3", "Name - 3"
    let t = l.trim_end_matches(')').trim_end();
    let last = t.rsplit(|c: char| c.is_whitespace() || c == '(' || c == ':').next().unwrap_or("");
    if !last.is_empty()
        && last.len() < t.len()
        && last.chars().any(|c| c.is_ascii_digit())
        && (last.starts_with(['x', 'X', '×'])
            || last.ends_with(['x', 'X', '×'])
            || last.chars().all(|c| c.is_ascii_digit()))
    {
        if let Some(n) = num(last) {
            let rest = t[..t.len() - last.len()].trim_end().trim_end_matches(['(', ':', '-', '–', ',']).trim_end();
            // a bare trailing number on a line that already had a code is still a count, but
            // "Name 2" with no x where the name itself is a card stays a name ("Mech 2" isn't a card anyway)
            return (Some(n), rest.to_string());
        }
    }
    (None, l.to_string())
}

fn is_header_word(s: &str) -> bool {
    let s = s.trim().trim_matches('"').to_lowercase();
    [
        "quantity",
        "qty",
        "count",
        "amount",
        "copies",
        "owned",
        "total",
        "number owned",
        "name",
        "card",
        "card name",
        "cardname",
        "code",
        "card code",
        "card id",
        "id",
        "set",
        "set code",
        "number",
        "collector number",
        "card number",
        "foil",
        "variant",
        "rarity",
        "price",
    ]
    .contains(&s.as_str())
}

/// Split one CSV/TSV row, honoring double quotes.
fn split_row(line: &str, delim: char) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut q = false;
    let mut it = line.chars().peekable();
    while let Some(c) = it.next() {
        if c == '"' {
            if q && it.peek() == Some(&'"') {
                cur.push('"');
                it.next();
            } else {
                q = !q;
            }
        } else if c == delim && !q {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    out.push(cur);
    out.into_iter().map(|s| s.trim().to_string()).collect()
}

fn add(p: &mut Parsed, i: usize, n: u32) {
    if n > 0 {
        let e = p.owned.entry(i).or_default();
        *e = e.saturating_add(n).min(9999);
    }
    p.lines += 1;
}
fn token(p: &mut Parsed, n: u32) {
    p.tokens = p.tokens.saturating_add(n);
    p.lines += 1;
}
fn miss(p: &mut Parsed, line: &str) {
    p.unknown_n += 1;
    if p.unknown.len() < 12 {
        p.unknown.push(line.chars().take(80).collect());
    }
}

/// Read an export. Errors only when nothing at all could be read.
pub fn parse(text: &str) -> Result<Parsed, String> {
    let text = text.trim_start_matches('\u{feff}');
    let lines: Vec<&str> = text.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
    if lines.is_empty() {
        return Err("Nothing to read. Paste the exported list.".into());
    }
    let mut p = Parsed::default();
    // a table: the first line splits into header words on a delimiter
    // a table: a header row (in the first few lines, after any title) splits into header words
    let header = |l: &str| {
        ['\t', ',', ';'].into_iter().find(|&d| {
            let h = split_row(l, d);
            h.len() >= 2 && h.iter().filter(|w| is_header_word(w)).count() >= 2
        })
    };
    let table = lines.iter().take(5).enumerate().find_map(|(k, l)| header(l).map(|d| (k, d)));
    if let Some((h0, d)) = table {
        p.table = true;
        let head: Vec<String> = split_row(lines[h0], d).iter().map(|h| h.trim_matches('"').to_lowercase()).collect();
        let col = |names: &[&str]| head.iter().position(|h| names.contains(&h.as_str()));
        let q = col(&["quantity", "qty", "count", "amount", "copies", "owned", "number owned", "total", "#"]);
        let name = col(&["name", "card name", "cardname", "card", "title"]);
        let code = col(&["code", "card code", "card id", "id", "sku", "collector code"]);
        let set = col(&["set", "set code", "expansion", "set id"]);
        let num = col(&["number", "collector number", "card number", "no", "no."]);
        if name.is_none() && code.is_none() && (set.is_none() || num.is_none()) {
            return Err("This table has no card name or card code column.".into());
        }
        for l in &lines[h0 + 1..] {
            let row = split_row(l, d);
            let get = |c: Option<usize>| c.and_then(|c| row.get(c)).map(|s| s.as_str()).unwrap_or("");
            let n = match q {
                Some(_) => match get(q).parse::<f64>() {
                    Ok(x) if x >= 0.0 => x.round() as u32,
                    _ => {
                        if row.iter().all(|c| c.is_empty()) {
                            continue;
                        }
                        1
                    }
                },
                None => 1,
            };
            let mut c = get(code).to_string();
            if split_code(&c).is_none() && !get(set).is_empty() && !get(num).is_empty() {
                c = format!("{}-{}", get(set), get(num));
            }
            let nm = get(name);
            match find(nm, Some(c.as_str()).filter(|c| !c.is_empty())) {
                Found::Card(i) => add(&mut p, i, n),
                Found::Token => token(&mut p, n),
                Found::Nothing => {
                    if !(nm.is_empty() && c.is_empty()) {
                        miss(&mut p, l)
                    }
                }
            }
        }
    } else {
        for (k, l) in lines.iter().enumerate() {
            let low = l.to_lowercase();
            // comments, section headers ("Main:", "## Binder: All My Cards", "Foils"), totals
            if l.starts_with("//")
                || l.starts_with('#')
                || (l.ends_with(':') && !l.chars().any(|c| c.is_ascii_digit()))
                || low.starts_with("total")
                || low.starts_with("binder")
                || low.starts_with("exported")
                || !l.chars().any(|c| c.is_alphabetic())
            {
                continue;
            }
            // Tabletop Simulator: every token a code
            let toks: Vec<&str> = l.split_whitespace().collect();
            if toks.len() > 1 && toks.iter().all(|t| code_in(t).is_some_and(|(_, r)| r.start == 0 && r.end == t.len()))
            {
                for t in toks {
                    match code_in(t).map_or(Found::Nothing, |(c, _)| find("", Some(&c))) {
                        Found::Card(i) => add(&mut p, i, 1),
                        Found::Token => token(&mut p, 1),
                        Found::Nothing => miss(&mut p, t),
                    }
                }
                continue;
            }
            let (n, rest) = count_of(l);
            let (code, name) = match code_in(&rest) {
                Some((c, r)) => {
                    let mut nm = format!("{} {}", &rest[..r.start], &rest[r.end..]);
                    nm = nm.replace(['[', ']'], " ").replace("()", " ");
                    (
                        Some(c),
                        nm.split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ")
                            .trim_matches(['-', '–', ',', '|', ' '])
                            .to_string(),
                    )
                }
                None => (None, rest.clone()),
            };
            // a trailing count after a code: "OGN-169 Gust 2"
            let (n, name) = match (n, &code) {
                (None, Some(_)) => {
                    let (m, nm) = count_of(&name);
                    (m, nm)
                }
                _ => (n, name),
            };
            match find(&name, code.as_deref()) {
                Found::Card(i) => add(&mut p, i, n.unwrap_or(1)),
                Found::Token => token(&mut p, n.unwrap_or(1)),
                // a first line with no count or code that isn't a card is a title ("All My Cards")
                Found::Nothing if k == 0 && n.is_none() && code.is_none() => {}
                Found::Nothing => miss(&mut p, l),
            }
        }
    }
    if p.owned.is_empty() {
        if p.tokens > 0 && p.unknown_n == 0 {
            return Err("Only token cards in that list; nothing that goes in a deck.".into());
        }
        return Err(if p.unknown_n > 0 {
            format!("No cards recognized ({} lines didn't match a card). First one: \"{}\"", p.unknown_n, p.unknown[0])
        } else {
            "No cards found in that text.".into()
        });
    }
    Ok(p)
}

/// One card a deck needs more copies of.
#[derive(Clone, Debug, PartialEq)]
pub struct Need {
    pub card: usize,
    pub need: u32,
    pub have: u32,
}
impl Need {
    pub fn short(&self) -> u32 {
        self.need.saturating_sub(self.have)
    }
}

/// Every card the deck uses (legend, champion and main, battlefields, runes, sideboard if asked),
/// with copies needed.
pub fn needs(d: &Deck, side: bool) -> Vec<(usize, u32)> {
    let mut v: Vec<(usize, u32)> = vec![];
    let mut put = |i: usize, n: u32| match v.iter_mut().find(|x| x.0 == i) {
        Some(x) => x.1 += n,
        None => v.push((i, n)),
    };
    if let Some(l) = d.legend {
        put(l, 1);
    }
    for &l in &d.legends {
        put(l, 1);
    }
    for (i, n) in d.main_with_champion() {
        put(i, n);
    }
    for &b in &d.bfs {
        put(b, 1);
    }
    for &(r, n) in &d.runes {
        put(r, n);
    }
    if side {
        for &(i, n) in &d.side {
            put(i, n);
        }
    }
    v
}

/// What the deck is short of. Runes count as owned when the collection has no runes in it.
pub fn missing(d: &Deck, owned: &Owned, side: bool) -> Vec<Need> {
    let runes_logged = has_runes(owned);
    let mut v: Vec<Need> = needs(d, side)
        .into_iter()
        .filter(|&(i, _)| runes_logged || !catalog().get(i).is_rune())
        .map(|(card, need)| Need { card, need, have: owned.get(&card).copied().unwrap_or(0) })
        .filter(|n| n.short() > 0)
        .collect();
    v.sort_by_key(|n| (kind_order(catalog().get(n.card)), catalog().get(n.card).full.clone()));
    v
}
fn kind_order(c: &CardData) -> u8 {
    if c.is_legend() {
        0
    } else if c.is_unit() {
        1
    } else if c.ctype == "Spell" {
        2
    } else if c.ctype == "Gear" {
        3
    } else if c.is_battlefield() {
        4
    } else {
        5
    }
}

/// A shopping list: "2 Jinx, Loose Cannon" per line.
pub fn shopping_list(m: &[Need]) -> String {
    m.iter().map(|n| format!("{} {}", n.short(), catalog().get(n.card).full)).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn idx(n: &str) -> usize {
        catalog().by_name(n).unwrap()
    }
    #[test]
    fn reads_the_usual_list_shapes() {
        let code = |n: &str| catalog().get(idx(n)).key.clone();
        let t = format!("## Binder: All My Cards\n3 Jinx, Loose Cannon\n2x Gust\nx1 Stupefy\nStupefy x2\nPlundering Poro ({}) x2\n[{}] Gust ×1\nJinx - Loose Cannon (Foil)\nFurious Rune 1\nTotal: 12\nNot A Real Card x2\n", code("Plundering Poro"), code("Gust"));
        let p = parse(&t).unwrap();
        assert_eq!(p.owned.get(&idx("Jinx, Loose Cannon")), Some(&4), "{p:?}");
        assert_eq!(p.owned.get(&idx("Plundering Poro")), Some(&2));
        assert_eq!(p.owned.get(&idx("Gust")), Some(&3));
        assert_eq!(p.owned.get(&idx("Stupefy")), Some(&3));
        assert_eq!(p.unknown_n, 2, "{:?}", p.unknown); // the made-up card and the made-up rune
        assert!(!p.table);
    }
    #[test]
    fn reads_codes_tts_and_tables() {
        let p = parse("OGN-214-1 OGN-214-1 OGN-214-1\nOGN-030a 2\n").unwrap();
        let a = catalog().by_code("OGN-214").unwrap();
        let b = catalog().by_code("OGN-030").unwrap();
        assert_eq!((p.owned[&a], p.owned[&b]), (3, 2));
        let csv = "Name,Set,Number,Quantity,Foil\n\"Jinx, Loose Cannon\",OGN,,2,No\n,OGN,30,1,Yes\nGust,,,4,No\n";
        let p = parse(csv).unwrap();
        assert!(p.table);
        assert_eq!(p.owned[&idx("Jinx, Loose Cannon")], 2);
        assert_eq!(p.owned[&b], 1);
        assert_eq!(p.owned[&idx("Gust")], 4);
        let tsv = "All My Cards\nCard Name\tQty\nGust\t3\nStupefy\t1\n";
        let p = parse(tsv).unwrap();
        assert_eq!((p.owned[&idx("Gust")], p.owned[&idx("Stupefy")]), (3, 1));
        assert!(parse("").is_err() && parse("hello\nworld").is_err());
        // tokens are counted and left out, not reported as unknown
        let p = parse("x3 - OGN-271 / Recruit\n2 Sprite\nx1 - SFD-T03 / Gold\n2 Gust\n").unwrap();
        assert_eq!((p.tokens, p.unknown_n, p.cards(), p.lines), (6, 0, 2, 4));
        assert!(parse("2 Sprite\n").unwrap_err().contains("token"));
    }
    #[test]
    fn missing_counts_what_the_deck_needs_beyond_what_you_own() {
        let d = Deck::from_list(&crate::cards::DeckId::Jinx.list());
        let none = missing(&d, &Owned::new(), false);
        let total: u32 = none.iter().map(|n| n.short()).sum();
        // no runes logged: runes count as owned, so 1 legend + 40 main + 3 battlefields
        assert_eq!(total, 44, "{none:?}");
        let mut o: Owned = needs(&d, false).into_iter().collect();
        assert!(missing(&d, &o, false).is_empty());
        let c = d.main[0].0;
        *o.get_mut(&c).unwrap() -= 1;
        let m = missing(&d, &o, false);
        assert_eq!(m.len(), 1);
        assert_eq!((m[0].card, m[0].short()), (c, 1));
        assert!(shopping_list(&m).starts_with("1 "));
    }
}
