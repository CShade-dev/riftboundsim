//! Lists every card whose script is marked partial, as a Markdown table grouped by set.
//! `cargo run --release --example partials`
use rb_engine::*;

fn main() {
    let cat = catalog::catalog();
    let mut rows: Vec<(String, &str, &str)> = vec![];
    for d in defs() {
        let Some(why) = d.script.partial else { continue };
        let set = cat
            .cards
            .iter()
            .find(|c| c.full == d.name)
            .and_then(|c| c.printings.first())
            .map(|p| p.split('-').next().unwrap_or("").to_string())
            .unwrap_or_default();
        rows.push((set, d.name, why));
    }
    let order = ["OGN", "OGS", "SFD", "UNL", "VEN", "RAD"];
    rows.sort_by_key(|r| (order.iter().position(|s| *s == r.0).unwrap_or(9), r.1));
    println!("{} partial cards\n\n| Set | Card | Missing |\n|---|---|---|", rows.len());
    for (s, n, w) in rows {
        println!("| {s} | {n} | {w} |");
    }
}
