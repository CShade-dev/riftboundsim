//! Goldfish games for every bundled list: report any line where the goldfish plays something that
//! a card of yours didn't force ("ignoring its cost" or a token).
use rb_engine::*;
fn main() {
    let n: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(20);
    let mut lists: Vec<DeckList> = meta::bundled().iter().filter_map(|e| e.deck().playable().ok()).collect();
    lists.extend(top::bundled().iter().filter_map(|e| e.deck().playable().ok()));
    let mut odd = 0;
    for (k, d) in lists.iter().enumerate() {
        for seed in 0..n {
            let (bf, tb) = goldfish::battlefields(d, seed as usize);
            let (_, g) = goldfish::play_game(d, bf, tb, seed * 31 + k as u64, seed % 2 == 0, ai::Level::Normal);
            for l in g.log.iter().filter(|l| {
                l.text.starts_with("Goldfish plays")
                    || (l.text.starts_with("Goldfish") && l.text.contains("Gold token"))
            }) {
                if !l.text.contains("ignoring its cost") {
                    odd += 1;
                    if odd < 15 {
                        println!("{} seed {seed}: {}", d.name, l.text);
                    }
                }
            }
        }
    }
    println!("{odd} odd goldfish lines");
}
