//! Can the move grades be trusted? Three checks:
//! 1. puzzles: the winning line's moves should grade well, ending the turn instead should not;
//! 2. levels: the better AI should score the higher accuracy;
//! 3. a second opinion: the same games judged again in other worlds should say the same.
//!
//! `cargo run --release --example gradecheck -- [games per level] [puzzles] [threads] [games judged twice]`

// the app's allocator (see crates/desktop/src/lib.rs): about twice as fast for AI games
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use rb_engine::ai::{self, Level, Policy};
use rb_engine::grade::{self as gr, Depth, Grade, Judged, Shared};
use rb_engine::replay::{Input, Replay};
use rb_engine::*;
use std::time::Instant;

fn judged(states: &[Game], inputs: &[Input], d: &Depth, threads: usize) -> Vec<Judged> {
    let sh = Shared::default();
    gr::run(states, inputs, 0, d, threads, &sh);
    let v = sh.judged.lock().unwrap().clone();
    v
}
fn table(title: &str, v: &[Judged]) {
    let n = v.iter().filter(|x| x.grade != Grade::Forced).count().max(1);
    print!("{title:<10}{n:>6} decisions ");
    for g in Grade::ALL {
        let c = v.iter().filter(|x| x.grade == g).count();
        print!(" {} {:.1}%", g.name(), c as f32 * 100.0 / n as f32);
    }
    println!();
}

fn main() {
    let arg = |i: usize, d: usize| std::env::args().nth(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let (n, np, threads, twice) = (arg(1, 6), arg(2, 40), arg(3, 2), arg(4, 4));
    let d = Depth::default();
    let never = || false;

    // ---- puzzles
    let ps: Vec<_> = puzzle::bundle().puzzles.iter().filter(|p| p.turns == 1).collect();
    let step = (ps.len() / np.max(1)).max(1);
    let (mut line, mut end) = (vec![], vec![]);
    let t = Instant::now();
    for p in ps.iter().step_by(step).take(np) {
        let Ok(g) = p.position() else { continue };
        let mut states = vec![g.clone()];
        let mut c = g.clone();
        for i in &p.solution {
            if !puzzle::apply(&mut c, i) {
                break;
            }
            states.push(c.clone());
        }
        let idx: Vec<usize> =
            (0..p.solution.len().min(states.len())).filter(|&i| p.solution[i].player() == p.me).collect();
        gr::judge_turn(&states, &p.solution, &idx, &d, &never, &mut |j| line.extend(j));
        let quit = [Input::Act { p: p.me, a: Action::EndTurn }];
        if g.is_open_main(p.me) {
            end.extend(gr::judge(&states[..1], &quit, 0, &[], &d, &never).map(|x| x.0));
            if std::env::var("GC_SHOW").is_ok() {
                if let Some(x) = end.last().filter(|x: &&Judged| !x.grade.is_bad()) {
                    let pts = (g.players[p.me].points, g.players[1 - p.me].points);
                    println!(
                        "  {} depth {} {pts:?} {:?} {:.2} vs {:.2} {:?}",
                        p.id, p.depth, x.grade, x.played, x.other, x.alt
                    );
                }
            }
        }
    }
    println!("puzzles ({:.0} s)", t.elapsed().as_secs_f32());
    table(" solution", &line);
    table(" gave up", &end);

    // ---- levels
    let opps = theory::opponents();
    let mut keep = vec![];
    for lv in Level::ALL {
        let pol = Policy { threads: Some(1), ..Policy::quick(lv) };
        let mut all = vec![];
        let (mut acc, mut won, mut lost) = (vec![], vec![], vec![]);
        let (mut secs, mut inputs) = (0.0, 0);
        for k in 0..n {
            let (a, b) = (&opps[k * 3 % opps.len()].2, &opps[(k * 7 + 4) % opps.len()].2);
            let mut r = Replay::new(&[a.clone(), b.clone()], ["A", "B"], 90 + k as u64, Some(k % 2), 0);
            let mut g = r.start().unwrap();
            while g.winner.is_none() && g.turn_num < 80 && ai::ai_step_with(&mut g, [&pol, &pol]) {}
            r.finish(&g);
            let states = r.states().unwrap().0;
            let t = Instant::now();
            let v = judged(&states, &r.inputs, &d, threads);
            secs += t.elapsed().as_secs_f32();
            inputs += r.inputs.len();
            for pi in 0..2 {
                if let Some(x) = gr::accuracy(&v, pi) {
                    acc.push(x);
                    if g.winner == Some(pi) { &mut won } else { &mut lost }.push(x);
                }
            }
            if lv == Level::Normal && k < twice {
                keep.push((states, r.inputs.clone(), v.clone()));
            }
            all.extend(v);
        }
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len().max(1) as f32;
        table(lv.name(), &all);
        println!(
            "          accuracy {:.1} (winners {:.1}, losers {:.1}) · {:.1} s a game on {threads} threads, {} inputs",
            mean(&acc),
            mean(&won),
            mean(&lost),
            secs / n as f32,
            inputs / n.max(1)
        );
    }

    // ---- a second opinion
    let d2 = Depth { salt: 0xABCD_1234, ..d };
    let (mut both, mut only, mut neither, mut off, mut m) = (0, 0, 0, 0.0, 0);
    let (mut spec, mut spec2) = (0, 0);
    for (states, inputs, v) in &keep {
        let w = judged(states, inputs, &d2, threads);
        for (a, b) in v.iter().zip(&w).filter(|(a, _)| a.grade != Grade::Forced) {
            match (a.grade.is_bad(), b.grade.is_bad()) {
                (true, true) => both += 1,
                (false, false) => neither += 1,
                _ => only += 1,
            }
            if a.grade.is_special() {
                spec += 1;
                spec2 += usize::from(b.grade.is_special() || b.grade == Grade::Best);
            }
            off += (a.loss - b.loss).abs();
            m += 1;
        }
    }
    println!(
        "second opinion: both bad {both}, only one {only}, neither {neither}; loss differs by {:.3} on average; of {spec} special moves {spec2} were special or best again",
        off / m.max(1) as f32
    );
    if std::env::var("GC_SHOW").is_ok() {
        for (states, inputs, v) in &keep {
            for x in v.iter().filter(|x| x.grade.is_bad() || x.grade.is_special()) {
                println!(
                    "t{} p{} {:?} {:.2} vs {:.2} loss {:.2} n{}: {:?}  ALT {:?}",
                    states[x.at].turn_num, x.pi, x.grade, x.played, x.other, x.loss, x.worlds, inputs[x.at], x.alt
                );
            }
        }
    }
}
