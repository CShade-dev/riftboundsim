//! Are the momentum graph's win chances honest? Plays Hard games between meta decks, then
//! 1. fits the quick reading's weights (`momentum::FIT`) on half the games and scores them on the rest;
//! 2. at sampled positions, compares the quick reading, tries by full Normal, tries by the quick
//!    policy, and the mix with how the games ended (Brier score: 0.25 is a coin flip, lower is better),
//!    with timings and a calibration table.
//!
//! `cargo run --release --example momcheck -- [games] [positions per game] [tries] [threads]`

// the app's allocator (see crates/desktop/src/lib.rs): about twice as fast for AI games
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use rb_engine::ai::{self, Level, Policy};
use rb_engine::momentum as mo;
use rb_engine::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

fn main() {
    let arg = |i: usize, d: usize| std::env::args().nth(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let (n, per, tries, threads) = (arg(1, 100), arg(2, 4), arg(3, 24), arg(4, 2));
    let opps = theory::opponents();
    let next = AtomicUsize::new(0);
    type Rows = Vec<(usize, Vec<Game>, f32)>;
    let out: Mutex<Rows> = Mutex::new(vec![]);
    let t = Instant::now();
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let k = next.fetch_add(1, Ordering::Relaxed);
                if k >= n {
                    return;
                }
                let (a, b) = (&opps[k % opps.len()].2, &opps[(k * 7 + 3 + k / 20) % opps.len()].2);
                let pol = Policy { threads: Some(1), ..Policy::quick(Level::Hard) };
                let mut g = Game::with_decks([a.clone(), b.clone()], ["A", "B"], 7000 + k as u64, Some(k % 2));
                g.quiet = true;
                let (mut turn, mut v) = (0, vec![]);
                while g.winner.is_none() && g.turn_num < 100 {
                    if g.turn_num != turn && g.pending.is_none() && g.chain.is_empty() && g.showdown.is_none() {
                        turn = g.turn_num;
                        v.push(g.clone());
                    }
                    if !ai::ai_step_with(&mut g, [&pol, &pol]) {
                        break;
                    }
                }
                if let Some(w) = g.winner {
                    out.lock().unwrap().push((k, v, if w == 0 { 1.0 } else { 0.0 }));
                }
            });
        }
    });
    let mut rows = out.into_inner().unwrap();
    rows.sort_by_key(|r| r.0);
    println!("{} Hard games in {:.0} s", rows.len(), t.elapsed().as_secs_f32());
    let sig = |z: f32| 1.0 / (1.0 + (-z).exp());
    let set = |odd: bool| -> Vec<([f32; 3], f32)> {
        rows.iter().filter(|r| (r.0 % 2 == 1) == odd).flat_map(|r| r.1.iter().map(|g| (mo::features(g), r.2))).collect()
    };
    let (train, test) = (set(false), set(true));
    let mut w = [0.0f32; 3];
    for _ in 0..4000 {
        let mut d = [0.0f32; 3];
        for (f, y) in &train {
            let e = y - sig(f.iter().zip(w).map(|(a, b)| a * b).sum());
            for i in 0..3 {
                d[i] += e * f[i];
            }
        }
        for i in 0..3 {
            w[i] += 0.3 * (d[i] / train.len() as f32 - 0.002 * w[i]);
        }
    }
    let brier = |w: [f32; 3], s: &[([f32; 3], f32)]| {
        s.iter().map(|(f, y)| (sig(f.iter().zip(w).map(|(a, b)| a * b).sum()) - y).powi(2)).sum::<f32>()
            / s.len() as f32
    };
    println!(
        "fit {w:.3?}: Brier {:.4} on held-out turns; FIT as shipped {:.4}",
        brier(w, &test),
        brier(mo::FIT, &test)
    );

    // ---- tries
    let samples: Vec<(&Game, f32)> = rows
        .iter()
        .flat_map(|r| (0..per).filter_map(move |j| r.1.get(r.1.len() * (2 * j + 1) / (2 * per)).map(|g| (g, r.2))))
        .collect();
    let rate = |pol: &Policy, tries: usize| -> (Vec<f32>, f32) {
        let t = Instant::now();
        let next = AtomicUsize::new(0);
        let v = Mutex::new(vec![0.0f32; samples.len()]);
        let (next, v) = (&next, &v);
        std::thread::scope(|s| {
            for _ in 0..threads {
                let mine: Vec<Game> = samples.iter().map(|x| x.0.search_copy()).collect();
                s.spawn(move || loop {
                    let q = next.fetch_add(1, Ordering::Relaxed);
                    if q >= mine.len() * tries {
                        return;
                    }
                    let i = q % mine.len();
                    let r = mo::play_on(&mine[i], (q / mine.len()) as u64 + 1, false, pol, &|| false).unwrap();
                    v.lock().unwrap()[i] += r;
                });
            }
        });
        let ms = t.elapsed().as_secs_f32() * 1000.0 * threads as f32 / (samples.len() * tries) as f32;
        let wins = v.lock().unwrap().clone();
        (wins, ms)
    };
    let score = |f: &dyn Fn(usize) -> f32| {
        samples.iter().enumerate().map(|(i, s)| (f(i) - s.1).powi(2)).sum::<f32>() / samples.len() as f32
    };
    let qk = |i: usize| sig(mo::features(samples[i].0).iter().zip(w).map(|(a, b)| a * b).sum());
    println!("{} positions; quick reading: Brier {:.4}", samples.len(), score(&qk));
    let normal = Policy { threads: Some(1), ..Policy::quick(Level::Normal) };
    for (name, pol) in [("Normal", normal), ("quick policy", mo::policy())] {
        let (wins, ms) = rate(&pol, tries);
        let raw = score(&|i| wins[i] / tries as f32);
        print!("{name}: {ms:.1} ms a try; {tries} tries alone {raw:.4}; mixed with the reading as");
        for prior in [6.0f32, 12.0, 24.0, 48.0] {
            print!(" {prior}: {:.4}", score(&|i| (qk(i) * prior + wins[i]) / (prior + tries as f32)));
        }
        println!();
        let mut b = [(0.0f32, 0.0f32, 0u32); 5];
        for (i, s) in samples.iter().enumerate() {
            let p = (qk(i) * mo::PRIOR + wins[i]) / (mo::PRIOR + tries as f32);
            let x = &mut b[((p * 5.0) as usize).min(4)];
            x.0 += p;
            x.1 += s.1;
            x.2 += 1;
        }
        for (p, y, n) in b.iter().filter(|x| x.2 > 0) {
            println!("   said {:>3.0}%, won {:>3.0}% ({n})", 100.0 * p / *n as f32, 100.0 * y / *n as f32);
        }
    }
}
