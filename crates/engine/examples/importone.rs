//! Import one deck list from a file and report what happens (QA helper).
fn main() {
    let p = std::env::args().nth(1).expect("file");
    let s = std::fs::read_to_string(p).unwrap();
    let t = std::time::Instant::now();
    match rb_engine::decks::import(&s) {
        Ok(im) => {
            eprintln!("imported in {:?}: main {} side {} problems {:?}", t.elapsed(), im.deck.main.iter().map(|x| x.1).sum::<u32>(), im.deck.side.iter().map(|x| x.1).sum::<u32>(), im.problems);
            let t = std::time::Instant::now(); let v = im.deck.validate(); eprintln!("validate {:?}: {} issues", t.elapsed(), v.len());
            let t = std::time::Instant::now(); let p = im.deck.playable(); eprintln!("playable {:?}: {}", t.elapsed(), p.is_ok());
            let t = std::time::Instant::now(); let x = im.deck.to_text(); eprintln!("to_text {:?}: {} bytes", t.elapsed(), x.len());
            let t = std::time::Instant::now(); let x = im.deck.to_tts(); eprintln!("to_tts {:?}: {} bytes", t.elapsed(), x.len());
            let t = std::time::Instant::now(); let c = im.deck.to_code(); eprintln!("to_code {:?}: {:?}", t.elapsed(), c.as_ref().map(|c| c.len()));
            if let Ok(c) = c { let t = std::time::Instant::now(); let b = rb_engine::decks::import(&c); eprintln!("reimport {:?}: {}", t.elapsed(), b.is_ok()); }
        }
        Err(e) => eprintln!("refused in {:?}: {e}", t.elapsed()),
    }
}
