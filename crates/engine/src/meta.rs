//! The AI's meta gauntlet: the best list for each of the top 20 legends
//! (`decks/meta/manifest.json`, bundled into the binary), plus the shuffled cycle that
//! picks the next opponent deck.

use crate::decks::{self, Deck};
use serde::{Deserialize, Serialize};
use std::sync::{OnceLock, RwLock};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct MetaEntry {
    pub rank: u32,
    pub legend: String,
    pub tier: u32,
    pub title: String,
    #[serde(default)]
    pub author: String,
    /// "event" (tournament placing), "community" (untested post-ban list) or "web" (a
    /// riftdecks.com list with no placing given)
    pub kind: String,
    #[serde(default)]
    pub event: String,
    #[serde(default)]
    pub url: String,
    pub code: String,
}

impl MetaEntry {
    pub fn proven(&self) -> bool {
        self.kind == "event"
    }
    pub fn deck(&self) -> Deck {
        let mut d = decks::import(&self.code).expect("bundled meta deck code").deck;
        d.name = format!("Meta #{} {}", self.rank, self.legend);
        d
    }
    /// One line for menus: who made it and where it's from.
    pub fn provenance(&self) -> String {
        let by = if self.author.is_empty() { String::new() } else { format!(" by {}", self.author) };
        if self.proven() {
            format!("{}{by} ({})", self.title, self.event)
        } else if self.kind == "web" {
            format!("{}{by} ({}, no placing listed)", self.title, host(&self.url))
        } else {
            format!("{}{by} (community list, untested post-ban)", self.title)
        }
    }
}

#[derive(Deserialize)]
struct Manifest {
    decks: Vec<MetaEntry>,
}

/// The meta decks in use: an installed update if there is one, else the bundled list.
pub fn entries() -> &'static [MetaEntry] {
    OVERRIDE.read().unwrap_or_else(|e| e.into_inner()).unwrap_or_else(bundled)
}

static OVERRIDE: RwLock<Option<&'static [MetaEntry]>> = RwLock::new(None);
/// Use these decks instead of the bundled ones (ranked 1..; their codes must import). The old
/// list stays valid for anyone still holding it (updates are rare, so it's simply kept).
pub fn install(mut v: Vec<MetaEntry>) -> Result<(), String> {
    if v.is_empty() {
        return Err("No decks".into());
    }
    for e in &v {
        decks::import(&e.code).map_err(|err| format!("{}: {err}", e.legend))?;
    }
    v.sort_by_key(|e| e.rank);
    *OVERRIDE.write().unwrap_or_else(|e| e.into_inner()) = Some(Box::leak(v.into_boxed_slice()));
    Ok(())
}
/// Back to the bundled decks.
pub fn uninstall() {
    *OVERRIDE.write().unwrap_or_else(|e| e.into_inner()) = None;
}
pub fn is_updated() -> bool {
    OVERRIDE.read().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// The decks bundled with the app.
pub fn bundled() -> &'static [MetaEntry] {
    static M: OnceLock<Vec<MetaEntry>> = OnceLock::new();
    M.get_or_init(|| {
        let m: Manifest =
            crate::content::get().and_then(|o| o.meta).and_then(|s| serde_json::from_str(s).ok()).unwrap_or_else(
                || serde_json::from_str(include_str!("../../../decks/meta/manifest.json")).expect("meta manifest"),
            );
        let mut v = m.decks;
        // (live content could name a card this build doesn't have: such a deck is left out, not fatal)
        v.retain(|e| crate::decks::import(&e.code).is_ok());
        v.sort_by_key(|e| e.rank);
        v
    })
}

// ============================================================================ updating

/// A tournament list from the web, already imported.
#[derive(Clone, Debug)]
pub struct WebList {
    pub title: String,
    pub url: String,
    /** "1st", "Top8", "Best of"... or empty */
    pub place: String,
    pub deck: Deck,
    /** the site, for the entry's event line ("riftdecks.com") */
    pub source: String,
}

/// "riftdecks.com" from a link.
fn host(url: &str) -> String {
    url.split('/').nth(2).unwrap_or("the web").trim_start_matches("www.").to_string()
}

/// How much a placing counts toward a legend's standing.
pub fn place_weight(place: &str) -> f32 {
    // "Best of": the best-finishing list of its legend at an event (a placing isn't given)
    match place {
        "1st" => 8.0,
        "2nd" => 6.0,
        "3rd" | "4th" | "Top4" => 5.0,
        "Top8" => 3.0,
        "Top16" => 2.0,
        "Top32" | "Best of" => 1.5,
        _ => 1.0,
    }
}

