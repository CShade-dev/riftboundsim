//! Piltover Archive deck codes, ported from `@piltoverarchive/riftbound-deck-codes` 1.5.0
//! (Apache-2.0; itself adapted from Riot's LoRDeckCodes). Format 1, versions 1-6:
//! LEB128 varints, grouped by copy count then set/variant, base32 without padding.
//!
//! Card codes look like `OGN-007`, `OGN-007a`, `OGN-302*`, `VEN-R01`, `VEN-SP1`.

use std::cmp::Ordering;

const FORMAT: u8 = 1;
const MAX_VERSION: u8 = 6;
const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const SETS: [&str; 7] = ["OGN", "OGS", "ARC", "SFD", "UNL", "VEN", "RAD"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeckCode {
    /// Everything in the deck except additional legends: starting legend, units, spells,
    /// gear, battlefields and runes, with copy counts.
    pub main: Vec<(String, u32)>,
    pub side: Vec<(String, u32)>,
    pub champion: Option<String>,
    /// Legends the deck brings alongside its starting legend (v6). `None` for v1-v5 codes.
    pub legends: Option<Vec<String>>,
}

fn variant_id(v: &str) -> Option<u8> {
    match v {
        "" => Some(0),
        "a" => Some(1),
        "s" | "*" => Some(2),
        "b" => Some(3),
        _ => None,
    }
}
fn variant_str(id: u8) -> Result<&'static str, String> {
    match id {
        0 => Ok(""),
        1 => Ok("a"),
        2 => Ok("*"),
        3 => Ok("b"),
        _ => Err(format!("Unknown variant code: {id}")),
    }
}

struct Parsed {
    set: u8,
    number: String,
    variant: u8,
}

fn parse(code: &str) -> Result<Parsed, String> {
    let (set, rest) = code.split_once('-').ok_or_else(|| format!("Invalid card code: {code}"))?;
    let set_id = SETS.iter().position(|s| *s == set).ok_or_else(|| format!("Unknown set: {set}"))? as u8;
    let (pre, tail) = if let Some(t) = rest.strip_prefix("SP") {
        ("SP", t)
    } else if let Some(t) = rest.strip_prefix('R') {
        ("R", t)
    } else {
        ("", rest)
    };
    let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
    let var = &tail[digits.len()..];
    if digits.is_empty() || var.len() > 1 {
        return Err(format!("Invalid card code: {code}"));
    }
    let variant = variant_id(var).ok_or_else(|| format!("Unknown variant: '{var}'"))?;
    Ok(Parsed { set: set_id, number: format!("{pre}{digits}"), variant })
}

fn varint(mut v: u64, out: &mut Vec<u8>) {
    if v == 0 {
        out.push(0);
        return;
    }
    while v != 0 {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            b |= 0x80;
        }
        out.push(b);
    }
}

