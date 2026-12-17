use rb_engine::catalog::catalog;
fn main() {
    let t = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    match rb_engine::decks::import(&t) {
        Ok(im) => { let d = im.deck; let c = catalog();
            println!("legend {:?} champion {:?} main {} bfs {} runes {} side {}", d.legend.map(|l| c.get(l).full.clone()), d.champion.map(|l| c.get(l).full.clone()), d.main_count(), d.bfs.len(), d.rune_count(), d.side.iter().map(|x| x.1).sum::<u32>());
            println!("problems {:?}", im.problems); println!("issues {:?}", d.validate().iter().map(|i| (i.error, i.msg.clone())).collect::<Vec<_>>()); println!("banned {:?}", d.banned()); println!("unscripted {}", d.unscripted().len()); }
        Err(e) => println!("ERR {e}"),
    }
}
