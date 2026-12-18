//! Find goldfish games won on or before turn T for a deck and print how the points came.
use rb_engine::ai::Level;
use rb_engine::goldfish::*;
use rb_engine::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let f = a[1].to_lowercase();
    let t: u32 = a[2].parse().unwrap();
    let n: usize = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(1000);
    let d = meta::entries()
        .iter()
        .map(|e| e.deck().playable().unwrap())
        .find(|d| d.name.to_lowercase().contains(&f))
        .unwrap();
    let mut shown = 0;
    for k in 0..n {
        let (bf, obf) = battlefields(&d, k / 2);
        let (r, g) = play_game(&d, bf, obf, 1u64.wrapping_add(k as u64 * 7919), k % 2 == 0, Level::Normal);
        if r.won_turn.is_some_and(|w| w <= t) && shown < 2 {
            shown += 1;
            println!("== game {k}: won turn {:?} first {} pts {:?}", r.won_turn, r.first, r.pts);
            for l in g.log.iter() {
                let s = format!("{l:?}");
                let low = s.to_lowercase();
                if low.contains("point")
                    || low.contains("score")
                    || low.contains("conquer")
                    || low.contains("hold")
                    || low.contains("turn ")
                {
                    println!("   {}", s.chars().take(160).collect::<String>());
                }
            }
        }
    }
}
