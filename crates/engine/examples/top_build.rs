//! Builds decks/top/manifest.json from candidate lists, best first per legend:
//! cargo run --release --example top_build -- cands.json > decks/top/manifest.json
//! Each candidate: {file, kind, title, player, event, date, url, detail}; `file` holds a deck code or
//! a text list. The first legal candidate for each legend wins; every legend must get one.
use rb_engine::top::{self, TopDeck};
use serde_json::Value;
fn main() {
    let cands: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(std::env::args().nth(1).expect("cands.json")).unwrap()).unwrap();
    let mut picked: Vec<TopDeck> = vec![];
    for c in &cands {
        let s = |k: &str| c[k].as_str().unwrap_or("").to_string();
        let text = std::fs::read_to_string(s("file")).unwrap();
        let Ok(im) = rb_engine::decks::import(text.trim()) else {
            eprintln!("skip (doesn't import): {}", s("file"));
            continue;
        };
        let d = im.deck;
        let Some(l) = d.legend.map(|l| rb_engine::catalog::catalog().get(l).full.clone()) else { continue };
        if picked.iter().any(|p| p.legend == l) {
            continue;
        }
        if !im.problems.is_empty() || !top::legal(&d) {
            eprintln!("skip (not legal): {l} from {}", s("event"));
            continue;
        }
        picked.push(TopDeck {
            legend: l,
            kind: s("kind"),
            title: top::plain(&s("title")),
            player: s("player"),
            event: s("event"),
            date: s("date"),
            detail: s("detail"),
            url: s("url"),
            code: d.to_code().unwrap(),
        });
    }
    picked.sort_by(|a, b| a.legend.cmp(&b.legend));
    let missing: Vec<String> =
        top::all_legends().into_iter().filter(|l| !picked.iter().any(|p| &p.legend == l)).collect();
    assert!(missing.is_empty(), "no list for {missing:?}");
    let best = picked.iter().filter(|p| p.best_of()).count();
    eprintln!("{} legends: {best} best-of, {} community", picked.len(), picked.len() - best);
    let out = serde_json::json!({
        "note": "Top deck for every legend. kind=best-of: the newest Best-of from Riot's Top Decks articles (playriftbound.com) that is still legal after the Nov 23 2026 bans (older events were checked in turn when the newest list uses a now-banned card). kind=community: no legal Best-of exists, so this is the most-viewed legal post-ban list among Piltover Archive's trending decks. Every list imports as a legal deck with no Standard-banned card (crates/engine/src/top.rs tests).",
        "pulled": "2026-12-04",
        "decks": picked,
    });
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
}
