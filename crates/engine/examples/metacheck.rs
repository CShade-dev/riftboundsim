//! Check the bundled meta decks: `cargo run --example metacheck` (LIST=1 prints each main deck).
//! `cargo run --example metacheck -- file.txt ...` checks deck files/codes instead (for vetting new lists).
use rb_engine::catalog::catalog;
use rb_engine::{decks, meta};
fn main() {
    let cat = catalog();
    let files: Vec<String> = std::env::args().skip(1).collect();
    let items: Vec<(String, String)> = if files.is_empty() {
        meta::entries().iter().map(|m| (format!("#{:02} T{} {}", m.rank, m.tier, m.kind), m.code.clone())).collect()
    } else {
        files.iter().map(|f| (f.clone(), std::fs::read_to_string(f).expect("read"))).collect()
    };
    let mut bad = 0;
    for (label, text) in items {
        let im = match decks::import(&text) {
            Ok(im) => im,
            Err(e) => {
                println!("{label}: DECODE FAIL {e}");
                bad += 1;
                continue;
            }
        };
        let d = &im.deck;
        let errs: Vec<_> = d.validate().into_iter().filter(|i| i.error).collect();
        let bans = d.banned();
        if !errs.is_empty() || !bans.is_empty() || !im.problems.is_empty() {
            bad += 1;
        }
        println!(
            "{label} | {} | main {} runes {} bfs {} | unscripted {}{}",
            d.title(),
            d.main_count(),
            d.rune_count(),
            d.bfs.len(),
            d.unscripted().len(),
            if errs.is_empty() && bans.is_empty() && im.problems.is_empty() { "  OK" } else { "  FAIL" }
        );
        for p in &im.problems {
            println!("   PROBLEM {p}");
        }
        for i in errs {
            println!("   ERROR {}", i.msg);
        }
        for (i, since) in bans {
            println!("   BANNED {} (since {since})", cat.get(i).full);
        }
        if std::env::var("LIST").is_ok() {
            let s: Vec<String> = d.main.iter().map(|(i, n)| format!("{n}x {}", cat.get(*i).full)).collect();
            println!(
                "   champion {} | bfs {}",
                d.champion.map(|c| cat.get(c).full.clone()).unwrap_or_default(),
                d.bfs.iter().map(|b| cat.get(*b).full.clone()).collect::<Vec<_>>().join(", ")
            );
            println!("   {}", s.join(", "));
        }
    }
    println!("\n{bad} deck(s) with problems");
}
