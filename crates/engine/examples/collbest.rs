//! What's the best deck a collection can build? Three passes:
//! 1. every bundled meta and top list (and any deck files given): how many cards it's short;
//! 2. for every legend, the closest owned version (`theory::build_from` with the collection),
//!    starting from that legend's meta list, else its top list;
//! 3. with `--sim n`: those owned versions against the meta gauntlet, n games per meta deck.
//!
//! `cargo run --release --example collbest -- export.txt [deck.txt ...] [--sim n] [--level normal]
//!  [--threads 2] [--only "Rek'Sai,Kai'Sa"] [--out dir] [--min-kept n] [--baseline] [--decks a.txt,b.txt]`
//! `--baseline` sims the unmodified meta lists instead (what the real lists score in the same gauntlet);
//! `--decks` sims exactly those deck files instead of the owned builds.

// the app's allocator (see crates/desktop/src/lib.rs): about twice as fast for AI games
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use rb_engine::ai::Level;
use rb_engine::catalog::catalog;
use rb_engine::collection::{missing, parse, Owned};
use rb_engine::decks::Deck;
use rb_engine::theory::{self, Shared};
use rb_engine::*;
use std::collections::HashMap;

fn kept(a: &Deck, b: &Deck) -> u32 {
    let am: HashMap<usize, u32> = a.main_with_champion().into_iter().collect();
    b.main_with_champion().iter().map(|(c, n)| (*n).min(am.get(c).copied().unwrap_or(0))).sum()
}

