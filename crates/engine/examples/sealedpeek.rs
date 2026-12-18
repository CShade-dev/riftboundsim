//! Look at a Sealed pool and the AI's build from it: `cargo run --release --example sealedpeek -- [seed] [packs]`
use rb_engine::catalog::catalog;
use rb_engine::sealed::*;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let seed: u64 = a.first().and_then(|s| s.parse().ok()).unwrap_or(1);
    let packs: usize = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(10);
    let pool = random_pool(packs, &mut Rng(seed));
    let cat = catalog();
    println!(
        "pool: {} cards, legends: {:?}",
        pool.size(),
        pool.legends().iter().map(|&l| cat.get(l).full.clone()).collect::<Vec<_>>()
    );
    println!("battlefields: {:?}", pool.battlefields().iter().map(|&l| cat.get(l).full.clone()).collect::<Vec<_>>());
    let (d, doms) = auto_build(&pool);
    println!(
        "identity {:?}, legend {:?}, champion {:?}",
        doms,
        d.legend.map(|l| cat.get(l).full.clone()),
        d.champion.map(|l| cat.get(l).full.clone())
    );
    for &(i, n) in &d.main {
        let c = cat.get(i);
        println!("  {n} {:<34} {:>2}E {:>6} {:.2}", c.full, c.energy.unwrap_or(0), c.ctype, value(i));
    }
    for &(i, n) in &d.runes {
        println!("  {n} {}", cat.get(i).full);
    }
    for x in validate(&d, &doms, &pool) {
        println!("  ! {}", x.msg);
    }
}
