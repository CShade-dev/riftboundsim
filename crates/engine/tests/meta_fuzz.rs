//! Meta proposals from random tournament lists (meta lists with cards swapped, starters,
//! repeats, odd placings): never panics, and what comes out is always installable.
use rb_engine::catalog::catalog;
use rb_engine::decks::{self, Deck};
use rb_engine::meta::{self, place_weight, propose, WebList};

struct R(u64);
impl R {
    fn n(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.n() % n.max(1) as u64) as usize
    }
}

#[test]
fn proposals_from_random_lists_are_always_installable() {
    let n: usize = std::env::var("QA_META_N").ok().and_then(|v| v.parse().ok()).unwrap_or(300);
    let cat = catalog();
    let pool: Vec<usize> = cat
        .deckable()
        .map(|(i, _)| i)
        .filter(|&i| !cat.get(i).is_legend() && !cat.get(i).is_battlefield() && !cat.get(i).is_rune())
        .collect();
    let base: Vec<Deck> = meta::bundled()
        .iter()
        .map(|e| e.deck())
        .chain(
            [rb_engine::cards::DeckId::Jinx, rb_engine::cards::DeckId::Viktor]
                .iter()
                .map(|d| Deck::from_list(&d.list())),
        )
        .collect();
    let places = ["1st", "2nd", "3rd", "4th", "Top4", "Top8", "Top16", "Top32", "Top64", "Best of", "", "9th", "weird"];
    let mut r = R(0x9e3779b97f4a7c15);
    for round in 0..n {
        let mut lists = vec![];
        for j in 0..r.below(60) {
            let mut d = base[r.below(base.len())].clone();
            // mutate: swap some cards for random ones (often illegal), change counts, drop battlefields
            for _ in 0..r.below(4) {
                if !d.main.is_empty() {
                    let k = r.below(d.main.len());
                    match r.below(4) {
                        0 => d.main[k].0 = pool[r.below(pool.len())],
                        1 => d.main[k].1 = r.below(5) as u32,
                        2 => {
                            d.main.remove(k);
                        }
                        _ => {}
                    }
                }
            }
            if r.below(10) == 0 {
                d.bfs.truncate(r.below(3));
            }
            if r.below(15) == 0 {
                d.legend = None;
            }
            lists.push(WebList {
                title: format!("list {round}-{j}"),
                url: format!("u{j}"),
                place: places[r.below(places.len())].into(),
                deck: d,
                source: ["riftdecks.com", "Piltover Archive", ""][j % 3].into(),
            });
        }
        let top = 1 + r.below(25);
        let p = propose(&lists, top);
        assert!(p.len() <= top);
        let mut seen = std::collections::HashSet::new();
        for (k, x) in p.iter().enumerate() {
            assert_eq!(x.entry.rank as usize, k + 1);
            assert!(seen.insert(x.entry.legend.clone()), "legend twice: {}", x.entry.legend);
            let im = decks::import(&x.entry.code).expect("its code imports");
            assert!(
                !im.deck.validate().iter().any(|i| i.error) && im.deck.banned().is_empty(),
                "{} isn't legal",
                x.entry.legend
            );
            if k > 0 {
                assert!(p[k - 1].weight >= x.weight);
            }
            // the legend's lists, and the pick among them
            let mine: Vec<&WebList> = lists
                .iter()
                .filter(|w| {
                    w.deck.legend.is_some()
                        && !w.deck.validate().iter().any(|i| i.error)
                        && w.deck.banned().is_empty()
                        && w.deck.to_code().is_ok()
                        && x.entry.code == w.deck.to_code().unwrap()
                })
                .collect();
            assert!(!mine.is_empty(), "the pick is one of the lists");
            let w: f32 = lists
                .iter()
                .filter(|w| {
                    w.deck.legend.is_some()
                        && !w.deck.validate().iter().any(|i| i.error)
                        && w.deck.banned().is_empty()
                        && w.deck.to_code().is_ok()
                        && cat
                            .get(w.deck.legend.unwrap())
                            .champion_tag()
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| cat.get(w.deck.legend.unwrap()).name.clone())
                            == x.entry.legend
                })
                .map(|w| place_weight(&w.place))
                .sum();
            assert!((w - x.weight).abs() < 1e-3, "{}: weight {} vs {}", x.entry.legend, x.weight, w);
        }
        // installs cleanly when there's anything to install
        if !p.is_empty() && round % 25 == 0 {
            meta::install(p.iter().map(|x| x.entry.clone()).collect()).unwrap();
            meta::uninstall();
        }
    }
}
