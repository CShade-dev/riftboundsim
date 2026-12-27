//! How well cheap Normal-AI games predict the Hard ones for theorycraft swaps: random one-card
//! swaps from a legend's built list, each tested against the meta with Normal and with Hard on the
//! same seeds as the list itself, then how often the two agree. The tuner screens swaps with Normal
//! games before spending Hard ones (theory.rs), so this is the check that the screen means something.
//!
//! `cargo run --release --example screencheck -- "Jinx, Loose Cannon" [swaps] [normal per deck] [hard per deck] [threads]`

// the app's allocator (see crates/desktop/src/lib.rs): about twice as fast for AI games
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use rb_engine::ai::Level;
use rb_engine::catalog::catalog;
use rb_engine::decks::Deck;
use rb_engine::theory::{self, Shared};

fn rate(d: &Deck, lists: &[rb_engine::DeckList], per: u32, seed: u64, threads: usize, lv: Level) -> f32 {
    let sh = Shared::default();
    let r = theory::matchups(&d.playable().unwrap(), lists, per, seed, threads, lv, &|| false, &sh);
    let (w, n) = r.iter().fold((0.0, 0), |a, x| (a.0 + x.wins, a.1 + x.games));
    w / n.max(1) as f32
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cat = catalog();
    let legend = cat.by_name(args.first().map_or("Jinx, Loose Cannon", |s| s)).expect("legend");
    let arg = |i: usize, d: u32| args.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let (swaps, nper, hper, threads) = (arg(1, 12), arg(2, 12), arg(3, 4), arg(4, 2) as usize);
    let start = theory::build(legend, &[], &[]).expect("a list").deck;
    let lists: Vec<_> = theory::opponents().into_iter().map(|o| o.2).collect();
    let (sn, sh) = (77, 78);
    let t = std::time::Instant::now();
    let base_n = rate(&start, &lists, nper, sn, threads, Level::Normal);
    let base_h = rate(&start, &lists, hper, sh, threads, Level::Hard);
    println!("start: Normal {base_n:.3}, Hard {base_h:.3} ({:.0} s)", t.elapsed().as_secs_f32());
    let pool = theory::pool(legend);
    let ch = start.champion;
    let mut rng = 0x9E37_79B9_7F4A_7C15u64;
    let mut rnd = |n: usize| {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        (rng % n.max(1) as u64) as usize
    };
    let mut pairs: Vec<(f32, f32)> = vec![];
    let mut tries = 0;
    while pairs.len() < swaps as usize && tries < 10_000 {
        tries += 1;
        let outs: Vec<usize> = start.main.iter().filter(|x| Some(x.0) != ch).map(|x| x.0).collect();
        let out = outs[rnd(outs.len())];
        let inn = pool[rnd(pool.len())];
        if inn == out || start.main.iter().any(|x| x.0 == inn && x.1 >= 3) {
            continue;
        }
        let mut d = start.clone();
        if let Some(x) = d.main.iter_mut().find(|x| x.0 == out) {
            x.1 -= 1;
        }
        d.main.retain(|x| x.1 > 0);
        match d.main.iter_mut().find(|x| x.0 == inn) {
            Some(x) => x.1 += 1,
            None => d.main.push((inn, 1)),
        }
        if d.validate().iter().any(|i| i.error) || d.playable().is_err() {
            continue;
        }
        let t = std::time::Instant::now();
        let n = rate(&d, &lists, nper, sn, threads, Level::Normal) - base_n;
        let tn = t.elapsed().as_secs_f32();
        let h = rate(&d, &lists, hper, sh, threads, Level::Hard) - base_h;
        println!(
            "-1 {} +1 {}: Normal {n:+.3} ({tn:.0} s), Hard {h:+.3} ({:.0} s)",
            cat.cards[out].full,
            cat.cards[inn].full,
            t.elapsed().as_secs_f32() - tn
        );
        pairs.push((n, h));
    }
    let k = pairs.len() as f32;
    let (mn, mh) = (pairs.iter().map(|p| p.0).sum::<f32>() / k, pairs.iter().map(|p| p.1).sum::<f32>() / k);
    let cov: f32 = pairs.iter().map(|p| (p.0 - mn) * (p.1 - mh)).sum();
    let (vn, vh): (f32, f32) =
        (pairs.iter().map(|p| (p.0 - mn).powi(2)).sum(), pairs.iter().map(|p| (p.1 - mh).powi(2)).sum());
    let agree = pairs.iter().filter(|p| (p.0 >= 0.0) == (p.1 >= 0.0)).count();
    // the screen's question: of the swaps Normal says aren't worse, how many does Hard say aren't worse
    let kept: Vec<&(f32, f32)> = pairs.iter().filter(|p| p.0 >= 0.0).collect();
    let kept_ok = kept.iter().filter(|p| p.1 >= 0.0).count();
    let dropped_ok = pairs.iter().filter(|p| p.0 < 0.0 && p.1 >= 0.0).count();
    println!(
        "{} swaps: correlation {:.2}; same sign {agree}/{}; Normal keeps {} of which Hard calls {} not worse; Normal drops {} that Hard calls not worse",
        pairs.len(),
        cov / (vn * vh).sqrt().max(1e-9),
        pairs.len(),
        kept.len(),
        kept_ok,
        dropped_ok
    );
}