fn short_of(d: &Deck, o: &Owned) -> (u32, u32, String) {
    let cat = catalog();
    let m = missing(d, o, false);
    let ms = missing(d, o, true);
    let k: u32 = m.iter().map(|x| x.short()).sum();
    let ks: u32 = ms.iter().map(|x| x.short()).sum();
    let list: Vec<String> = m.iter().map(|x| format!("{}×{}", x.short(), cat.get(x.card).full)).collect();
    (k, ks - k, list.join(", "))
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let cat = catalog();
    let text = std::fs::read_to_string(&a[0]).expect("read export");
    let p = parse(&text).expect("parse export");
    let mut files = vec![];
    let (mut baseline, mut deck_files, mut detail) = (false, None::<Vec<String>>, false);
    let (mut sim, mut level, mut threads, mut only, mut out, mut min_kept) =
        (0u32, Level::Normal, 2usize, None::<Vec<String>>, None::<String>, 0u32);
    let mut i = 1;
    while i < a.len() {
        match a[i].as_str() {
            "--sim" => {
                sim = a[i + 1].parse().unwrap();
                i += 1;
            }
            "--level" => {
                level = Level::ALL
                    .into_iter()
                    .find(|l| l.name().eq_ignore_ascii_case(&a[i + 1]))
                    .expect("easy, normal or hard");
                i += 1;
            }
            "--threads" => {
                threads = a[i + 1].parse().unwrap();
                i += 1;
            }
            "--only" => {
                only = Some(a[i + 1].split(',').map(|s| s.trim().to_lowercase()).collect());
                i += 1;
            }
            "--out" => {
                out = Some(a[i + 1].clone());
                i += 1;
            }
            "--baseline" => baseline = true,
            "--detail" => detail = true,
            "--decks" => {
                deck_files = Some(a[i + 1].split(',').map(|s| s.to_string()).collect());
                i += 1;
            }
            "--min-kept" => {
                min_kept = a[i + 1].parse().unwrap();
                i += 1;
            }
            f => files.push(f.to_string()),
        }
        i += 1;
    }
    println!("collection: {} cards, {} different", p.cards(), p.kinds());

    // ---- 1. the lists we know
    let mut lists: Vec<(String, Deck)> =
        meta::entries().iter().map(|e| (format!("Meta #{} {} ({})", e.rank, e.legend, e.kind), e.deck())).collect();
    lists.extend(top::entries().iter().map(|e| (format!("Top {} ({})", e.short(), e.kind), e.deck())));
    for f in &files {
        lists.push((f.clone(), decks::import(&std::fs::read_to_string(f).unwrap()).unwrap().deck));
    }
    let mut rows: Vec<(u32, u32, String, String)> = lists
        .iter()
        .map(|(n, d)| {
            let (k, s, l) = short_of(d, &p.owned);
            (k, s, n.clone(), l)
        })
        .collect();
    rows.sort_by(|x, y| x.0.cmp(&y.0).then(x.1.cmp(&y.1)));
    println!("\n== lists, fewest missing first (main deck incl. legend/champion/battlefields; +side)");
    for (k, s, n, l) in &rows {
        println!("{k:>2} (+{s:>2}) {n:<44} {l}");
    }

    // ---- 2. owned builds, one per legend
    let want =
        |legend: usize| only.as_ref().is_none_or(|v| v.iter().any(|w| cat.get(legend).full.to_lowercase().contains(w)));
    let mut built: Vec<(usize, String, Deck, u32, bool)> = vec![];
    println!("\n== owned builds");
    for legend in theory::legends() {
        if !want(legend) {
            continue;
        }
        let full = cat.get(legend).full.clone();
        let start = meta::entries()
            .iter()
            .find(|e| e.deck().legend == Some(legend))
            .map(|e| (format!("meta #{}", e.rank), e.deck()))
            .or_else(|| {
                top::entries().iter().find(|e| e.legend == full).map(|e| (format!("top {}", e.kind), e.deck()))
            });
        let own_legend = p.owned.get(&legend).copied().unwrap_or(0) > 0;
        match theory::build_from(legend, &[], &[], Some(&p.owned), start.as_ref()) {
            Err(e) => println!("{full:<40} — {e}"),
            Ok(b) => {
                let k = start.as_ref().map_or(0, |s| kept(&s.1, &b.deck));
                let (still, _, what) = short_of(&b.deck, &p.owned);
                println!(
                    "{full:<40} legend {} · from {:<12} · kept {k:>2}/40 of the list · still short {still} {}",
                    if own_legend { "owned" } else { "NOT OWNED" },
                    b.template,
                    if still > 0 { format!("({what})") } else { String::new() }
                );
                built.push((legend, b.template.clone(), b.deck, k, own_legend));
            }
        }
    }
    if let Some(dir) = &out {
        std::fs::create_dir_all(dir).unwrap();
        let file = |l: usize| cat.get(l).full.replace(['\'', ','], "").replace(' ', "_");
        for (l, _, d, _, _) in &built {
            std::fs::write(format!("{dir}/{}.txt", file(*l)), d.to_text()).unwrap();
        }
        std::fs::create_dir_all(format!("{dir}/src")).unwrap();
        for e in meta::entries() {
            let d = e.deck();
            std::fs::write(format!("{dir}/src/meta{}_{}.txt", e.rank, file(d.legend.unwrap())), d.to_text()).unwrap();
        }
        for e in top::entries() {
            let d = e.deck();
            std::fs::write(format!("{dir}/src/top_{}.txt", file(d.legend.unwrap())), d.to_text()).unwrap();
        }
    }
    if sim == 0 {
        return;
    }

    // ---- 3. against the meta
    let opps = theory::opponents();
    let lists: Vec<_> = opps.iter().map(|o| o.2.clone()).collect();
    let sh = Shared::default();
    let mut res = vec![];
    if baseline {
        built = meta::entries()
            .iter()
            .map(|e| {
                let d = e.deck();
                (d.legend.unwrap(), format!("meta #{}", e.rank), d, 40, true)
            })
            .filter(|b| want(b.0))
            .collect();
    }
    if let Some(fs) = &deck_files {
        built = fs
            .iter()
            .map(|f| {
                let d = decks::import(&std::fs::read_to_string(f).unwrap()).unwrap().deck;
                (d.legend.unwrap(), f.clone(), d, 40, true)
            })
            .collect();
    }
    for (l, lab, d, k, _own) in built.iter().filter(|b| b.4 && b.3 >= min_kept) {
        let name = format!("{} [{}]", cat.get(*l).name, lab);
        let me = match d.playable() {
            Ok(x) => x,
            Err(e) => {
                println!("{}: {e}", cat.get(*l).full);
                continue;
            }
        };
        let t = std::time::Instant::now();
        let r = theory::matchups(&me, &lists, sim, 7, threads, level, &|| false, &sh);
        let (w, g): (f32, u32) = r.iter().fold((0.0, 0), |acc, x| (acc.0 + x.wins, acc.1 + x.games));
        let rate = w / g.max(1) as f32;
        let worst: Vec<String> = {
            let mut v: Vec<(f32, &str)> = r.iter().zip(&opps).map(|(x, o)| (x.rate(), o.0.as_str())).collect();
            v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            v.iter().take(3).map(|(x, n)| format!("{n} {:.0}%", x * 100.0)).collect()
        };
        println!(
            "{:<40} {:>5.1}% over {g} games ({:.0}s) · kept {k} · worst: {}",
            name,
            rate * 100.0,
            t.elapsed().as_secs_f32(),
            worst.join(", ")
        );
        if detail {
            println!(
                "    {}",
                r.iter()
                    .zip(&opps)
                    .map(|(x, o)| format!("{} {:.0}%", o.0, x.rate() * 100.0))
                    .collect::<Vec<_>>()
                    .join(" · ")
            );
        }
        res.push((rate, name, g));
    }
    res.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    println!("\n== ranking ({} AI, {sim} per meta deck)", level.name());
    for (r, n, g) in &res {
        let se = (r * (1.0 - r) / *g as f32).sqrt() * 196.0;
        println!("{:>5.1}% ±{se:.1}  {n}", r * 100.0);
    }
}
