//! Theorycraft from the command line: `cargo run --release --example theory -- "Jinx, Loose Cannon" [Card:copies ...] [--tune secs] [--final games]`
//! More: `--list deck.txt` starts from exactly that list (not locked: tuning can change any of it but
//! the core and the Chosen Champion); `--threads n`; `--tune-games n` (per meta deck per comparison); `--out file` writes the result;
//! `--level easy|normal|hard` (default hard, as in the app); `--owned export.txt` only uses cards in that collection;
//! `--no-screen` plays every swap out at the run's level (no Normal screen first).

// the app's allocator (see crates/desktop/src/lib.rs): about twice as fast for AI games
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use rb_engine::catalog::catalog;
use rb_engine::theory::{self, Settings, Shared};
use std::sync::Arc;
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cat = catalog();
    let legend = cat.by_name(args.first().expect("legend name")).expect("unknown legend");
    let mut st = Settings::default();
    let mut core = vec![];
    let extra: Vec<(String, rb_engine::decks::Deck)> = vec![];
    let mut start: Option<(String, rb_engine::decks::Deck)> = None;
    let mut out: Option<String> = None;
    let mut owned: Option<rb_engine::collection::Owned> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--tune" => {
                st.tune_secs = args[i + 1].parse().unwrap();
                i += 1;
            }
            "--final" => {
                st.final_games = args[i + 1].parse().unwrap();
                i += 1;
            }
            "--seed" => {
                st.seed = args[i + 1].parse().unwrap();
                i += 1;
            }
            "--threads" => {
                st.threads = args[i + 1].parse().unwrap();
                i += 1;
            }
            "--no-screen" => st.screen = false,
            "--tune-games" => {
                st.tune_games = args[i + 1].parse().unwrap();
                i += 1;
            }
            "--level" => {
                st.level = rb_engine::ai::Level::ALL
                    .into_iter()
                    .find(|l| l.name().eq_ignore_ascii_case(&args[i + 1]))
                    .expect("easy, normal or hard");
                i += 1;
            }
            "--out" => {
                out = Some(args[i + 1].clone());
                i += 1;
            }
            "--owned" => {
                owned = Some(
                    rb_engine::collection::parse(&std::fs::read_to_string(&args[i + 1]).expect("collection export"))
                        .expect("collection")
                        .owned,
                );
                i += 1;
            }
            "--list" => {
                let f = &args[i + 1];
                let d = rb_engine::decks::import(&std::fs::read_to_string(f).expect("list file")).expect("list").deck;
                start = Some((format!("your list ({f})"), d));
                i += 1;
            }
            a => {
                let (n, k) = a.rsplit_once(':').unwrap_or((a, "3"));
                core.push((cat.by_name(n).unwrap_or_else(|| panic!("unknown card {n}")), k.parse().unwrap()));
            }
        }
        i += 1;
    }
    let sh = Arc::new(Shared::default());
    let t = std::time::Instant::now();
    let s2 = sh.clone();
    let h = std::thread::spawn(move || theory::run_from(legend, core, extra, start, st, owned, &s2));
    let mut last = String::new();
    while !h.is_finished() {
        let p = sh.progress.lock().unwrap().clone();
        let l = format!("{:>3.0}% {} (tried {}, kept {})", p.frac * 100.0, p.phase, p.tried, p.kept.len());
        if l != last {
            eprintln!("{l}");
            last = l;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    let r = sh.result.lock().unwrap().clone().unwrap();
    match r {
        Err(e) => println!("error: {e}"),
        Ok(r) => {
            println!(
                "{} — from {} — {:.1}s, {} games, {} AI on both sides",
                cat.get(r.legend).full,
                r.template,
                t.elapsed().as_secs_f32(),
                sh.games.load(std::sync::atomic::Ordering::Relaxed),
                r.level.name()
            );
            for n in &r.notes {
                println!("  note: {n}");
            }
            println!(
                "overall {:.1}% ±{:.1} (starting list {:.1}%), tuned: {}, swaps tried {}",
                r.overall.rate() * 100.0,
                r.overall.margin() * 100.0,
                r.start_overall.rate() * 100.0,
                r.tuned,
                r.tried
            );
            for (k, (name, _)) in r.opps.iter().enumerate() {
                println!("  {:<28} {:>5.1}% ({} games)", name, r.matchups[k].rate() * 100.0, r.matchups[k].games);
            }
            for (c, d) in &r.changes {
                println!("  {:+} {}", d, cat.get(*c).full);
            }
            println!("{}", r.deck.to_text());
            if let Some(f) = &out {
                std::fs::write(f, r.deck.to_text()).expect("write");
            }
        }
    }
}
