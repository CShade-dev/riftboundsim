//! Read a collection export the way the app does and report what came out: totals, lines it
//! couldn't match, lines whose name disagrees with the card its code points to, and what each
//! meta deck (and any deck files given) is missing.
//! `cargo run --release --example collread -- export.txt [deck.txt ...]`
use rb_engine::catalog::{catalog, norm_name};
use rb_engine::collection::{missing, parse};
use rb_engine::*;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let text = std::fs::read_to_string(&a[0]).expect("read export");
    let p = match parse(&text) {
        Ok(p) => p,
        Err(e) => {
            println!("ERROR: {e}");
            return;
        }
    };
    let lines = text.lines().filter(|l| !l.trim().is_empty()).count();
    println!(
        "{} lines · read {} · {} cards · {} different · unknown {} · table {} · runes {}",
        lines,
        p.lines,
        p.cards(),
        p.kinds(),
        p.unknown_n,
        p.table,
        p.has_runes()
    );
    for u in &p.unknown {
        println!("  unknown: {u}");
    }
    // name vs code: "x4 - OGN-001 / Blazing Scorcher"
    let cat = catalog();
    let mut mism = 0;
    for l in text.lines() {
        let Some((left, name)) = l.split_once(" / ") else { continue };
        let code = left.split_whitespace().find(|t| t.contains('-') && t.len() > 4).unwrap_or("");
        match cat.by_code(code.trim_end_matches('*')) {
            Some(i) => {
                let c = cat.get(i);
                if norm_name(&c.full) != norm_name(name.trim()) {
                    mism += 1;
                    println!("  name differs: {l}  →  {} ({})", c.full, c.key);
                }
            }
            None => println!("  code not found: {l}"),
        }
    }
    println!("{mism} lines where the export's name and the card's name differ");
    let mut decks: Vec<(String, decks::Deck)> =
        meta::entries().iter().map(|e| (format!("Meta #{} {}", e.rank, e.legend), e.deck())).collect();
    for f in &a[1..] {
        let t = std::fs::read_to_string(f).unwrap();
        decks.push((f.clone(), decks::import(&t).unwrap().deck));
    }
    for (n, d) in &decks {
        let m = missing(d, &p.owned, false);
        let ms = missing(d, &p.owned, true);
        let k: u32 = m.iter().map(|x| x.short()).sum();
        let ks: u32 = ms.iter().map(|x| x.short()).sum();
        let list: Vec<String> = m.iter().take(8).map(|x| format!("{}×{}", x.short(), cat.get(x.card).full)).collect();
        println!("{n:<40} missing {k:>2} (+{} side)  {}", ks - k, list.join(", "));
    }
}
