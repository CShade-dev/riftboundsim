use rb_engine::catalog::catalog;
fn main() {
    let code = std::env::args().nth(1).unwrap();
    match rb_engine::decks::import(&code) {
        Ok(im) => {
            let d = im.deck;
            let c = catalog();
            println!("legend: {:?}", d.legend.map(|l| c.get(l).full.clone()));
            println!("champion: {:?}", d.champion.map(|l| c.get(l).full.clone()));
            println!(
                "main {} · bfs {:?} · runes {:?} · side {}",
                d.main_count(),
                d.bfs.iter().map(|&b| c.get(b).full.clone()).collect::<Vec<_>>(),
                d.runes.iter().map(|&(r, n)| format!("{n} {}", c.get(r).full)).collect::<Vec<_>>(),
                d.side.iter().map(|x| x.1).sum::<u32>()
            );
            for (i, n) in d.main.iter().take(12) {
                println!("  {n} {}", c.get(*i).full);
            }
            println!("problems: {:?}", im.problems);
            println!("issues: {:?}", d.validate().iter().map(|i| (i.error, i.msg.clone())).collect::<Vec<_>>());
        }
        Err(e) => println!("ERROR: {e}"),
    }
}
