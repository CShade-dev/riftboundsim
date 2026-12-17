use rb_engine::ai::Level;
fn main() {
    let ekko = rb_engine::top::bundled().iter().find(|e| e.legend.starts_with("Ekko")).unwrap().deck().playable().unwrap();
    let c = rb_engine::catalog::catalog();
    let (_, g) = rb_engine::goldfish::play_game(&ekko, ekko.bfs[0], ekko.bfs[1], 2, true, Level::Normal);
    for u in &g.players[1].base { println!("base: {} owner {}", c.get(u.id.idx()).full, u.owner); }
    for u in &g.players[1].gear { println!("gear: {}", c.get(u.id.idx()).full); }
    let k = g.log.iter().position(|l| l.text.contains("Goldfish plays")).unwrap_or(0);
    for l in &g.log[k.saturating_sub(8)..(k + 2).min(g.log.len())] { println!("log: {}", l.text); }
}
