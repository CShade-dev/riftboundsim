//! Partial cards used by the meta lists, most-shared first. `cargo run --release --example metapartials`
use rb_engine::*;
use std::collections::HashMap;
fn main() {
    let mut n: HashMap<&'static str, (usize, &'static str)> = HashMap::new();
    for e in meta::entries() {
        let l = e.deck().playable().unwrap();
        let mut ids: Vec<Cid> = l.main.iter().map(|x| x.0).collect();
        ids.push(l.legend); ids.extend(l.bfs.iter().copied());
        ids.sort_by_key(|c| c.0); ids.dedup();
        for id in ids { let d = def(id); if let Some(w) = d.script.partial { n.entry(d.name).or_insert((0, w)).0 += 1; } }
    }
    let mut v: Vec<_> = n.into_iter().collect();
    v.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(a.0.cmp(b.0)));
    for (name, (k, w)) in v { println!("{k:>2}  {name} — {w}"); }
}
