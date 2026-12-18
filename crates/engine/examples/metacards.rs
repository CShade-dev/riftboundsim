//! Every card in the meta-cycle decks, most-played first: `cargo run --release --example metacards`
use rb_engine::*;
use std::collections::HashMap;
fn main() {
    let mut n: HashMap<Cid, usize> = HashMap::new();
    for e in meta::entries() {
        let d = e.deck().playable().unwrap();
        for (c, k) in d.main {
            *n.entry(c).or_default() += k;
        }
        *n.entry(d.legend).or_default() += 1;
        for b in d.bfs {
            *n.entry(b).or_default() += 1;
        }
    }
    let mut v: Vec<_> = n.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(def(a.0).name.cmp(def(b.0).name)));
    for (c, k) in v {
        println!("{k}\t{}", def(c).name);
    }
}
