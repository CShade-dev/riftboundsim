//! Every legal battlefield, one at a time, in one list against the 20 meta decks (same games for each).
//! `cargo run --release --example bftest -- deck.txt [--games n] [--seed s] [--threads t] [--only "A,B"]`
use rb_engine::catalog::catalog;
use rb_engine::theory::{self, Record, Shared};
use rb_engine::*;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let deck = decks::import(&std::fs::read_to_string(&args[0]).expect("deck")).expect("deck").deck;
    let (mut per, mut seed, mut threads, mut only) = (20u32, 1u64, 2usize, None::<Vec<String>>);
    let mut i = 1;
    while i < args.len() {
        let v = args.get(i + 1).cloned().unwrap_or_default();
        match args[i].as_str() { "--games" => per = v.parse().unwrap(), "--seed" => seed = v.parse().unwrap(), "--threads" => threads = v.parse().unwrap(),
            "--only" => only = Some(v.split(',').map(|s| s.trim().to_string()).collect()), a => panic!("unknown {a}") }
        i += 2;
    }
    let cat = catalog();
    let opps: Vec<DeckList> = theory::opponents().into_iter().map(|o| o.2).collect();
    let mut bfs: Vec<usize> = (0..cat.cards.len()).filter(|&i| { let c = cat.get(i); c.is_battlefield() && cat.cid(i).is_some() && bans::banned_since(&c.full).is_none() }).collect();
    bfs.sort_by_key(|&i| cat.get(i).full.clone()); bfs.dedup_by_key(|i| cat.get(*i).full.clone());
    if let Some(o) = &only { bfs.retain(|&i| o.iter().any(|n| *n == cat.get(i).full)); }
    eprintln!("{} battlefields × {} games against each of {} decks", bfs.len(), per, opps.len());
    let mut rows: Vec<(String, Record)> = vec![];
    for b in bfs {
        let mut d = deck.clone(); d.bfs = vec![b];
        let Ok(l) = d.playable() else { continue };
        let r = theory::matchups(&l, &opps, per, seed, threads, rb_engine::ai::Level::Normal, &|| false, &Shared::default());
        let mut t = Record::default(); for x in &r { t.add(*x); }
        eprintln!("  {:<32} {:.1}%", cat.get(b).full, t.rate() * 100.0);
        rows.push((cat.get(b).full.clone(), t));
    }
    rows.sort_by(|a, b| b.1.rate().partial_cmp(&a.1.rate()).unwrap());
    for (n, r) in &rows { let (lo, hi) = r.range(); println!("{:>5.1}% ({:.1}–{:.1})  {n}", r.rate() * 100.0, lo * 100.0, hi * 100.0); }
}
