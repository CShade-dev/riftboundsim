use rb_engine::catalog::catalog;
fn main() { let c = catalog(); let mut v: Vec<String> = c.deckable().filter(|(_, x)| x.is_legend()).map(|(_, x)| x.full.clone()).collect(); v.sort(); println!("{} legends", v.len()); for l in v { println!("{l}"); } }