/// Natural order on card numbers (digit runs compared numerically), like JS `localeCompare(.., {numeric:true})`.
fn natural(a: &str, b: &str) -> Ordering {
    fn runs(s: &str) -> Vec<(bool, String)> {
        let mut v: Vec<(bool, String)> = vec![];
        for c in s.chars() {
            let d = c.is_ascii_digit();
            match v.last_mut() {
                Some((k, r)) if *k == d => r.push(c),
                _ => v.push((d, c.to_string())),
            }
        }
        v
    }
    let (ra, rb) = (runs(a), runs(b));
    for (x, y) in ra.iter().zip(rb.iter()) {
        let o = match (x.0, y.0) {
            (true, true) => x.1.parse::<u64>().unwrap_or(0).cmp(&y.1.parse::<u64>().unwrap_or(0)),
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            _ => x.1.to_lowercase().cmp(&y.1.to_lowercase()),
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    ra.len().cmp(&rb.len())
}

fn groups(cards: &[&(String, u32)]) -> Result<Vec<(u8, u8, Vec<String>)>, String> {
    let mut g: Vec<(u8, u8, Vec<String>)> = vec![];
    for (code, _) in cards {
        let p = parse(code)?;
        match g.iter_mut().find(|x| x.0 == p.set && x.1 == p.variant) {
            Some(x) => x.2.push(p.number),
            None => g.push((p.set, p.variant, vec![p.number])),
        }
    }
    g.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    for x in g.iter_mut() {
        x.2.sort_by(|a, b| natural(a, b));
    }
    Ok(g)
}

fn number(n: &str, flagged: bool, v4: bool, out: &mut Vec<u8>) {
    let (flag, digits) = if let Some(d) = n.strip_prefix("SP") {
        (2u8, d)
    } else if let Some(d) = n.strip_prefix('R') {
        (1, d)
    } else {
        (0, n)
    };
    let val: u64 = digits.parse().unwrap_or(0);
    if flagged || v4 {
        out.push(flag);
    }
    varint(val, out);
}

fn section_fixed(deck: &[(String, u32)], max: u32, version: u8, out: &mut Vec<u8>) -> Result<(), String> {
    for count in (1..=max).rev() {
        let cards: Vec<&(String, u32)> = deck.iter().filter(|c| c.1 == count).collect();
        let gs = groups(&cards)?;
        varint(gs.len() as u64, out);
        for (set, var, nums) in gs {
            varint(nums.len() as u64, out);
            out.push(set);
            out.push(var);
            for n in nums {
                if version >= 4 {
                    number(&n, true, true, out)
                } else {
                    varint(n.parse().unwrap_or(0), out)
                }
            }
        }
    }
    Ok(())
}

fn section_sparse(deck: &[(String, u32)], flagged: bool, out: &mut Vec<u8>) -> Result<(), String> {
    let mut counts: Vec<u32> = deck.iter().map(|c| c.1).filter(|&c| c >= 1).collect();
    counts.sort_unstable_by(|a, b| b.cmp(a));
    counts.dedup();
    varint(counts.len() as u64, out);
    for count in counts {
        varint(count as u64, out);
        let cards: Vec<&(String, u32)> = deck.iter().filter(|c| c.1 == count).collect();
        let gs = groups(&cards)?;
        varint(gs.len() as u64, out);
        for (set, var, nums) in gs {
            varint(nums.len() as u64, out);
            out.push(set);
            out.push(var);
            for n in nums {
                number(&n, flagged, false, out)
            }
        }
    }
    Ok(())
}

fn card_ref(code: &str, flagged: bool, out: &mut Vec<u8>) -> Result<(), String> {
    let p = parse(code)?;
    out.push(p.set);
    out.push(p.variant);
    number(&p.number, flagged, false, out);
    Ok(())
}

fn base32(bytes: &[u8]) -> String {
    let (mut s, mut buf, mut bits) = (String::new(), 0u32, 0u32);
    for &b in bytes {
        buf = (buf << 8) | b as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            s.push(ALPHABET[((buf >> bits) & 31) as usize] as char);
        }
        buf &= (1 << bits) - 1;
    }
    if bits > 0 {
        s.push(ALPHABET[((buf << (5 - bits)) & 31) as usize] as char);
    }
    s
}

fn unbase32(s: &str) -> Result<Vec<u8>, String> {
    let (mut out, mut buf, mut bits) = (vec![], 0u32, 0u32);
    for c in s.chars() {
        let v = ALPHABET
            .iter()
            .position(|&a| a as char == c.to_ascii_uppercase())
            .ok_or_else(|| format!("Invalid character in deck code: '{c}'"))? as u32;
        buf = (buf << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
        buf &= (1 << bits) - 1;
    }
    Ok(out)
}

/// Encode a deck. Picks the lowest version that can carry it, as the reference library does.
pub fn encode(d: &DeckCode) -> Result<String, String> {
    for (c, n) in d.main.iter().chain(d.side.iter()) {
        if *n < 1 {
            return Err(format!("Invalid card count for {c}: {n}"));
        }
    }
    let extra = d.legends.clone().unwrap_or_default();
    let all_codes = || {
        d.main
            .iter()
            .chain(d.side.iter())
            .map(|c| c.0.as_str())
            .chain(d.champion.iter().map(|s| s.as_str()))
            .chain(extra.iter().map(|s| s.as_str()))
    };
    let num_of = |c: &str| c.split_once('-').map(|x| x.1.to_string()).unwrap_or_default();
    let has_rune = all_codes().any(|c| num_of(c).starts_with('R'));
    let has_sp = all_codes().any(|c| num_of(c).starts_with("SP"));
    let max_main = d.main.iter().map(|c| c.1).max().unwrap_or(0);
    let max_side = d.side.iter().map(|c| c.1).max().unwrap_or(0);
    let v5 = max_main > 12 || max_side > 3;
    let version: u8 = if !extra.is_empty() {
        6
    } else if v5 || has_sp {
        5
    } else if has_rune {
        4
    } else {
        3
    };
    let flagged = has_rune || has_sp;
    let mut b = vec![(FORMAT << 4) | version];
    if version >= 5 {
        b.push(flagged as u8);
        section_sparse(&d.main, flagged, &mut b)?;
        section_sparse(&d.side, flagged, &mut b)?;
    } else {
        section_fixed(&d.main, 12, version, &mut b)?;
        section_fixed(&d.side, 3, version, &mut b)?;
    }
    match &d.champion {
        Some(c) => {
            b.push(1);
            card_ref(c, flagged, &mut b)?;
        }
        None => b.push(0),
    }
    if version >= 6 {
        varint(extra.len() as u64, &mut b);
        for l in &extra {
            card_ref(l, flagged, &mut b)?;
        }
    }
    Ok(base32(&b))
}

struct Reader {
    b: Vec<u8>,
    i: usize,
}
impl Reader {
    fn byte(&mut self) -> Result<u8, String> {
        let v = *self.b.get(self.i).ok_or("Deck code ended early")?;
        self.i += 1;
        Ok(v)
    }
    fn varint(&mut self) -> Result<u64, String> {
        let (mut r, mut shift) = (0u64, 0u32);
        loop {
            let c = self.byte()?;
            if shift > 63 {
                return Err("Bad varint".into());
            }
            r |= ((c & 0x7f) as u64) << shift;
            if c & 0x80 == 0 {
                return Ok(r);
            }
            shift += 7;
        }
    }
    fn set(&mut self) -> Result<&'static str, String> {
        let s = self.byte()?;
        SETS.get(s as usize).copied().ok_or_else(|| format!("Unknown set code: {s}"))
    }
    fn number(&mut self, flagged: bool) -> Result<String, String> {
        if !flagged {
            return Ok(format!("{:03}", self.varint()?));
        }
        let flag = self.byte()?;
        let n = self.varint()?;
        match flag {
            0 => Ok(format!("{n:03}")),
            1 => Ok(format!("R{n:02}")),
            2 => Ok(format!("SP{n}")),
            f => Err(format!("Unknown number-prefix flag: {f}")),
        }
    }
    fn group(&mut self, count: u32, flagged: bool, out: &mut Vec<(String, u32)>) -> Result<(), String> {
        let n = self.varint()?;
        let set = self.set()?;
        let var = variant_str(self.byte()?)?;
        for _ in 0..n {
            let num = self.number(flagged)?;
            out.push((format!("{set}-{num}{var}"), count));
        }
        Ok(())
    }
    fn card_ref(&mut self, flagged: bool) -> Result<String, String> {
        let set = self.set()?;
        let var = variant_str(self.byte()?)?;
        let num = self.number(flagged)?;
        Ok(format!("{set}-{num}{var}"))
    }
}

pub fn decode(code: &str) -> Result<DeckCode, String> {
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    let mut r = Reader { b: unbase32(&code)?, i: 0 };
    let fv = r.byte()?;
    let (format, version) = (fv >> 4, fv & 0x0f);
    if format != FORMAT {
        return Err(format!("Unsupported format: {format}"));
    }
    if version > MAX_VERSION || version == 0 {
        return Err(format!("Unsupported version: {version}"));
    }
    let flagged = if version >= 5 {
        match r.byte()? {
            0 => false,
            1 => true,
            f => return Err(format!("Unsupported deck prefix flag: {f}")),
        }
    } else {
        version >= 4
    };
    let mut d = DeckCode::default();
    if version >= 5 {
        for side in [false, true] {
            let out = if side { &mut d.side } else { &mut d.main };
            let counts = r.varint()?;
            for _ in 0..counts {
                let count = r.varint()? as u32;
                let gs = r.varint()?;
                for _ in 0..gs {
                    r.group(count, flagged, out)?;
                }
            }
        }
    } else {
        for count in (1..=12).rev() {
            let gs = r.varint()?;
            for _ in 0..gs {
                r.group(count, flagged, &mut d.main)?;
            }
        }
        if version >= 2 {
            for count in (1..=3).rev() {
                let gs = r.varint()?;
                for _ in 0..gs {
                    r.group(count, flagged, &mut d.side)?;
                }
            }
        }
    }
    if version >= 3 && r.byte()? == 1 {
        d.champion = Some(r.card_ref(flagged)?);
    }
    if version >= 6 {
        let n = r.varint()?;
        let mut v = vec![];
        for _ in 0..n {
            v.push(r.card_ref(flagged)?);
        }
        d.legends = Some(v);
    }
    Ok(d)
}

/// Does this look like a deck code rather than a list?
pub fn looks_like_code(s: &str) -> bool {
    let t = s.trim();
    t.len() >= 16
        && !t.contains(char::is_whitespace)
        && t.chars().all(|c| ALPHABET.contains(&(c.to_ascii_uppercase() as u8)))
        && decode(t).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The example code from the library README (a Kai'Sa deck with sideboard).
    const README: &str =
        "CIAAAAAAAAAQCAAAA4AACAIAABMQAAILAAAAICIMDMOVOX3AM5UHIAIDAAACO6XYAEAQKAAABX3QDGACUABKIAQAAEBQAAAWDBOQCAQAABMHE";

    #[test]
    fn readme_example_decodes_and_round_trips() {
        let d = decode(README).unwrap();
        let main: u32 = d.main.iter().map(|c| c.1).sum();
        let side: u32 = d.side.iter().map(|c| c.1).sum();
        assert!(main >= 50, "main {main}: {:?}", d.main);
        assert!(side > 0, "sideboard expected");
        assert_eq!(unbase32(README).unwrap()[0], 0x12, "README example is a v2 code (no champion trailer)");
        assert!(d.champion.is_none());
        assert_eq!(decode(&encode(&d).unwrap()).unwrap().main.len(), d.main.len());
    }

    #[test]
    fn versions_round_trip() {
        let base = DeckCode {
            main: vec![
                ("OGN-251".into(), 1),
                ("OGN-030".into(), 3),
                ("OGN-007".into(), 6),
                ("OGN-166a".into(), 6),
                ("OGN-289".into(), 1),
            ],
            side: vec![("OGN-169".into(), 2)],
            champion: Some("OGN-030".into()),
            legends: None,
        };
        let c = encode(&base).unwrap();
        assert_eq!(c.as_bytes()[0], b'C'); // 0x13 -> v3
        let mut back = decode(&c).unwrap();
        back.main.sort();
        let mut want = base.clone();
        want.main.sort();
        assert_eq!(back, want);
        // runes -> v4
        let mut r = base.clone();
        r.main.push(("VEN-R01".into(), 2));
        let c4 = encode(&r).unwrap();
        let back = decode(&c4).unwrap();
        assert!(back.main.contains(&("VEN-R01".into(), 2)));
        // special + signed -> v5
        let mut s = base.clone();
        s.main.push(("VEN-SP1".into(), 1));
        s.main.push(("OGN-302*".into(), 1));
        let back = decode(&encode(&s).unwrap()).unwrap();
        assert!(back.main.contains(&("VEN-SP1".into(), 1)) && back.main.contains(&("OGN-302*".into(), 1)));
        // high copy count -> v5 unflagged
        let mut h = base.clone();
        h.main.push(("UNL-100".into(), 20));
        assert!(decode(&encode(&h).unwrap()).unwrap().main.contains(&("UNL-100".into(), 20)));
        // additional legends -> v6
        let mut l = base.clone();
        l.legends = Some(vec!["OGN-265".into(), "OGN-253".into(), "SFD-201".into()]);
        assert_eq!(decode(&encode(&l).unwrap()).unwrap().legends, l.legends);
    }

    #[test]
    fn natural_order() {
        assert_eq!(natural("009", "010"), Ordering::Less);
        assert_eq!(natural("SP2", "SP10"), Ordering::Less);
        assert!(looks_like_code(README));
        assert!(!looks_like_code("3 Gust"));
    }
}
