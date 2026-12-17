//! cargo run --example qa_diff -- a.code a.txt : card-count differences between two lists
use rb_engine::catalog::catalog;
use std::collections::BTreeMap;
fn bag(f: &str) -> BTreeMap<String, i64> {
    let d = rb_engine::decks::import(&std::fs::read_to_string(f).unwrap()).unwrap().deck;
    let c = catalog();
    let mut m = BTreeMap::new();
    let mut add = |k: String, n: i64| *m.entry(k).or_insert(0) += n;
    if let Some(l) = d.legend { add(format!("L {}", c.get(l).full), 1); }
    if let Some(l) = d.champion { add(format!("C {}", c.get(l).full), 1); }
    for &(i, n) in &d.main { add(format!("M {}", c.get(i).full), n as i64); }
    for &i in &d.bfs { add(format!("B {}", c.get(i).full), 1); }
    for &(i, n) in &d.runes { add(format!("R {}", c.get(i).full), n as i64); }
    for &(i, n) in &d.side { add(format!("S {}", c.get(i).full), n as i64); }
    m
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    for pair in a.chunks(2) {
        let (x, y) = (bag(&pair[0]), bag(&pair[1]));
        let mut diffs = vec![];
        for k in x.keys().chain(y.keys()).collect::<std::collections::BTreeSet<_>>() {
            let (p, q) = (x.get(k).copied().unwrap_or(0), y.get(k).copied().unwrap_or(0));
            if p != q { diffs.push(format!("{k}: code {p} text {q}")); }
        }
        println!("{} -> {}", pair[0].rsplit('/').next().unwrap(), if diffs.is_empty() { "same".into() } else { diffs.join("; ") });
    }
}