/// One legend in a proposed meta.
#[derive(Clone, Debug)]
pub struct Pick {
    pub entry: MetaEntry,
    /// placings summed over this legend's lists, and how many lists there were
    pub weight: f32,
    pub lists: usize,
    /// cards in the chosen list that aren't scripted yet
    pub unscripted: usize,
    /// rank in the meta in use now, if the legend is in it
    pub was: Option<u32>,
}

/// The legend's short name ("Kai'Sa" from "Kai'Sa, Daughter of the Void").
fn legend_name(d: &Deck) -> Option<String> {
    let c = crate::catalog::catalog().get(d.legend?);
    Some(c.champion_tag().map(|s| s.to_string()).unwrap_or_else(|| c.name.clone()))
}

/// A proposed meta from tournament lists: legends ranked by their placings (first place 8,
/// second 6, top 4 5, top 8 3, top 16 2, top 32 1.5, anything else 1), the top `n`, each with
/// its best-placed legal list (a fully scripted one when there is one, the first listed on a
/// tie). Lists that break a construction rule or use a banned card are skipped.
pub fn propose(lists: &[WebList], n: usize) -> Vec<Pick> {
    use std::collections::HashMap;
    let now = entries();
    let mut by: HashMap<String, Vec<&WebList>> = HashMap::new();
    let mut order: Vec<String> = vec![];
    for w in lists {
        // bans are only a warning in validate(), so they're checked here
        if w.deck.validate().iter().any(|i| i.error) || !w.deck.banned().is_empty() || w.deck.to_code().is_err() {
            continue;
        }
        let Some(l) = legend_name(&w.deck) else { continue };
        if !by.contains_key(&l) {
            order.push(l.clone());
        }
        by.entry(l).or_default().push(w);
    }
    let mut legends: Vec<(String, f32)> =
        order.iter().map(|l| (l.clone(), by[l].iter().map(|w| place_weight(&w.place)).sum())).collect();
    // heavier first; ties keep the order the lists came in
    legends.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    legends.truncate(n);
    let top = legends.first().map_or(1.0, |x| x.1).max(1.0);
    legends
        .iter()
        .enumerate()
        .map(|(k, (l, wsum))| {
            let ws = &by[l];
            let best = ws
                .iter()
                .max_by(|a, b| {
                    let key = |w: &WebList| (w.deck.unscripted().is_empty(), place_weight(&w.place));
                    let (x, y) = (key(a), key(b));
                    x.0.cmp(&y.0).then(x.1.partial_cmp(&y.1).unwrap()).then(std::cmp::Ordering::Greater)
                    // first listed wins ties
                })
                .unwrap();
            let tier = if *wsum >= top * 0.5 {
                1
            } else if *wsum >= top * 0.2 {
                2
            } else {
                3
            };
            let placed = !best.place.is_empty();
            let entry = MetaEntry {
                rank: k as u32 + 1,
                legend: l.clone(),
                tier,
                title: best.title.clone(),
                author: String::new(),
                kind: if placed { "event".into() } else { "web".into() },
                event: if placed {
                    format!(
                        "{}, {}",
                        best.place,
                        if best.source.is_empty() { host(&best.url) } else { best.source.clone() }
                    )
                } else {
                    String::new()
                },
                url: best.url.clone(),
                code: best.deck.to_code().unwrap_or_default(),
            };
            Pick {
                entry,
                weight: *wsum,
                lists: ws.len(),
                unscripted: best.deck.unscripted().len(),
                was: now.iter().find(|e| e.legend == *l).map(|e| e.rank),
            }
        })
        .collect()
}

/// Shuffled cycle: every deck once in random order, then reshuffle; the first deck of a new
/// round is never the one just played.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Cycle {
    /// decks still to come this round (indices into `entries()`), next first
    pub bag: Vec<usize>,
    pub last: Option<usize>,
    pub round: u32,
}

