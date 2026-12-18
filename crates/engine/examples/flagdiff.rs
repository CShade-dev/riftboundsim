//! Do two flag sets ever choose differently? Plays Normal games with flags A and counts decisions
//! where flags B would have acted otherwise.
use rb_engine::ai::{self, AiParams, Policy};
use rb_engine::*;
fn main() {
    let a: u32 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(176);
    let b: u32 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(688);
    let pa = Policy::with(AiParams { smart: a, ..AiParams::TUNED });
    let pb = Policy::with(AiParams { smart: b, ..AiParams::TUNED });
    let ds: Vec<DeckList> = meta::bundled().iter().filter_map(|e| e.deck().playable().ok()).collect();
    let (mut n, mut diff) = (0, 0);
    for seed in 0..30u64 {
        let mut g = Game::with_decks(
            [ds[seed as usize % ds.len()].clone(), ds[(seed as usize * 7 + 3) % ds.len()].clone()],
            ["A", "B"],
            seed,
            None,
        );
        for _ in 0..3000 {
            if g.winner.is_some() {
                break;
            }
            if g.pending.is_none() {
                if let Some(p) = g.priority {
                    n += 1;
                    let x = ai::ai_act_with(&g, p, &pa);
                    let y = ai::ai_act_with(&g, p, &pb);
                    if format!("{x:?}") != format!("{y:?}") {
                        diff += 1;
                        if diff <= 5 {
                            println!("{x:?}\n  vs {y:?}");
                        }
                    }
                }
            }
            if !ai::ai_step_with(&mut g, [&pa, &pa]) {
                break;
            }
        }
    }
    println!("{diff} of {n} decisions differ");
}
