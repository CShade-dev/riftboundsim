//! Build a sideboard for one list against its weakest meta matchups.
//!
//! `cargo run --release --example sidesearch -- deck.txt --opps "LeBlanc,Sett" [--lock "Card"]... [--secs 240] [--k 5] [--threads 2] [--seed 1] [--out deck_with_side.txt]`
//! `--owned export.txt` only brings in cards from that collection (main deck + sideboard copies within what you own).
//! `--plans file` skips the search and uses saved plans, one matchup per line:
//! `Viktor | Hwei, Brooding Painter > Wages of Pain | Stupefy > Tail-Cloaked Matriarch` (out > in).
//!
//! For each matchup: swap one copy of an unlocked main-deck card for one copy of a card from the
//! legend's pool, judged on the same games against that deck, then confirmed on fresh games; up to
//! `k` copies swapped. The cards brought in across matchups become the sideboard (at most 10, copy
//! limits counting main deck and sideboard together). Each matchup's plan is then checked against the
//! plain main deck on new games, and plans that don't hold up are dropped.

// the app's allocator (see crates/desktop/src/lib.rs): about twice as fast for AI games
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use rb_engine::catalog::catalog;
use rb_engine::decks::Deck;
use rb_engine::theory::{self, Record, Shared};
use rb_engine::*;
use std::collections::HashMap;
use std::time::Instant;

