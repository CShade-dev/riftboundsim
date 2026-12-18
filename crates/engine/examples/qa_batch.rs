//! cargo run --example qa_batch -- dir/*.txt : one line per decklist (legend, sizes, problems, bans)
use rb_engine::catalog::catalog;
fn main() {
    let c = catalog();
    for f in std::env::args().skip(1) {
        let t = std::fs::read_to_string(&f).unwrap();
        let name = std::path::Path::new(&f).file_stem().unwrap().to_string_lossy().to_string();
        match rb_engine::decks::import(&t) {
            Ok(im) => {
                let d = im.deck;
                let errs: Vec<String> = d.validate().iter().filter(|i| i.error).map(|i| i.msg.clone()).collect();
                let bans: Vec<String> =
                    d.banned().iter().map(|(i, day)| format!("{}@{}", c.get(*i).full, day)).collect();
                let ok = im.problems.is_empty() && errs.is_empty() && bans.is_empty();
                let fp = d
                    .to_code()
                    .map(|c| {
                        format!(
                            "{:016x}",
                            c.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
                        )
                    })
                    .unwrap_or_else(|e| format!("nocode:{e}"));
                println!(
                    "{} {name} | {} | main {} side {} | fp {fp} | problems {:?} | errors {:?} | banned {:?}",
                    if ok { "OK " } else { "BAD" },
                    d.legend.map(|l| c.get(l).full.clone()).unwrap_or_default(),
                    d.main_count(),
                    d.side.iter().map(|x| x.1).sum::<u32>(),
                    im.problems,
                    errs,
                    bans
                );
            }
            Err(e) => println!("ERR {name} {e}"),
        }
    }
}
