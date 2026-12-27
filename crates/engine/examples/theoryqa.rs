//! Theorycraft QA. Part 1: build decks for every legend with no core, random cores and edge-case
//! cores, and check each against the rules and the request. Part 2 (`--runs`): a short tuning run
//! for every legend, watching for panics, stalls and bad reports.
//! `cargo run --release --example theoryqa [-- --cores N] [-- --runs]`

// the app's allocator (see crates/desktop/src/lib.rs): about twice as fast for AI games
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use rb_engine::catalog::{catalog, CardData};
use rb_engine::decks::Deck;
use rb_engine::theory::{self, Settings, Shared};
use std::collections::HashMap;
use std::panic;

fn cd(i: usize) -> &'static CardData {
    catalog().get(i)
}

/// Everything the built deck must satisfy, for this request. Empty = fine.
fn check(legend: usize, core: &[(usize, u32)], d: &Deck) -> Vec<String> {
    let mut bad = vec![];
    let errs: Vec<String> = d.validate().into_iter().filter(|i| i.error).map(|i| i.msg).collect();
    if !errs.is_empty() {
        bad.push(format!("illegal: {}", errs.join(" ")));
    }
    if d.legend != Some(legend) {
        bad.push("wrong legend".into());
    }
    if d.main_count() != 40 {
        bad.push(format!("{} main cards", d.main_count()));
    }
    if d.rune_count() != 12 {
        bad.push(format!("{} runes", d.rune_count()));
    }
    if d.bfs.len() != 3 {
        bad.push(format!("{} battlefields", d.bfs.len()));
    }
    if !d.banned().is_empty() {
        bad.push(format!("banned: {:?}", d.banned().iter().map(|x| &cd(x.0).full).collect::<Vec<_>>()));
    }
    if let Err(e) = d.playable() {
        bad.push(format!("not playable: {e}"));
    }
    if !d.side.is_empty() {
        bad.push("has a sideboard".into());
    }
    let m: HashMap<usize, u32> = d.main_with_champion().into_iter().collect();
    for &(c, n) in core {
        if m.get(&c).copied() != Some(n) {
            bad.push(format!("core {} asked {n}, got {:?}", cd(c).full, m.get(&c)));
        }
    }
    for (&c, &n) in &m {
        if n > cd(c).copy_limit() {
            bad.push(format!("{n} of {}", cd(c).full));
        }
    }
    if let Some(ch) = d.champion {
        if !cd(ch).is_champion_unit() || !cd(ch).tags.iter().any(|t| *t == theory::tag_of(legend)) {
            bad.push(format!("champion {} doesn't match", cd(ch).full));
        }
    } else {
        bad.push("no champion".into());
    }
    bad
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let per: usize = args
        .iter()
        .position(|a| a == "--cores")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(25);
    let runs = args.iter().any(|a| a == "--runs");
    panic::set_hook(Box::new(|_| {}));
    let legends = theory::legends();
    let mut s = 0x9E37_79B9u64;
    let mut rnd = |n: usize| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s % n.max(1) as u64) as usize
    };
    let (mut ok, mut refused, mut problems) = (0, 0, vec![]);
    let mut refusals: HashMap<String, u32> = HashMap::new();
    for &l in &legends {
        let pool = theory::pool(l);
        let champs: Vec<usize> = pool
            .iter()
            .copied()
            .filter(|&c| cd(c).is_champion_unit() && cd(c).tags.iter().any(|t| *t == theory::tag_of(l)))
            .collect();
        let sigs: Vec<usize> = pool.iter().copied().filter(|&c| cd(c).is_signature()).collect();
        let mut cores: Vec<Vec<(usize, u32)>> = vec![vec![]];
        for _ in 0..per {
            let k = 1 + rnd(6);
            let mut c: Vec<(usize, u32)> = vec![];
            for _ in 0..k {
                let i = pool[rnd(pool.len())];
                if !c.iter().any(|x| x.0 == i) {
                    c.push((i, 1 + rnd(cd(i).copy_limit().min(3) as usize) as u32));
                }
            }
            // keep Signature totals legal so refusals mean something
            while c.iter().filter(|x| cd(x.0).is_signature()).map(|x| x.1).sum::<u32>() > 3 {
                let j = c.iter().position(|x| cd(x.0).is_signature()).unwrap();
                c.remove(j);
            }
            cores.push(c);
        }
        // edge cases: every champion unit at 3, all Signature cards up to 3, a 40-card core
        for &ch in &champs {
            cores.push(vec![(ch, 3)]);
        }
        if !sigs.is_empty() {
            let c: Vec<_> = sigs.iter().take(3).map(|&g| (g, 1)).collect();
            cores.push(c);
        }
        {
            let mut c = vec![];
            let mut n = 0;
            for &i in &pool {
                if cd(i).is_signature() || cd(i).copy_limit() < 3 {
                    continue;
                }
                if n + 3 > 40 {
                    break;
                }
                c.push((i, 3));
                n += 3;
            }
            if n < 40 {
                if let Some(&i) =
                    pool.iter().find(|&&i| !c.iter().any(|x: &(usize, u32)| x.0 == i) && !cd(i).is_signature())
                {
                    c.push((i, 40 - n));
                }
            }
            cores.push(c);
        }
        for core in cores {
            let r = panic::catch_unwind(|| theory::build(l, &core, &[]));
            match r {
                Err(_) => problems.push(format!(
                    "PANIC {} core {:?}",
                    cd(l).full,
                    core.iter().map(|x| (&cd(x.0).full, x.1)).collect::<Vec<_>>()
                )),
                Ok(Err(e)) => {
                    refused += 1;
                    *refusals
                        .entry(
                            e.chars()
                                .map(|c| if c.is_ascii_digit() { '#' } else { c })
                                .collect::<String>()
                                .split(':')
                                .next()
                                .unwrap_or("")
                                .to_string(),
                        )
                        .or_default() += 1;
                }
                Ok(Ok(b)) => {
                    let v = check(l, &core, &b.deck);
                    if v.is_empty() {
                        ok += 1;
                    } else {
                        problems.push(format!(
                            "{} core {:?}: {}",
                            cd(l).full,
                            core.iter().map(|x| (&cd(x.0).full, x.1)).collect::<Vec<_>>(),
                            v.join("; ")
                        ));
                    }
                }
            }
        }
    }
    // requests that must be refused
    let jinx = catalog().by_name("Jinx, Loose Cannon").unwrap();
    let must_refuse: Vec<(&str, Vec<(usize, u32)>)> = vec![
        ("off-domain card", vec![(catalog().by_name("Stalwart Poro").unwrap(), 2)]),
        ("a legend", vec![(catalog().by_name("Viktor, Herald of the Arcane").unwrap(), 1)]),
        ("a rune", vec![(catalog().by_name("Fury Rune").unwrap(), 1)]),
        ("a battlefield", vec![(catalog().by_name("Targon's Peak").unwrap(), 1)]),
        (
            "over 40",
            theory::pool(jinx)
                .into_iter()
                .filter(|&i| cd(i).copy_limit() >= 3 && !cd(i).is_signature())
                .take(14)
                .map(|i| (i, 3))
                .collect(),
        ),
    ];
    for (what, core) in must_refuse {
        if theory::build(jinx, &core, &[]).is_ok() {
            problems.push(format!("built a deck with {what}"))
        }
    }
    println!(
        "{} legends: {ok} decks built and checked, {refused} requests refused, {} problems",
        legends.len(),
        problems.len()
    );
    let mut rv: Vec<_> = refusals.into_iter().collect();
    rv.sort_by_key(|x| std::cmp::Reverse(x.1));
    for (k, n) in rv.iter().take(8) {
        println!("  refused ×{n}: {k}");
    }
    for p in problems.iter().take(30) {
        println!("  ✗ {p}");
    }

    if runs {
        let mut bad = vec![];
        let t = std::time::Instant::now();
        let mut stalls = 0u32;
        let mut games = 0u32;
        for &l in &legends {
            let sh = Shared::default();
            let r = panic::catch_unwind(panic::AssertUnwindSafe(|| {
                theory::run(
                    l,
                    vec![],
                    vec![],
                    Settings {
                        tune_secs: 1,
                        tune_games: 1,
                        final_games: 2,
                        threads: 2,
                        seed: l as u64,
                        level: rb_engine::ai::Level::Normal,
                        screen: true,
                    },
                    &sh,
                )
            }));
            if r.is_err() {
                bad.push(format!("PANIC in run for {}", cd(l).full));
                continue;
            }
            let res = sh.result.lock().unwrap().take();
            match res {
                Some(Ok(rep)) => {
                    games += rep.overall.games;
                    stalls += rep.matchups.iter().map(|m| m.stalls).sum::<u32>();
                    if rep.matchups.len() != theory::opponents().len() || rep.matchups.iter().any(|m| m.games != 2) {
                        bad.push(format!(
                            "{}: matchup counts {:?}",
                            cd(l).full,
                            rep.matchups.iter().map(|m| m.games).collect::<Vec<_>>()
                        ));
                    }
                    let v = check(l, &[], &rep.deck);
                    if !v.is_empty() {
                        bad.push(format!("{} reported deck: {}", cd(l).full, v.join("; ")));
                    }
                    if !(0.0..=1.0).contains(&rep.overall.rate()) {
                        bad.push(format!("{} rate {}", cd(l).full, rep.overall.rate()));
                    }
                }
                Some(Err(e)) => bad.push(format!("{}: {e}", cd(l).full)),
                None => bad.push(format!("{}: no result", cd(l).full)),
            }
        }
        println!(
            "runs: {} legends in {:.0}s, {games} final games, {stalls} stalled, {} problems",
            legends.len(),
            t.elapsed().as_secs_f32(),
            bad.len()
        );
        for b in bad {
            println!("  ✗ {b}");
        }
    }
}
