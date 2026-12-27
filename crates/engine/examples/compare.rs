//! Several deck lists against the 20 meta decks on the same games (both seats, Normal AI).
//! `cargo run --release --example compare -- [--games n] [--seed s] [--threads t] [--me hard] [--opp hard] a.txt b.txt ...`
//! `--only "Kai'Sa"` plays just that meta deck (and splits the result by who went first); `--show-opp`
//! prints its list; `--log n` prints game n of that matchup and stops.
//! `--me hard` / `--opp hard` put your lists / the meta decks on the Hard AI (default Normal). Hard
//! looks ahead before every move, so it's much slower: a progress line counts the games.

// the app's allocator (see crates/desktop/src/lib.rs): about twice as fast for AI games
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use rb_engine::ai::{ai_step_with, Level, Policy};
use rb_engine::catalog::catalog;
use rb_engine::theory::{self, Record, Shared};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Like `theory::matchups`, with the meta decks on another AI level.
fn game_vs(me: &DeckList, opp: &DeckList, j: usize, k: u32, seed: u64, mine: &Policy, theirs: &Policy) -> Game {
    let mut g = Game::with_decks(
        [me.clone(), opp.clone()],
        ["Theory", "Meta"],
        seed ^ (j as u64 * 0x9E37_79B9) ^ ((k as u64) << 32),
        Some((k % 2) as usize),
    );
    let mut steps = 0;
    while g.winner.is_none() && steps < 8000 {
        if !ai_step_with(&mut g, [mine, theirs]) {
            break;
        }
        steps += 1;
    }
    g
}
/// Each matchup's record, then (when `seats`) the records going first and second.
fn matchups_vs(
    me: &DeckList,
    opps: &[DeckList],
    per: u32,
    seed: u64,
    threads: usize,
    my_level: Level,
    level: Level,
) -> (Vec<Record>, [Record; 2]) {
    let jobs: Vec<(usize, u32)> = (0..opps.len()).flat_map(|j| (0..per).map(move |k| (j, k))).collect();
    let next = AtomicUsize::new(0);
    let out = Mutex::new((vec![Record::default(); opps.len()], [Record::default(); 2]));
    let (mine, theirs) = (Policy::quick(my_level), Policy::quick(level));
    let done = AtomicUsize::new(0);
    let t0 = std::time::Instant::now();
    std::thread::scope(|s| {
        for _ in 0..threads.max(1) {
            s.spawn(|| loop {
                let q = next.fetch_add(1, Ordering::Relaxed);
                let Some(&(j, k)) = jobs.get(q) else { return };
                let g = game_vs(me, &opps[j], j, k, seed, &mine, &theirs);
                let r = match g.winner {
                    Some(0) => 1.0,
                    Some(_) => 0.0,
                    None => 0.5,
                };
                let mut guard = out.lock().unwrap();
                let o = &mut *guard;
                for x in [&mut o.0[j], &mut o.1[(k % 2) as usize]] {
                    x.wins += r;
                    x.games += 1;
                    if r == 0.5 {
                        x.stalls += 1;
                    }
                }
                drop(guard);
                let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                if n.is_multiple_of(20) || n == jobs.len() {
                    let el = t0.elapsed().as_secs_f64();
                    eprint!(
                        "\r  {n} of {} games, about {:.0} min left   ",
                        jobs.len(),
                        el / n as f64 * (jobs.len() - n) as f64 / 60.0
                    );
                    if n == jobs.len() {
                        eprintln!();
                    }
                }
            });
        }
    });
    out.into_inner().unwrap()
}
use rb_engine::*;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut per, mut seed, mut threads) =
        (50u32, 7u64, std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2));
    let mut files = vec![];
    let (mut me_hard, mut opp_hard) = (false, false);
    let (mut only, mut show, mut log): (Option<String>, bool, Option<u32>) = (None, false, None);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--games" => {
                per = args[i + 1].parse().unwrap();
                i += 1;
            }
            "--seed" => {
                seed = args[i + 1].parse().unwrap();
                i += 1;
            }
            "--threads" => {
                threads = args[i + 1].parse().unwrap();
                i += 1;
            }
            "--opp" => {
                opp_hard = args[i + 1] == "hard";
                i += 1;
            }
            "--me" => {
                me_hard = args[i + 1] == "hard";
                i += 1;
            }
            "--only" => {
                only = Some(args[i + 1].clone());
                i += 1;
            }
            "--log" => {
                log = Some(args[i + 1].parse().unwrap());
                i += 1;
            }
            "--show-opp" => show = true,
            f => files.push(f.to_string()),
        }
        i += 1;
    }
    eprintln!(
        "{} list(s) × 20 meta decks × {per} games · you: {} · meta decks: {} · {threads} threads",
        files.len(),
        if me_hard { "Hard" } else { "Normal" },
        if opp_hard { "Hard" } else { "Normal" }
    );
    let mut opps = theory::opponents();
    if let Some(o) = &only {
        opps.retain(|x| x.0.ends_with(&format!(" {o}")));
        assert!(!opps.is_empty(), "no meta deck {o}");
    }
    if show {
        for o in &opps {
            let c = catalog();
            println!("{} — legend {}, champion {}", o.0, def(o.2.legend).name, def(o.2.champion).name);
            let mut v: Vec<String> = o.2.main.iter().map(|(id, n)| format!("{n} {}", def(*id).name)).collect();
            v.sort();
            println!("  {}", v.join(" · "));
            println!("  battlefields: {}", o.2.bfs.iter().map(|b| def(*b).name).collect::<Vec<_>>().join(", "));
            let _ = c;
        }
    }
    if files.is_empty() {
        eprintln!("usage: compare [--games n] [--seed s] [--threads t] [--me hard] [--opp hard] deck.txt ...");
        return;
    }
    let lv = |h: bool| if h { Level::Hard } else { Level::Normal };
    if let Some(n) = log {
        let d = decks::import(&std::fs::read_to_string(&files[0]).expect("file"))
            .expect("deck")
            .deck
            .playable()
            .expect("playable");
        let g = game_vs(&d, &opps[0].2, 0, n, seed, &Policy::quick(lv(me_hard)), &Policy::quick(lv(opp_hard)));
        println!(
            "game {n}: {} went first · winner {:?} · points {}–{}",
            if n % 2 == 0 { "you" } else { "they" },
            g.winner,
            g.players[0].points,
            g.players[1].points
        );
        for l in &g.log {
            println!("{}", l.text);
        }
        return;
    }
    let lists: Vec<DeckList> = opps.iter().map(|o| o.2.clone()).collect();
    let mut all: Vec<(String, Vec<Record>)> = vec![];
    for f in &files {
        let d =
            decks::import(&std::fs::read_to_string(f).expect("file")).expect("deck").deck.playable().expect("playable");
        let sh = Shared::default();
        let t = std::time::Instant::now();
        let (r, seats) = if me_hard || opp_hard || only.is_some() {
            matchups_vs(&d, &lists, per, seed, threads, lv(me_hard), lv(opp_hard))
        } else {
            (
                theory::matchups(&d, &lists, per, seed, threads, rb_engine::ai::Level::Normal, &|| false, &sh),
                [Record::default(); 2],
            )
        };
        let mut tot = Record::default();
        for x in &r {
            tot.add(*x);
        }
        let (lo, hi) = tot.range();
        println!(
            "{f}: {:.1}% (range {:.1}–{:.1}) over {} games, {:.0}s",
            tot.rate() * 100.0,
            lo * 100.0,
            hi * 100.0,
            tot.games,
            t.elapsed().as_secs_f32()
        );
        if only.is_some() {
            for (s, nm) in [(0, "going first"), (1, "going second")] {
                let (lo, hi) = seats[s].range();
                println!(
                    "    {nm}: {:.1}% ({:.1}–{:.1}) over {}",
                    seats[s].rate() * 100.0,
                    lo * 100.0,
                    hi * 100.0,
                    seats[s].games
                );
            }
        }
        all.push((f.clone(), r));
    }
    print!("{:<14}", "");
    for k in 0..all.len() {
        print!(" {:>8}", format!("list {}", k + 1));
    }
    println!();
    for (o, (name, _, _)) in opps.iter().enumerate() {
        print!("{:<14}", name.split(' ').skip(1).collect::<Vec<_>>().join(" "));
        for (_, r) in &all {
            print!(" {:>7.0}%", r[o].rate() * 100.0);
        }
        println!();
    }
}
