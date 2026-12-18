//! Scripting plan for the meta cycle: `cargo run --example metaplan`
//! Every unscripted card across the 20 meta decks, in the order that unlocks decks fastest:
//! repeatedly take the deck that needs the fewest new scripts, and script those.
//! `--cards` prints just the card queue with its text (paste-ready for a scripting session).
use rb_engine::catalog::catalog;
use rb_engine::meta;
use std::collections::{BTreeSet, HashMap};

fn main() {
    let cat = catalog();
    let cards_only = std::env::args().any(|a| a == "--cards");
    let decks: Vec<(String, BTreeSet<usize>)> = meta::entries()
        .iter()
        .map(|m| (format!("#{} {}", m.rank, m.legend), m.deck().unscripted().into_iter().collect()))
        .collect();
    let mut uses: HashMap<usize, usize> = HashMap::new();
    for (_, s) in &decks {
        for &i in s {
            *uses.entry(i).or_default() += 1;
        }
    }
    let total: BTreeSet<usize> = decks.iter().flat_map(|d| d.1.iter().copied()).collect();
    let ready = decks.iter().filter(|d| d.1.is_empty()).count();
    if !cards_only {
        println!("{ready}/20 meta decks playable now; {} distinct cards still to script.\n", total.len());
        let mut by: Vec<_> = uses.iter().collect();
        by.sort_by(|a, b| b.1.cmp(a.1).then(cat.get(*a.0).full.cmp(&cat.get(*b.0).full)));
        println!("Most shared (one script helps several decks):");
        for (i, n) in by.iter().take(15) {
            println!("  {:>2} decks  {}", n, cat.get(**i).full);
        }
        println!();
    }
    let mut done: BTreeSet<usize> = BTreeSet::new();
    let mut left: Vec<usize> = (0..decks.len()).filter(|&k| !decks[k].1.is_empty()).collect();
    let mut step = 0;
    let mut queue = vec![];
    while !left.is_empty() {
        // fewest new cards first; ties go to the deck whose cards help the most other decks
        left.sort_by_key(|&k| {
            let new: Vec<_> = decks[k].1.difference(&done).collect();
            (new.len(), std::cmp::Reverse(new.iter().map(|i| uses[i]).sum::<usize>()))
        });
        let k = left.remove(0);
        let mut new: Vec<usize> = decks[k].1.difference(&done).copied().collect();
        new.sort_by_key(|i| std::cmp::Reverse(uses[i]));
        step += 1;
        let so_far = done.len() + new.len();
        if !cards_only {
            println!("{step:>2}. {} unlocks after {} new script(s) ({} total)", decks[k].0, new.len(), so_far);
            for i in &new {
                println!(
                    "      {} [{}]{}",
                    cat.get(*i).full,
                    cat.get(*i).ctype,
                    if uses[i] > 1 { format!("  shared by {} decks", uses[i]) } else { String::new() }
                );
            }
        }
        queue.extend(new.iter().copied());
        done.extend(new);
    }
    if cards_only {
        for (n, i) in queue.iter().enumerate() {
            let c = cat.get(*i);
            println!(
                "{:>3}. {} [{}] {} {}{}{}",
                n + 1,
                c.full,
                c.key,
                c.ctype,
                c.domains.join("/"),
                c.energy.map(|e| format!(" E{e}")).unwrap_or_default(),
                c.might.map(|m| format!(" M{m}")).unwrap_or_default()
            );
            println!("     {}", c.text.replace('\n', "\n     "));
        }
    }
}
