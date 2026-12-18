//! Scripting progress per set: `cargo run --example coverage [--list SET]`.
//! Prints a markdown table (used for docs/SCRIPTING.md). `--list OGN` lists that set's unscripted cards.
use rb_engine::catalog::catalog;

fn main() {
    let cat = catalog();
    let args: Vec<String> = std::env::args().collect();
    let sets = ["OGN", "OGS", "SFD", "UNL", "VEN", "RAD"];
    if let Some(p) = args.iter().position(|a| a == "--list") {
        let set = args.get(p + 1).map(|s| s.to_uppercase()).unwrap_or_else(|| "OGN".into());
        for (i, c) in cat.deckable().filter(|(_, c)| c.set() == set && !c.is_rune()) {
            if cat.cid(i).is_none() {
                println!("{}  {}  ({})", c.key, c.full, c.ctype);
            }
        }
        return;
    }
    println!(
        "Card data: {} cards from {} printings, scraped {}.\n",
        cat.meta.cards, cat.meta.printings, cat.meta.scraped
    );
    println!("| Set | Cards | Scripted | Legends | Units | Spells | Gear | Battlefields |");
    println!("|---|---:|---:|---:|---:|---:|---:|---:|");
    let (mut tt, mut ts) = (0, 0);
    for set in sets {
        let v: Vec<_> = cat.deckable().filter(|(_, c)| c.set() == set && !c.is_rune()).collect();
        let s = v.iter().filter(|(i, _)| cat.cid(*i).is_some()).count();
        let by = |t: &str| {
            let all = v.iter().filter(|(_, c)| c.ctype == t).count();
            let ok = v.iter().filter(|(i, c)| c.ctype == t && cat.cid(*i).is_some()).count();
            format!("{ok}/{all}")
        };
        println!(
            "| {set} | {} | {s} | {} | {} | {} | {} | {} |",
            v.len(),
            by("Legend"),
            by("Unit"),
            by("Spell"),
            by("Gear"),
            by("Battlefield")
        );
        tt += v.len();
        ts += s;
    }
    println!("| **All** | **{tt}** | **{ts}** | | | | | |");
}
