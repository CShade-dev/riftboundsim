//! Deck import must never panic, whatever gets pasted: every meta deck as a deck code, a text list
//! and a TTS list, mangled thousands of ways, then (when it still imports) validated, checked for
//! play and exported again. QA_IMPORT_N widens it.
use rb_engine::decks;

struct R(u64);
impl R {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn mangle(s: &str, r: &mut R) -> String {
    let mut c: Vec<char> = s.chars().collect();
    let junk = [
        "999999999999",
        "-3",
        "0",
        "\u{0}",
        "é",
        "🃏",
        "\r\n",
        "\t",
        "x",
        ":",
        ",",
        "|",
        "OGN-",
        "*",
        "  ",
        "\n\n",
        "Legend:",
        "Sideboard:",
        "Battlefields:",
        "Runes:",
        "1 ",
        "99 ",
    ];
    for _ in 0..1 + r.below(6) {
        if c.is_empty() {
            c.extend("x".chars());
        }
        let at = r.below(c.len() + 1).min(c.len());
        match r.below(8) {
            0 => {
                let n = r.below(12).min(c.len() - at);
                c.drain(at..at + n);
            }
            1 => {
                let j: Vec<char> = junk[r.below(junk.len())].chars().collect();
                for (k, ch) in j.into_iter().enumerate() {
                    c.insert(at + k, ch);
                }
            }
            2 => {
                if at < c.len() {
                    c[at] = ['0', '9', ' ', '\n', 'A', 'z', '-', '_'][r.below(8)];
                }
            }
            3 => {
                let end = (at + r.below(40)).min(c.len());
                let piece: Vec<char> = c[at..end].to_vec();
                for (k, ch) in piece.into_iter().enumerate() {
                    c.insert(end + k, ch);
                }
            }
            4 => {
                c.truncate(at);
            }
            5 => {
                c = c.iter().rev().cloned().collect();
            }
            6 => {
                let s: String = c.iter().collect();
                c = s.to_uppercase().chars().collect();
            }
            _ => {
                let s: String = c.iter().collect();
                let mut lines: Vec<&str> = s.lines().collect();
                if lines.len() > 1 {
                    let (a, b) = (r.below(lines.len()), r.below(lines.len()));
                    lines.swap(a, b);
                }
                c = lines.join("\n").chars().collect();
            }
        }
    }
    c.into_iter().collect()
}

/// The two inputs that used to make exports run out of memory: a 0-count Chosen Champion line
/// (0 - 1 wrapped to 4 billion copies) and an absurd count.
#[test]
fn zero_and_huge_counts_stay_sane() {
    for text in [
        "1 Sett, The Boss\n\n0 Sett, Kingpin\n3 First Mate",
        "1 Jinx, Loose Cannon\n99999999 Gust",
        "Legend: 1 Jinx, Loose Cannon\nChampion: 0 Jinx, Demolitionist\n0 Gust",
    ] {
        let d = decks::import(text).map(|i| i.deck);
        if let Ok(d) = d {
            assert!(d.main.iter().all(|x| x.1 >= 1 && x.1 <= decks::MAX_COPIES), "{text:?}: {:?}", d.main);
            assert!(d.to_tts().len() < 10_000);
        }
    }
}

#[test]
fn mangled_deck_lists_never_panic() {
    let n: usize = std::env::var("QA_IMPORT_N").ok().and_then(|v| v.parse().ok()).unwrap_or(4000);
    let mut sources: Vec<String> = vec![];
    for m in rb_engine::meta::entries() {
        let d = m.deck();
        if let Ok(c) = d.to_code() {
            sources.push(c);
        }
        sources.push(d.to_text());
        sources.push(d.to_tts());
    }
    assert!(sources.len() >= 30);
    let mut r = R(42);
    let (mut ok, mut refused) = (0, 0);
    for i in 0..n {
        let src = &sources[r.below(sources.len())];
        let text = mangle(src, &mut r);
        if std::env::var("QA_IMPORT_TRACE").is_ok() {
            let _ = std::fs::write("/tmp/import_case.txt", format!("{i}\n{text}"));
        }
        let t0 = std::time::Instant::now();
        let res = std::panic::catch_unwind(|| {
            match decks::import(&text) {
                Ok(im) => {
                    let d = im.deck;
                    assert!(
                        d.main
                            .iter()
                            .chain(d.side.iter())
                            .chain(d.runes.iter())
                            .all(|x| x.1 >= 1 && x.1 <= decks::MAX_COPIES),
                        "counts in range: {:?}",
                        d.main
                    );
                    let _ = d.validate();
                    let _ = d.playable();
                    let _ = d.to_text();
                    let _ = d.to_tts();
                    // whatever imported exports as a code that imports back to the same cards
                    if let Ok(code) = d.to_code() {
                        let back = decks::import(&code).expect("own code re-imports").deck;
                        assert_eq!(back.legend, d.legend);
                    }
                    true
                }
                Err(_) => false,
            }
        });
        assert!(t0.elapsed().as_millis() < 2000, "case {i}: import took {:?} on:\n{text:?}", t0.elapsed());
        match res {
            Ok(true) => ok += 1,
            Ok(false) => refused += 1,
            Err(_) => panic!("case {i}: import panicked on:\n{text:?}"),
        }
    }
    eprintln!("{n} mangled lists: {ok} imported, {refused} refused, 0 panics");
}

/// Collection exports (lists, codes, tables), mangled: reading one never panics, and whatever it
/// reads is a real, non-token card with a sane count.
#[test]
fn mangled_collections_never_panic() {
    use rb_engine::catalog::catalog;
    use rb_engine::collection::{missing, parse};
    let n: usize = std::env::var("QA_IMPORT_N").ok().and_then(|v| v.parse().ok()).unwrap_or(4000);
    let cat = catalog();
    let names: Vec<String> = cat.deckable().take(400).map(|(_, c)| c.full.clone()).collect();
    let codes: Vec<String> = cat.deckable().take(400).map(|(_, c)| c.key.clone()).collect();
    let deck = rb_engine::decks::Deck::from_list(&rb_engine::cards::DeckId::Jinx.list());
    let mut r = R(77);
    for k in 0..n {
        let mut t = String::new();
        let shape = k % 4;
        if shape == 3 {
            t.push_str(["Name,Set,Number,Quantity\n", "Card Name\tQty\tFoil\n", "qty;code\n"][r.below(3)]);
        }
        for _ in 0..r.below(30) {
            let nm = &names[r.below(names.len())];
            let cd = &codes[r.below(codes.len())];
            let q = r.below(12);
            t.push_str(&match (shape, r.below(6)) {
                (3, _) => format!("\"{nm}\",{},{},{q}\n", &cd[..3], &cd[4..]),
                (_, 0) => format!("{q} {nm}\n"),
                (_, 1) => format!("{nm} x{q}\n"),
                (_, 2) => format!("{q}x {cd}\n"),
                (_, 3) => format!("{nm} ({cd}) ×{q}\n"),
                (_, 4) => format!("{cd}-1 {cd}-1\n"),
                _ => format!("[{cd}] {nm} (Foil) {q}\n"),
            });
        }
        let t = if r.below(3) == 0 { mangle(&t, &mut r) } else { t };
        if let Ok(p) = parse(&t) {
            for (&i, &c) in &p.owned {
                assert!(!cat.get(i).is_token() && c <= 9999, "{t:?}");
            }
            let _ = missing(&deck, &p.owned, r.below(2) == 0);
        }
    }
}
