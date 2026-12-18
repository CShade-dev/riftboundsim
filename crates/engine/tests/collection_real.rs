//! A real Runes "All My Cards" export (Dec 2026): "x4 - OGN-001 / Blazing Scorcher", foils
//! marked "F", alt arts "OGN-162a", overnumbered "OGN-302*", a few names misspelled.
use rb_engine::catalog::catalog;
use rb_engine::collection::parse;

const RUNES: &str = include_str!("data/runes_export.txt");

#[test]
fn a_real_runes_export_reads_every_line() {
    let p = parse(RUNES).unwrap();
    assert_eq!((p.lines, p.unknown_n, p.table), (447, 0, false), "{:?}", p.unknown);
    assert_eq!((p.cards(), p.kinds()), (963, 445));
    assert!(!p.has_runes(), "Runes doesn't list basic runes, so decks aren't charged for them");
    let own = |n: &str| p.owned.get(&catalog().by_name(n).unwrap()).copied();
    // the code decides, even where the export's name is misspelled ("Skystirke", "Couragious")
    assert_eq!(own("Skystrike Squadron"), Some(1));
    assert_eq!(own("K'Sante, Courageous"), Some(1));
    assert_eq!(own("Hold 'Em"), Some(4));
    // a printing and its alt art or overnumbered version are one card
    assert_eq!(own("Leona, Determined"), Some(2));
    assert_eq!(own("Darius, Hand of Noxus"), Some(2));
    assert_eq!(own("Miss Fortune, Captain"), Some(1));
    assert_eq!(own("Teemo, Strategist"), Some(3));
    assert_eq!(own("Ravenbloom Student"), Some(8));
}

/// Every card, in every list shape the reader takes, comes back as itself with its count.
#[test]
fn every_card_round_trips_in_every_shape() {
    let cat = catalog();
    let mut bad = vec![];
    for (i, c) in cat.deckable() {
        if c.is_token() {
            continue;
        }
        let shapes = [
            format!("3 {}", c.full),
            format!("3x {}", c.full),
            format!("{} x3", c.full),
            format!("{} ×3", c.full),
            format!("x3 - {} / {}", c.key, c.full),
            format!("x3 - {} F / {}", c.key, c.full),
            format!("3 {} ({})", c.full, c.key),
            format!("{} (Foil) x3", c.full),
            format!("3 {}", c.full.to_lowercase()),
            format!("{}\t3", c.full),
        ];
        for t in shapes.iter() {
            let text = if t.contains('\t') { format!("Name\tQuantity\n{t}") } else { t.clone() };
            match parse(&text) {
                Ok(p) if p.owned.len() == 1 && p.owned.get(&i) == Some(&3) => {}
                other => bad.push(format!(
                    "{t:?} → {:?}",
                    other.map(|p| p.owned.iter().map(|(k, v)| format!("{}×{v}", cat.get(*k).full)).collect::<Vec<_>>())
                )),
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} failures, e.g.:\n{}",
        bad.len(),
        bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n")
    );
}