impl Cycle {
    /// Pick the next deck out of `n` and remember it. `seed` drives the shuffle.
    pub fn next(&mut self, n: usize, seed: u64) -> usize {
        self.bag.retain(|&i| i < n);
        if self.bag.is_empty() {
            let mut s = seed | 1;
            let mut rnd = move || {
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                s
            };
            let mut b: Vec<usize> = (0..n).collect();
            for i in (1..n).rev() {
                let j = (rnd() % (i as u64 + 1)) as usize;
                b.swap(i, j);
            }
            if n > 1 && Some(b[0]) == self.last {
                let j = 1 + (rnd() % (n as u64 - 1)) as usize;
                b.swap(0, j);
            }
            self.bag = b;
            self.round += 1;
        }
        let i = self.bag.remove(0);
        self.last = Some(i);
        i
    }
    pub fn played_this_round(&self, n: usize) -> usize {
        if self.bag.is_empty() {
            n
        } else {
            n - self.bag.len()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn web(k: usize, place: &str) -> WebList {
        let e = &bundled()[k];
        WebList {
            title: format!("{} list", e.legend),
            url: format!("https://riftdecks.com/u{k}"),
            place: place.into(),
            deck: e.deck(),
            source: "riftdecks.com".into(),
        }
    }
    #[test]
    fn a_proposal_ranks_legends_by_their_placings() {
        let mut lists = vec![web(5, "Top8"), web(2, "1st"), web(5, "1st"), web(9, ""), web(2, "Top16")];
        // a list that breaks a rule is skipped
        let mut bad = web(7, "1st");
        bad.deck.main.truncate(3);
        lists.push(bad);

        let p = propose(&lists, 20);
        let names: Vec<&str> = p.iter().map(|x| x.entry.legend.as_str()).collect();
        assert_eq!(
            names,
            vec![bundled()[5].legend.as_str(), bundled()[2].legend.as_str(), bundled()[9].legend.as_str()]
        );
        assert_eq!((p[0].weight, p[0].lists, p[0].entry.rank, p[0].entry.tier), (11.0, 2, 1, 1));
        assert_eq!(p[0].entry.url, "https://riftdecks.com/u5");
        assert_eq!(p[0].entry.event, "1st, riftdecks.com");
        assert_eq!(p[2].entry.kind, "web");
        assert_eq!(p[2].entry.tier, 3);
        assert!(p.iter().all(|x| x.was.is_some() && decks::import(&x.entry.code).is_ok()));
        assert!(p[2].entry.provenance().contains("no placing"));
        assert_eq!(propose(&lists, 1).len(), 1);
    }
    #[test]
    fn a_list_whose_only_problem_is_a_ban_is_left_out() {
        let cat = crate::catalog::catalog();
        let banned: Vec<usize> =
            cat.deckable().map(|(i, _)| i).filter(|&i| crate::bans::banned_since(&cat.get(i).full).is_some()).collect();
        assert!(!banned.is_empty());
        // a meta list with one card swapped for a banned card it could otherwise play
        let mut found = None;
        'o: for k in 0..bundled().len() {
            for &b in &banned {
                let mut w = web(k, "1st");
                w.deck.main[0].0 = b;
                if !w.deck.validate().iter().any(|i| i.error) {
                    found = Some(w);
                    break 'o;
                }
            }
        }
        let w = found.expect("some banned card fits some meta list");
        assert!(!w.deck.banned().is_empty());
        assert!(propose(&[w], 20).is_empty());
    }
    #[test]
    fn installing_a_meta_swaps_it_in_and_out() {
        let mut v: Vec<MetaEntry> = bundled().to_vec();
        v.reverse();
        install(v).unwrap();
        assert!(is_updated());
        assert_eq!(entries(), bundled(), "sorted by rank on the way in");
        let mut bad = bundled().to_vec();
        bad[0].code = "nope".into();
        assert!(install(bad).is_err());
        uninstall();
        assert!(!is_updated());
    }
    #[test]
    fn manifest_has_20_legal_decks_one_per_legend() {
        let e = entries();
        assert_eq!(e.len(), 20);
        let mut legends = std::collections::HashSet::new();
        for m in e {
            let d = m.deck();
            let errs: Vec<_> = d.validate().into_iter().filter(|i| i.error).map(|i| i.msg).collect();
            assert!(errs.is_empty(), "{}: {errs:?}", m.legend);
            assert!(d.banned().is_empty(), "{} uses a banned card", m.legend);
            assert!(legends.insert(d.legend), "two lists for {}", m.legend);
        }
    }
    #[test]
    fn cycle_covers_every_deck_and_never_repeats_back_to_back() {
        let mut c = Cycle::default();
        let mut prev = None;
        for round in 0..50u64 {
            let mut seen = [false; 20];
            for k in 0..20 {
                let i = c.next(20, round * 977 + k);
                assert!(!seen[i], "deck twice in one round");
                assert_ne!(Some(i), prev, "back-to-back repeat");
                seen[i] = true;
                prev = Some(i);
            }
        }
        assert_eq!(c.round, 50);
    }
}
