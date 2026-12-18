//! AI self-play: tune the Normal AI's parameters and benchmark the levels.
//!
//!   cargo run --release --example train -- tune [iterations] [games]   # hill-climb AiParams vs the current best
//!   cargo run --release --example train -- bench [games]               # every level vs Normal, both decks, both seats
//!
//! A match plays each seed twice so each side gets both decks (Jinx is the stronger deck), so
//! two equal players come out at 50%.
use rb_engine::ai::{self, AiParams, Level, Policy};
use rb_engine::*;
use std::time::Instant;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn f(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn pick(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Share of games `a` wins against `b` over `n` seeds x 2 deck assignments. Also returns stalls.
fn arena(a: &Policy, b: &Policy, n: u64, seed0: u64) -> (f64, u32, [u32; 2]) {
    let threads = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(2) as u64;
    let res: Vec<(u32, u32, [u32; 2])> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads)
            .map(|t| {
                sc.spawn(move || {
                    let (mut w, mut stall, mut by_deck) = (0u32, 0u32, [0u32; 2]);
                    let mut s = t;
                    while s < n {
                        for swap in [false, true] {
                            let decks =
                                if swap { [DeckId::Viktor, DeckId::Jinx] } else { [DeckId::Jinx, DeckId::Viktor] };
                            let mut g = Game::new(decks, ["A", "B"], seed0 + s * 2 + swap as u64, None);
                            match ai::play_out(&mut g, [a, b], 8000) {
                                Some(0) => {
                                    w += 1;
                                    by_deck[swap as usize] += 1;
                                }
                                Some(_) => {}
                                None => stall += 1,
                            }
                        }
                        s += threads;
                    }
                    (w, stall, by_deck)
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let w: u32 = res.iter().map(|r| r.0).sum();
    let st: u32 = res.iter().map(|r| r.1).sum();
    let bd = [res.iter().map(|r| r.2[0]).sum(), res.iter().map(|r| r.2[1]).sum()];
    (w as f64 / (2 * n) as f64, st, bd)
}

fn mutate(p: &AiParams, r: &mut Rng) -> AiParams {
    let mut q = *p;
    let step = |r: &mut Rng| if r.f() < 0.5 { -1 } else { 1 };
    for _ in 0..1 + r.pick(2) {
        match r.pick(12) {
            0 => q.dmg_min = (q.dmg_min + step(r)).clamp(0, 14),
            1 => q.kill_min = (q.kill_min + step(r) * 2).clamp(0, 16),
            2 => q.slowkill_min = (q.slowkill_min + step(r) * 2).clamp(0, 16),
            3 => q.hide_min_runes = (q.hide_min_runes as i32 + step(r)).clamp(1, 8) as usize,
            4 => q.trade_attack = !q.trade_attack,
            5 => q.attack_margin = (q.attack_margin + step(r)).clamp(-2, 4),
            6 => q.reinforce = (q.reinforce + 0.25 * step(r) as f32).clamp(0.25, 3.0),
            7 => q.mull_cost = (q.mull_cost + step(r)).clamp(3, 99),
            8 => q.accel_min = (q.accel_min + step(r)).clamp(0, 10),
            9 => q.discount_max = (q.discount_max + step(r)).clamp(-9, 6),
            10 => q.keep_home = (q.keep_home as i32 + step(r)).clamp(0, 2) as usize,
            _ => q.greedy_tricks = !q.greedy_tricks,
        }
    }
    q
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("tune") => {
            let iters: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(60);
            let games: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(400);
            let mut rng = Rng(args.get(4).and_then(|s| s.parse().ok()).unwrap_or(12345));
            let mut best = AiParams::TUNED;
            let t = Instant::now();
            for it in 0..iters {
                let cand = mutate(&best, &mut rng);
                let (wr, st, _) =
                    arena(&Policy::with(cand), &Policy::with(best), games, 1_000_000 + it as u64 * 100_000);
                // a 400-seed match has ~1.8% standard error; demand a clear edge, then confirm on fresh seeds
                let keep = wr > 0.535 && st == 0 && {
                    let (wr2, st2, _) =
                        arena(&Policy::with(cand), &Policy::with(best), games, 50_000_000 + it as u64 * 100_000);
                    eprintln!("    confirm {:.3}", wr2);
                    wr2 > 0.52 && st2 == 0
                };
                eprintln!("[{it:3}] {:.3} {}  ({:.0}s)", wr, if keep { "KEEP" } else { "" }, t.elapsed().as_secs_f64());
                if keep {
                    best = cand;
                    eprintln!("      {best:?}");
                }
            }
            let (vs_base, st, _) = arena(&Policy::with(best), &Policy::with(AiParams::BASE), 2000, 900_000_000);
            println!("final vs BASE on 4000 fresh games: {:.3} (stalls {st})\n{best:#?}", vs_base);
        }
        Some("latency") => {
            // worst-case time for one Hard decision over a few games
            let h = Policy::new(Level::Hard);
            let nrm = Policy::new(Level::Normal);
            let (mut worst, mut total, mut n) = (0.0f64, 0.0f64, 0u32);
            for seed in 0..6u64 {
                let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["A", "B"], 4242 + seed, None);
                let mut steps = 0;
                while g.winner.is_none() && steps < 8000 {
                    if g.pending.is_none() && g.priority == Some(0) && g.phase == Phase::Main {
                        let t = Instant::now();
                        let a = ai::ai_act_with(&g, 0, &h);
                        let dt = t.elapsed().as_secs_f64();
                        worst = worst.max(dt);
                        total += dt;
                        n += 1;
                        if g.dispatch(0, a).is_err() && !ai::ai_step_with(&mut g, [&nrm, &nrm]) {
                            break;
                        }
                    } else if !ai::ai_step_with(&mut g, [&h, &nrm]) {
                        break;
                    }
                    steps += 1;
                }
            }
            println!("Hard decisions: {n}, mean {:.0} ms, worst {:.0} ms", total / n as f64 * 1000.0, worst * 1000.0);
        }
        Some("hard") => {
            // hard <games> <samples> <horizon> <hand_w>
            let n: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(20);
            let mut h = Policy::new(Level::Hard);
            if let Some(x) = args.get(3).and_then(|s| s.parse().ok()) {
                h.samples = x;
            }
            if let Some(x) = args.get(4).and_then(|s| s.parse().ok()) {
                h.horizon = x;
            }
            if let Some(x) = args.get(5).and_then(|s| s.parse().ok()) {
                h.hand_w = x;
            }
            let t = Instant::now();
            let (wr, st, bd) = arena(&h, &Policy::new(Level::Normal), n, 777_000);
            println!(
                "Hard s={} h={} hw={}: {:5.1}%  (Jinx {:4.1}% Viktor {:4.1}%) stalls {st} {:.0}s",
                h.samples,
                h.horizon,
                h.hand_w,
                wr * 100.0,
                bd[0] as f64 * 100.0 / n as f64,
                bd[1] as f64 * 100.0 / n as f64,
                t.elapsed().as_secs_f64()
            );
        }
        _ => {
            let games: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(100);
            let normal = Policy::new(Level::Normal);
            println!(
                "Each row: that AI vs Normal (both decks; Hard plays {} games, the others {}).",
                games * 2,
                games * 10
            );
            for (name, pol, n) in [
                ("Base (old AI)", Policy::with(AiParams::BASE), games * 5),
                ("Easy", Policy::new(Level::Easy), games * 5),
                ("Normal", normal, games * 5),
                ("Hard", Policy::new(Level::Hard), games),
            ] {
                let t = Instant::now();
                let (wr, st, bd) = arena(&pol, &normal, n, 777_000);
                println!(
                    "{name:14} {:5.1}%   as Jinx {:5.1}%  as Viktor {:5.1}%   stalls {st}   ({:.1}s)",
                    wr * 100.0,
                    bd[0] as f64 * 100.0 / n as f64,
                    bd[1] as f64 * 100.0 / n as f64,
                    t.elapsed().as_secs_f64()
                );
            }
        }
    }
}
