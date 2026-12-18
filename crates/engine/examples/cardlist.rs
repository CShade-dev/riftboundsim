//! List cards for deckbuilding: `cargo run --release --example cardlist -- Mind,Chaos [text-filter]`
//! Prints scripted, Standard-legal cards within the domains: code, type, cost, might, name, text.
use rb_engine::catalog::catalog;
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let doms: Vec<String> = args.first().map(|s| s.split(',').map(|x| x.to_string()).collect()).unwrap_or_default();
    let filt = args.get(1).cloned().unwrap_or_default();
    let cat = catalog();
    for (i, c) in cat.deckable() {
        if c.is_rune() || c.is_legend() {
            continue;
        }
        if cat.cid(i).is_none() || rb_engine::bans::banned_since(&c.full).is_some() {
            continue;
        }
        if !c.domains.iter().all(|d| doms.contains(d)) {
            continue;
        }
        if !filt.is_empty() && !c.text.contains(&filt) && !c.full.contains(&filt) {
            continue;
        }
        println!(
            "{} | {} | {}e{} | {} | {} | {}",
            c.key,
            c.ctype,
            c.energy.unwrap_or(0),
            c.power.map(|p| format!("+{p}p")).unwrap_or_default(),
            c.might.map(|m| m.to_string()).unwrap_or_default(),
            c.full,
            c.text.replace('\n', " ")
        );
    }
}