fn cd(i: usize) -> &'static rb_engine::catalog::CardData {
    catalog().get(i)
}
fn rate(d: &Deck, opp: &DeckList, games: u32, seed: u64, threads: usize) -> Option<Record> {
    let l = d.playable().ok()?;
    Some(
        theory::matchups(
            &l,
            std::slice::from_ref(opp),
            games,
            seed,
            threads,
            rb_engine::ai::Level::Normal,
            &|| false,
            &Shared::default(),
        )[0],
    )
}
fn moved(d: &Deck, out: usize, inn: usize) -> Option<Deck> {
    let mut e = d.clone();
    let o = e.main.iter_mut().find(|x| x.0 == out && x.1 > 0)?;
    o.1 -= 1;
    e.main.retain(|x| x.1 > 0);
    match e.main.iter_mut().find(|x| x.0 == inn) {
        Some(x) => x.1 += 1,
        None => e.main.push((inn, 1)),
    }
    if e.validate().iter().any(|i| i.error) {
        return None;
    }
    Some(e)
}
struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cat = catalog();
    let deck = decks::import(&std::fs::read_to_string(&args[0]).expect("deck file")).expect("deck").deck;
    let legend = deck.legend.expect("legend");
    let (mut secs, mut k, mut threads, mut seed) = (240u64, 5usize, 2usize, 1u64);
    let (mut opp_names, mut locks, mut out): (Vec<String>, Vec<usize>, Option<String>) = (vec![], vec![], None);
    let mut plan_file: Option<String> = None;
    let mut owned: Option<rb_engine::collection::Owned> = None;
    let mut i = 1;
    while i < args.len() {
        let v = args.get(i + 1).cloned().unwrap_or_default();
        match args[i].as_str() {
            "--opps" => opp_names = v.split(',').map(|s| s.trim().to_string()).collect(),
            "--lock" => locks.push(cat.by_name(&v).unwrap_or_else(|| panic!("unknown card {v}"))),
            "--secs" => secs = v.parse().unwrap(),
            "--k" => k = v.parse().unwrap(),
            "--threads" => threads = v.parse().unwrap(),
            "--seed" => seed = v.parse().unwrap(),
            "--out" => out = Some(v),
            "--plans" => plan_file = Some(v),
            "--owned" => {
                owned = Some(
                    rb_engine::collection::parse(&std::fs::read_to_string(&v).expect("collection export"))
                        .expect("collection")
                        .owned,
                )
            }
            a => panic!("unknown argument {a}"),
        }
        i += 2;
    }
    let all = theory::opponents();
    let saved: Option<Vec<(String, Vec<(usize, usize)>)>> = plan_file.map(|f| {
        std::fs::read_to_string(&f)
            .expect("plans file")
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                let mut parts = l.split(" | ");
                let name = parts.next().unwrap().trim().to_string();
                let sw = parts
                    .map(|p| {
                        let (o, n) = p.split_once(" > ").expect("out > in");
                        (
                            cat.by_name(o.trim()).unwrap_or_else(|| panic!("{o}")),
                            cat.by_name(n.trim()).unwrap_or_else(|| panic!("{n}")),
                        )
                    })
                    .collect();
                (name, sw)
            })
            .collect()
    });
    if let Some(sv) = &saved {
        opp_names = sv.iter().map(|x| x.0.clone()).collect();
    }
    let targets: Vec<&(String, usize, DeckList)> = opp_names
        .iter()
        .map(|n| all.iter().find(|o| o.0.ends_with(&format!(" {n}"))).unwrap_or_else(|| panic!("no meta deck {n}")))
        .collect();
    // candidates in: the legend's pool, the cards similar lists play most first
    let pr = theory::prior(legend, &theory::sources(&[]));
    let have = |c: usize| owned.as_ref().map_or(u32::MAX, |o| o.get(&c).copied().unwrap_or(0));
    let mut pool: Vec<usize> = theory::pool(legend).into_iter().filter(|&c| have(c) > 0).collect();
    pool.sort_by(|a, b| pr.get(b).copied().unwrap_or(0.0).partial_cmp(&pr.get(a).copied().unwrap_or(0.0)).unwrap());
    let main_n = |d: &Deck, c: usize| d.main_with_champion().iter().find(|x| x.0 == c).map_or(0, |x| x.1);
    println!("{} · {} cards in the pool · {} matchups · {secs}s each", deck.name, pool.len(), targets.len());

    // ---- per matchup: hill-climb single-copy swaps
    let mut plans: Vec<(String, Vec<(usize, usize)>)> = vec![];
    if let Some(sv) = &saved {
        for (oi, (_, sw)) in sv.iter().enumerate() {
            plans.push((targets[oi].0.clone(), sw.clone()));
        }
    }
    for (oi, (name, _, opp)) in targets.iter().enumerate() {
        if saved.is_some() {
            break;
        }
        let t0 = Instant::now();
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9).wrapping_add(oi as u64 * 7919) | 1);
        let batch_a = seed * 1000 + oi as u64 * 17;
        let mut cur = deck.clone();
        let mut cur_r = rate(&cur, opp, 60, batch_a, threads).unwrap().rate();
        let start_r = cur_r;
        let mut swaps: Vec<(usize, usize)> = vec![];
        let (mut tried, mut seen) = (0, std::collections::HashSet::new());
        while t0.elapsed().as_secs() < secs && swaps.len() < k {
            let outs: Vec<usize> = cur
                .main
                .iter()
                .filter(|x| x.1 > 0 && !locks.contains(&x.0) && !swaps.iter().any(|s| s.1 == x.0))
                .map(|x| x.0)
                .collect();
            if outs.is_empty() {
                break;
            }
            let out_c = outs[rng.below(outs.len())];
            // half the time from the 50 most-played cards, half from anywhere in the pool
            let span = if rng.below(2) == 0 { pool.len().min(50) } else { pool.len() };
            let inn = pool[rng.below(span)];
            if inn == out_c
                || main_n(&cur, inn) >= cd(inn).copy_limit().min(3).min(have(inn))
                || swaps.iter().any(|s| s.0 == inn)
            {
                continue;
            }
            if !seen.insert((out_c, inn, swaps.len())) {
                if seen.len() > 6000 {
                    break;
                }
                continue;
            }
            let Some(cand) = moved(&cur, out_c, inn) else { continue };
            tried += 1;
            let Some(r) = rate(&cand, opp, 60, batch_a, threads) else { continue };
            if r.rate() < cur_r + 0.03 {
                continue;
            }
            // confirm on fresh games, both lists
            let batch_b = seed * 5000 + oi as u64 * 31 + tried as u64;
            let (rn, ro) = (
                rate(&cand, opp, 100, batch_b, threads).unwrap().rate(),
                rate(&cur, opp, 100, batch_b, threads).unwrap().rate(),
            );
            if rn > ro {
                cur = cand;
                cur_r = r.rate();
                swaps.push((out_c, inn));
            }
        }
        println!(
            "{name}: {:.0}% → {:.0}% on the search games, {} swaps tried, kept {}: {}",
            start_r * 100.0,
            cur_r * 100.0,
            tried,
            swaps.len(),
            swaps.iter().map(|(o, n)| format!("−{} +{}", cd(*o).full, cd(*n).full)).collect::<Vec<_>>().join(", ")
        );
        plans.push((name.clone(), swaps));
    }

    // ---- the sideboard: the most copies of each card any one plan brings in, at most 10 cards
    let side_of = |plans: &Vec<(String, Vec<(usize, usize)>)>| -> HashMap<usize, u32> {
        let mut m: HashMap<usize, u32> = HashMap::new();
        for (_, sw) in plans {
            let mut c: HashMap<usize, u32> = HashMap::new();
            for (_, n) in sw {
                *c.entry(*n).or_default() += 1;
            }
            for (n, x) in c {
                let e = m.entry(n).or_default();
                *e = (*e).max(x);
            }
        }
        m
    };
    // ---- check each plan on new games against the plain main deck; drop what doesn't hold up
    println!("\nChecking each plan on 300 new games (main deck vs main deck + plan):");
    let mut checked: Vec<(String, Vec<(usize, usize)>, Record, Record)> = vec![];
    for (oi, (name, sw)) in plans.iter().enumerate() {
        let opp = &targets[oi].2;
        let mut d = deck.clone();
        for (o, n) in sw {
            d = moved(&d, *o, *n).expect("plan applies");
        }
        let s = seed * 90_000 + oi as u64 * 101;
        let (b, p) = (rate(&deck, opp, 300, s, threads).unwrap(), rate(&d, opp, 300, s, threads).unwrap());
        let keep = !sw.is_empty() && p.rate() > b.rate();
        println!(
            "  {name:<14} {:>5.1}% → {:>5.1}% {}",
            b.rate() * 100.0,
            p.rate() * 100.0,
            if sw.is_empty() {
                "(no swaps found)"
            } else if keep {
                "keep"
            } else {
                "dropped: didn't hold up"
            }
        );
        checked.push((name.clone(), if keep { sw.clone() } else { vec![] }, b, p));
    }
    // the plans that gained, chosen together: the most total gain whose cards fit in 10 (plans share cards)
    let gain = |j: usize| checked[j].3.rate() - checked[j].2.rate();
    let live: Vec<usize> = (0..checked.len()).filter(|&j| !checked[j].1.is_empty() && gain(j) > 0.0).collect();
    let mut best: (f32, u32) = (-1.0, 0);
    for mask in 0u32..(1 << live.len()) {
        let pick: Vec<(String, Vec<(usize, usize)>)> = live
            .iter()
            .enumerate()
            .filter(|(b, _)| mask & (1 << b) != 0)
            .map(|(_, &j)| (checked[j].0.clone(), checked[j].1.clone()))
            .collect();
        if side_of(&pick).values().sum::<u32>() > 10 {
            continue;
        }
        let g: f32 = live.iter().enumerate().filter(|(b, _)| mask & (1 << b) != 0).map(|(_, &j)| gain(j)).sum();
        if g > best.0 {
            best = (g, mask);
        }
    }
    let chosen: Vec<usize> = live.iter().enumerate().filter(|(b, _)| best.1 & (1 << b) != 0).map(|(_, &j)| j).collect();
    let kept: Vec<(String, Vec<(usize, usize)>)> = (0..checked.len())
        .map(|j| (checked[j].0.clone(), if chosen.contains(&j) { checked[j].1.clone() } else { vec![] }))
        .collect();
    // choosing by those numbers flatters them: check the chosen plans again on games none of them were picked on
    println!("\nChosen plans, checked again on 500 other new games:");
    for &j in &chosen {
        let mut d = deck.clone();
        for (o, n) in &kept[j].1 {
            d = moved(&d, *o, *n).unwrap();
        }
        let s2 = seed * 777_000 + j as u64 * 13;
        let (b, p) =
            (rate(&deck, &targets[j].2, 500, s2, threads).unwrap(), rate(&d, &targets[j].2, 500, s2, threads).unwrap());
        println!("  {:<14} {:>5.1}% → {:>5.1}%", kept[j].0, b.rate() * 100.0, p.rate() * 100.0);
        checked[j].2 = b;
        checked[j].3 = p;
    }
    let side = side_of(&kept);
    let mut fin = deck.clone();
    fin.side = side.iter().map(|(c, n)| (*c, *n)).collect();
    fin.side.sort_by_key(|x| cd(x.0).full.clone());
    let issues: Vec<String> = fin.validate().into_iter().filter(|i| i.error).map(|i| i.msg).collect();
    println!(
        "\nSideboard ({} cards){}:",
        side.values().sum::<u32>(),
        if issues.is_empty() { String::new() } else { format!(" PROBLEMS: {issues:?}") }
    );
    for (c, n) in &fin.side {
        println!("  {n} {}", cd(*c).full);
    }
    println!("\nGuide:");
    for (j, (name, sw)) in kept.iter().enumerate() {
        if sw.is_empty() {
            continue;
        }
        let mut ins: HashMap<usize, u32> = HashMap::new();
        let mut outs: HashMap<usize, u32> = HashMap::new();
        for (o, n) in sw {
            *outs.entry(*o).or_default() += 1;
            *ins.entry(*n).or_default() += 1;
        }
        let f = |m: &HashMap<usize, u32>| {
            let mut v: Vec<String> = m.iter().map(|(c, n)| format!("{n} {}", cd(*c).full)).collect();
            v.sort();
            v.join(", ")
        };
        println!(
            "  {name}: in {} · out {} ({:.1}% → {:.1}%)",
            f(&ins),
            f(&outs),
            checked[j].2.rate() * 100.0,
            checked[j].3.rate() * 100.0
        );
    }
    if let Some(f) = out {
        std::fs::write(&f, fin.to_text()).expect("write");
        println!("\nwrote {f}");
    }
}
