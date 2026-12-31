//! Experiments with the learned position judge.
//!   brain -- fit <fast|normal> <minutes> <out.rbb> [in.rbb]
//!   brain -- duel <a.rbb|-> <b.rbb|-> <games> [horizonA] [samplesA] [set: meta|top] [seed]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;
use rb_engine::ai::{self, AiParams, Level, Policy};
use rb_engine::belief::Rng;
use rb_engine::brain::{Net, Pos, Trainer, BATCH};
use rb_engine::*;
use std::sync::{atomic::*, mpsc};
use std::time::Instant;

static STRONG: AtomicU64 = AtomicU64::new(0);
fn load(p: &str) -> Option<&'static Net> {
    (p != "-").then(|| &*Box::leak(Box::new(Net::from_bytes(&std::fs::read(p).unwrap()).expect("a network"))))
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n = |i: usize, d: f64| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let ds: Vec<DeckList> = theory::opponents().into_iter().map(|x| x.2).collect();
    let threads = std::thread::available_parallelism().map_or(2, |x| x.get()) as u64;
    match a[1].as_str() {
        "fit" => {
            let pol = if a[2] == "fast" {
                Policy { threads: Some(1), ..Policy::with(AiParams { smart: ai::SMART_CHOICES, ..AiParams::TUNED }) }
            } else {
                Policy { threads: Some(1), ..Policy::new(Level::Normal) }
            };
            let secs = n(3, 5.0) * 60.0;
            let mut net = a.get(5).and_then(|p| load(p).cloned()).unwrap_or_else(|| Net::fresh(1));
            // "mix": half the time on games between two copies of the network's own (light) search
            let strong = (a[2] == "mix").then(|| Policy {
                brain: Some(&*Box::leak(Box::new(net.clone()))),
                look: (1, 8),
                threads: Some(1),
                ..Policy::quick(Level::Hard)
            });
            let base = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() << 24;
            let t = Instant::now();
            let stop = AtomicBool::new(false);
            // "self": the learner steers its own practice games (every seat), refreshed as it goes
            let own = a[2] == "self";
            let cur: std::sync::RwLock<Option<&'static Net>> =
                std::sync::RwLock::new(own.then(|| &*Box::leak(Box::new(net.clone()))));
            let cur = &cur;
            let mut fresh = 0.0;
            let (tx, rx) = mpsc::sync_channel::<Vec<Pos>>(4096);
            std::thread::scope(|sc| {
                for th in 0..threads {
                    let (tx, ds, stop, strong) = (tx.clone(), &ds, &stop, strong);
                    sc.spawn(move || {
                        let mut k = base + th;
                        let mut spent = [0.0f64; 2];
                        while !stop.load(Ordering::Relaxed) {
                            k += threads;
                            let mut r = Rng(k);
                            let (x, y) = (r.below(ds.len()), r.below(ds.len()));
                            let hard = strong.is_some() && spent[1] <= spent[0];
                            let t = Instant::now();
                            let v = train::self_play(
                                [&ds[x], &ds[y]],
                                r.next(),
                                if hard { strong.as_ref().unwrap() } else { &pol },
                                0.3,
                            );
                            spent[usize::from(hard)] += t.elapsed().as_secs_f64();
                            if hard {
                                STRONG.fetch_add(1, Ordering::Relaxed);
                            }
                            if tx.send(v).is_err() {
                                return;
                            }
                        }
                    });
                }
                drop(tx);
                let mut tr = Trainer::new(3);
                let mut buf: Vec<Pos> = vec![];
                let mut test: Vec<Pos> = vec![];
                let mut r = Rng(99);
                let (mut games, mut seen, mut loss, mut steps, mut last) = (0u64, 0usize, 0.0f32, 0u32, 0.0);
                let cap = 2_000_000;
                for v in rx.iter() {
                    games += 1;
                    if games % 40 == 0 {
                        if test.len() < 30_000 {
                            test.extend(v);
                        }
                        continue;
                    }
                    seen += v.len();
                    for p in v {
                        if buf.len() < cap {
                            buf.push(p)
                        } else {
                            let i = r.below(cap);
                            buf[i] = p
                        }
                    }
                    // each position is used about four times
                    while buf.len() > 20_000 && (steps as usize) * BATCH < seen * 4 {
                        let f = (t.elapsed().as_secs_f64() / secs).min(1.0) as f32;
                        let rate = 0.001 * (1.0 - f) + 0.0001;
                        let b: Vec<&Pos> = (0..BATCH).map(|_| &buf[r.below(buf.len())]).collect();
                        loss += tr.step(&mut net, &b, rate);
                        steps += 1;
                    }
                    let e = t.elapsed().as_secs_f64();
                    if own && e - fresh > 180.0 {
                        fresh = e;
                        *cur.write().unwrap() = Some(Box::leak(Box::new(net.clone())));
                    }
                    if e - last > 60.0 || e > secs {
                        last = e;
                        let hand: f64 = test.iter().filter(|p| (p.x[52] > 0.0) == (p.won > 0.5)).count() as f64
                            / test.len().max(1) as f64;
                        println!("{e:.0}s games {games} (strong {}) positions {seen} steps {steps} loss {:.4} test {:?} hand-set {hand:.3}", STRONG.load(Ordering::Relaxed), loss / steps.max(1) as f32, net.score(&test));
                        use std::io::Write;
                        std::io::stdout().flush().unwrap();
                        loss = 0.0;
                        net.games = games;
                        std::fs::write(&a[4], net.to_bytes()).unwrap();
                    }
                    if e > secs {
                        break;
                    }
                }
                stop.store(true, Ordering::Relaxed);
                drop(rx);
            });
        }
        "train" => {
            // brain -- train <folder> <minutes>: what the app's Train page runs
            let st =
                train::Settings { secs: (n(3, 60.0) * 60.0) as u64, threads: threads as usize, ..Default::default() };
            let (store, sh) = (train::Store(a[2].clone().into()), train::Shared::default());
            std::thread::scope(|sc| {
                sc.spawn(|| train::run(&st, &store, &sh));
                let t = Instant::now();
                while sh.done.lock().unwrap().is_none() {
                    std::thread::sleep(std::time::Duration::from_secs(30));
                    let p = sh.progress.lock().unwrap().clone();
                    println!(
                        "{:.0}s {:?} {:.2} exam {:?} reads {:?} games {} exams {:?}",
                        t.elapsed().as_secs_f64(),
                        p.phase,
                        p.frac,
                        p.exam,
                        p.reads,
                        sh.games.load(Ordering::Relaxed),
                        p.log.exams.iter().map(|e| (e.won, e.games, e.kept, e.quick, e.original)).collect::<Vec<_>>()
                    );
                    use std::io::Write;
                    std::io::stdout().flush().unwrap();
                }
            });
        }
        "lab" => {
            // brain -- lab <judge.rbb> <minutes> <out prefix>: the same games studied in different ways
            let j = load(&a[2]).unwrap();
            let q = Policy::new(Level::Normal);
            let pol = Policy { p: AiParams { brain: Some(j), ..q.p }, threads: Some(1), ..q };
            let t = Instant::now();
            let secs = n(3, 10.0) * 60.0;
            let base = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() << 24;
            let games: Vec<Vec<Pos>> = std::thread::scope(|sc| {
                let hs: Vec<_> = (0..threads)
                    .map(|th| {
                        let ds = &ds;
                        sc.spawn(move || {
                            let mut out = vec![];
                            let mut k = base + th;
                            while t.elapsed().as_secs_f64() < secs {
                                k += threads;
                                let mut r = Rng(k);
                                let (x, y) = (r.below(ds.len()), r.below(ds.len()));
                                out.push(train::self_play([&ds[x], &ds[y]], r.next(), &pol, 0.3));
                            }
                            out
                        })
                    })
                    .collect();
                hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
            });
            let cut = games.len() / 12;
            let test: Vec<Pos> = games[..cut].iter().flatten().cloned().collect();
            println!("{} games, {} test positions; judge itself {:?}", games.len(), test.len(), j.score(&test));
            // passes, batch, rate, keep, start from the judge?
            let ways: Vec<(f64, usize, f32, f32, bool)> = vec![
                (4.0, 512, 0.001, 0.7, true),
                (2.0, 512, 0.001, 0.7, true),
                (4.0, 512, 0.001, 0.5, true),
                (2.0, 512, 0.001, 0.5, true),
                (4.0, 512, 0.001, 0.3, true),
                (4.0, 512, 0.001, 0.85, true),
                (8.0, 512, 0.0005, 0.5, true),
                (8.0, 512, 0.001, 0.3, true),
            ];
            let next = AtomicUsize::new(0);
            std::thread::scope(|sc| {
                for _ in 0..threads {
                    sc.spawn(|| loop {
                let w = next.fetch_add(1, Ordering::Relaxed);
                let Some(&(passes, batch, rate, keep, on)) = ways.get(w) else { return };
                let t = Instant::now();
                let mut v: Vec<Pos> = vec![];
                for g in &games[cut..] { let mut g = g.clone(); if keep < 1.0 { train::temper(&mut g, j, keep); } v.extend(g); }
                let mut net = if on { j.clone() } else { Net::fresh(1) };
                let mut tr = Trainer::new(3); let mut r = Rng(5);
                let steps = (v.len() as f64 * passes / batch as f64) as usize;
                for s in 0..steps { let f = s as f32 / steps as f32;
                    let b: Vec<&Pos> = (0..batch).map(|_| &v[r.below(v.len())]).collect();
                    tr.step(&mut net, &b, rate * (1.0 - f) + rate * 0.03); }
                std::fs::write(format!("{}{w}.rbb", a[4]), net.to_bytes()).unwrap();
                println!("way {w}: passes {passes} batch {batch} rate {rate} keep {keep} from judge {on}: test {:?} train {:?} {:.0}s", net.score(&test), net.score(&v[..20000]), t.elapsed().as_secs_f64());
            });
                }
            });
        }
        "quick" => {
            // brain -- quick <a.rbb> <b.rbb|-> <games> [seed]: Normal's one-turn look-ahead with each judge
            let mk = |p: &str| {
                let q = Policy::new(Level::Normal);
                Policy { p: AiParams { brain: load(p), ..q.p }, threads: Some(1), ..q }
            };
            let (pa, pb) = (mk(&a[2]), mk(&a[3]));
            let games = n(4, 1000.0) as u64;
            let (next, win, seed, t) = (AtomicU64::new(0), AtomicU64::new(0), n(5, 1.0) as u64, Instant::now());
            std::thread::scope(|sc| {
                for _ in 0..threads {
                    sc.spawn(|| loop {
                        let k = next.fetch_add(1, Ordering::Relaxed);
                        if k >= games {
                            return;
                        }
                        let mut r = Rng(0xD0E1 ^ (seed << 32) ^ (k / 2));
                        let (x, y, s) = (r.below(ds.len()), r.below(ds.len()), r.next());
                        let me = (k % 2) as usize;
                        let mut g = Game::with_decks([ds[x].clone(), ds[y].clone()], ["A", "B"], s, None);
                        g.quiet = true;
                        let w = ai::play_out(&mut g, if me == 0 { [&pa, &pb] } else { [&pb, &pa] }, 8000);
                        if w == Some(me) {
                            win.fetch_add(1, Ordering::Relaxed);
                        }
                    });
                }
            });
            let w = win.into_inner() as f64 / games as f64;
            println!(
                "quick {} vs {}: {:.1}% ± {:.1} of {games}, {:.3} s a game per core",
                a[2],
                a[3],
                w * 100.0,
                196.0 * (w * (1.0 - w) / games as f64).sqrt(),
                t.elapsed().as_secs_f64() * threads as f64 / games as f64
            );
        }
        "duel" => {
            let mk = |p: &str, h: u32, s: usize| Policy {
                brain: load(p),
                look: (h, s),
                threads: Some(1),
                ..Policy::quick(Level::Hard)
            };
            let mut pa = mk(&a[2], n(5, 6.0) as u32, n(6, 12.0) as usize);
            let pb = if a[3] == "-" { mk(&a[3], 6, 12) } else { mk(&a[3], 2, 8) };
            // LIVE=1: A as it plays in the app (time budget) rather than the batch search
            if std::env::var("LIVE").is_ok() {
                pa = Policy { brain: pa.brain, threads: Some(2), ..Policy::new(Level::Hard) };
            }
            let games = n(4, 100.0) as u64;
            let ds = if a.get(7).is_some_and(|x| x == "top") {
                top::entries().iter().filter_map(|e| e.deck().playable().ok()).collect()
            } else {
                ds
            };
            let next = AtomicU64::new(0);
            let (win, ms) = (AtomicU64::new(0), [AtomicU64::new(0), AtomicU64::new(0)]);
            let seed = n(8, 1.0) as u64;
            std::thread::scope(|sc| {
                for _ in 0..threads {
                    sc.spawn(|| loop {
                        let k = next.fetch_add(1, Ordering::Relaxed);
                        if k >= games {
                            return;
                        }
                        // each pairing and seed twice, seats swapped
                        let mut r = Rng(0xD0E1 ^ (seed << 32) ^ (k / 2));
                        let (x, y, s) = (r.below(ds.len()), r.below(ds.len()), r.next());
                        let me = (k % 2) as usize;
                        let mut g = Game::with_decks([ds[x].clone(), ds[y].clone()], ["A", "B"], s, None);
                        g.quiet = true;
                        let mut st = 0;
                        while g.winner.is_none() && st < 8000 {
                            let who = puzzle::actor(&g);
                            let t = Instant::now();
                            if !ai::ai_step_with(&mut g, if me == 0 { [&pa, &pb] } else { [&pb, &pa] }) {
                                break;
                            }
                            ms[usize::from(who != Some(me))]
                                .fetch_add(t.elapsed().as_micros() as u64, Ordering::Relaxed);
                            st += 1;
                        }
                        if g.winner == Some(me) {
                            win.fetch_add(1, Ordering::Relaxed);
                        }
                    });
                }
            });
            let w = win.into_inner() as f64 / games as f64;
            println!(
                "{} h{} s{} vs {}: {:.1}% ± {:.1} of {games}; seconds a game {:.2} vs {:.2}",
                a[2],
                pa.look.0,
                pa.look.1,
                a[3],
                w * 100.0,
                196.0 * (w * (1.0 - w) / games as f64).sqrt(),
                ms[0].load(Ordering::Relaxed) as f64 / 1e6 / games as f64,
                ms[1].load(Ordering::Relaxed) as f64 / 1e6 / games as f64
            );
        }
        _ => {}
    }
}
