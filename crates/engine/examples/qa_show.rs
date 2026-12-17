fn main() {
    let t = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    let d = rb_engine::decks::import(t.trim()).unwrap().deck;
    println!("{}", d.to_text());
    let c = rb_engine::catalog::catalog();
    for (i, _) in d.main_with_champion() { let x = c.get(i); println!("{} :: {}", x.full, x.text); }
}
