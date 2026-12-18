//! A made-up collection export for screenshots and manual tests: most of the meta decks' cards,
//! some short a copy, in a few list shapes, plus a line that isn't a card.
use rb_engine::catalog::catalog;
use rb_engine::*;
fn main() {
    let cat = catalog();
    let mut seen = std::collections::HashMap::<usize, u32>::new();
    for (k, e) in meta::entries().iter().enumerate() {
        let d = e.deck();
        for (i, n) in
            d.main_with_champion().into_iter().chain(d.bfs.iter().map(|&b| (b, 1))).chain(d.legend.map(|l| (l, 1)))
        {
            let n = if k % 3 == 0 { n.saturating_sub(1) } else { n };
            let e = seen.entry(i).or_default();
            *e = (*e).max(n);
        }
    }
    println!("All My Cards");
    let mut v: Vec<_> = seen.into_iter().filter(|x| x.1 > 0).collect();
    v.sort();
    for (j, (i, n)) in v.into_iter().enumerate() {
        let c = cat.get(i);
        match j % 3 {
            0 => println!("{n} {}", c.full),
            1 => println!("{} ({}) x{n}", c.full, c.key),
            _ => println!("{n}x {}", c.key),
        }
    }
    println!("Mystery Promo Card x1");
}
