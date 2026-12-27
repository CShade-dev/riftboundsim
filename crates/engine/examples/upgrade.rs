//! The upgrade advisor without the UI: which cards to get.
//! `cargo run --release --example upgrade -- export.txt --deck "Volibear" --budget 5 --secs 300 --final 10`
//! `cargo run --release --example upgrade -- export.txt --collection --budget 10 --secs 300`
//! `--deck` takes a deck file, or part of a bundled meta or top list's name; `--threads n`.

// the app's allocator (see crates/desktop/src/lib.rs): about twice as fast for AI games
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use rb_engine::ai::Level;
use rb_engine::catalog::catalog;
use rb_engine::upgrade::{self, Ask, Settings, Shared};
use rb_engine::{collection, decks, meta, top};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let val = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    let num = |k: &str, d: u32| val(k).and_then(|v| v.parse().ok()).unwrap_or(d);
    let owned = collection::parse(&std::fs::read_to_string(&a[0]).expect("read export")).expect("parse").owned;
    let ask = match val("--deck") {
        None => Ask::Collection,
        Some(d) if std::path::Path::new(&d).exists() => {
            Ask::Deck(d.clone(), Box::new(decks::import(&std::fs::read_to_string(&d).unwrap()).expect("deck").deck))
        }
        Some(d) => {
            let q = d.to_lowercase();
            let (n, x) = meta::entries()
                .iter()
                .map(|e| (format!("Meta: {}", e.legend), e.deck()))
                .chain(top::entries().iter().map(|e| (format!("Top: {}", e.short()), e.deck())))
                .find(|x| x.0.to_lowercase().contains(&q))
                .expect("a deck by that name");
            Ask::Deck(n, Box::new(x))
        }
    };
    let st = Settings {
        budget: num("--budget", 5),
        secs: num("--secs", 120),
        final_games: num("--final", 5),
        final_level: Level::Hard,
        threads: num("--threads", 2) as usize,
        seed: num("--seed", 1) as u64,
    };
    let cat = catalog();
    let name = |i: usize| cat.get(i).full.clone();
    let sh = Shared::default();
    let t = std::time::Instant::now();
    upgrade::run(ask, &owned, st, &sh);
    let r = match sh.result.lock().unwrap().take().unwrap() {
        Err(e) => return println!("{e}"),
        Ok(r) => r,
    };
    println!("{} — {} cards tried, {:.0} s", r.name, r.tested, t.elapsed().as_secs_f32());
    for (l, _, n) in &r.decks {
        println!("  looked at {l} ({n} short)");
    }
    for p in &r.picks {
        let g = p.gain.map_or("needed".into(), |(g, e)| format!("{:+.1}% ±{:.1}", g * 100.0, e * 100.0));
        let out: Vec<String> = p.out.iter().map(|x| format!("{} {}", x.1, name(x.0))).collect();
        let helps: Vec<String> = p.helps.iter().map(|&l| name(l)).collect();
        println!("  get {} {:<32} {g}  out: {}  helps: {}", p.copies, name(p.card), out.join(", "), helps.join("; "));
    }
    for n in &r.notes {
        println!("  note: {n}");
    }
    if let Some((a, b, e)) = &r.test {
        println!(
            "Hard, same {} games: {:.1}% before, {:.1}% after ({:+.1} ±{:.1})",
            a.games,
            a.rate() * 100.0,
            b.rate() * 100.0,
            (b.rate() - a.rate()) * 100.0,
            e * 100.0
        );
    }
}
