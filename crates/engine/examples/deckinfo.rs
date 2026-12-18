//! Check a deck file: `cargo run --example deckinfo -- decks/foo.txt`
//! Prints the import result, CR 103 issues, and every card that still needs a script (with its text).
use rb_engine::catalog::catalog;
use rb_engine::decks;

fn main() {
    let path = std::env::args().nth(1).expect("deck file");
    let text = std::fs::read_to_string(&path).expect("read deck");
    let im = decks::import(&text).unwrap_or_else(|e| panic!("{e}"));
    let d = &im.deck;
    let cat = catalog();
    println!(
        "{} | {} | main {} runes {} bfs {} side {}",
        im.format.name(),
        d.title(),
        d.main_count(),
        d.rune_count(),
        d.bfs.len(),
        d.side.iter().map(|x| x.1).sum::<u32>()
    );
    for p in &im.problems {
        println!("PROBLEM {p}");
    }
    for i in d.validate() {
        println!("{} {}", if i.error { "ERROR" } else { "warn " }, i.msg);
    }
    if let Ok(code) = d.to_code() {
        println!("Deck code: {code}");
    }
    let side: Vec<usize> = d.side.iter().map(|x| x.0).filter(|&i| cat.cid(i).is_none()).collect();
    let main = d.unscripted();
    println!(
        "\nUnscripted: {} in the deck, {} more in the sideboard",
        main.len(),
        side.iter().filter(|i| !main.contains(i)).count()
    );
    for i in main.iter().chain(side.iter().filter(|i| !main.contains(i))) {
        let c = cat.get(*i);
        println!(
            "\n{} [{}] {} {}{} {}{}",
            c.full,
            c.key,
            c.ctype,
            c.domains.join("/"),
            c.energy.map(|e| format!(" E{e}")).unwrap_or_default(),
            c.power.map(|e| format!("P{e} ")).unwrap_or_default(),
            c.might.map(|m| format!("M{m}")).unwrap_or_default()
        );
        println!("  {}", c.text.replace('\n', "\n  "));
    }
}
