//! Check sideboard plans with the Hard AI: for each plan line (sidesearch's `--plans` format,
//! `Viktor | Out card > In card | ...`), the main deck and the main deck with the plan play the same
//! games against that meta deck.
//!
//! `cargo run --release --example sidecheck -- deck.txt plans.txt [games] [seed] [threads]`

// the app's allocator (see crates/desktop/src/lib.rs): about twice as fast for AI games
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use rb_engine::ai::Level;
use rb_engine::catalog::catalog;
use rb_engine::decks::{self, Deck};
use rb_engine::theory::{self, Shared};

fn swapped(d: &Deck, sw: &[(usize, usize)]) -> Deck {
    let mut e = d.clone();
    for &(out, inn) in sw {
        let o = e.main.iter_mut().find(|x| x.0 == out && x.1 > 0).expect("card to take out");
        o.1 -= 1;
        e.main.retain(|x| x.1 > 0);
        match e.main.iter_mut().find(|x| x.0 == inn) {
            Some(x) => x.1 += 1,
            None => e.main.push((inn, 1)),
        }
    }
    e
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let cat = catalog();
    let deck = decks::import(&std::fs::read_to_string(&a[0]).expect("deck")).expect("deck").deck;
    let games: u32 = a.get(2).map_or(40, |s| s.parse().unwrap());
    let seed: u64 = a.get(3).map_or(77, |s| s.parse().unwrap());
    let threads: usize = a.get(4).map_or(2, |s| s.parse().unwrap());
    let all = theory::opponents();
    for line in std::fs::read_to_string(&a[1]).expect("plans").lines().filter(|l| !l.trim().is_empty()) {
        let mut parts = line.split(" | ");
        let name = parts.next().unwrap().trim();
        let sw: Vec<(usize, usize)> = parts
            .map(|p| {
                let (o, n) = p.split_once(" > ").expect("out > in");
                (cat.by_name(o.trim()).expect("card"), cat.by_name(n.trim()).expect("card"))
            })
            .collect();
        let opp = &all.iter().find(|o| o.0.ends_with(&format!(" {name}"))).expect("meta deck").2;
        let plan = swapped(&deck, &sw);
        let errs: Vec<String> = plan.validate().into_iter().filter(|i| i.error).map(|i| i.msg).collect();
        assert!(errs.is_empty(), "{name}: {errs:?}");
        let rate = |d: &Deck| {
            theory::matchups(
                &d.playable().expect("playable"),
                std::slice::from_ref(opp),
                games,
                seed,
                threads,
                Level::Hard,
                &|| false,
                &Shared::default(),
            )[0]
            .rate()
        };
        let (m, p) = (rate(&deck), rate(&plan));
        println!("{name:<12} main {:5.1}%  with plan {:5.1}%  ({games} Hard games each)", m * 100.0, p * 100.0);
    }
}
