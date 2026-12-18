//! Headless AI-vs-AI runner: `cargo run --release --example sim -- 500 [--log]`
use rb_engine::*;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let n: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(300);
    let show = args.iter().any(|a| a == "--log");
    let (mut wins, mut none, mut turns, mut stuck) = ([0u32; 2], 0, 0u64, 0);
    for s in 1..=n {
        let decks = if s % 2 == 1 { [DeckId::Jinx, DeckId::Viktor] } else { [DeckId::Viktor, DeckId::Jinx] };
        let mut g = Game::new(decks, ["You", "Opponent"], s, None);
        let mut steps = 0;
        while g.winner.is_none() && steps < 6000 && g.turn_num < 150 {
            if !ai::ai_step(&mut g) {
                stuck += 1;
                break;
            }
            steps += 1;
        }
        match g.winner {
            Some(w) => wins[if decks[w] == DeckId::Jinx { 0 } else { 1 }] += 1,
            None => {
                none += 1;
                eprintln!("seed {s}: no winner (turn {}, steps {steps})", g.turn_num);
            }
        }
        turns += g.turn_num as u64;
        if show && s == 1 {
            for l in &g.log {
                println!("{}", l.text);
            }
        }
    }
    println!(
        "games {n}  jinx {}  viktor {}  unfinished {none}  stuck {stuck}  avg turns {:.1}",
        wins[0],
        wins[1],
        turns as f64 / n as f64
    );
    if none > 0 || stuck > 0 {
        std::process::exit(1);
    }
}
