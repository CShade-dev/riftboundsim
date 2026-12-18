//! Top decks: one list for every legend. For each legend it's the newest Best-of from Riot's
//! "Top Decks" articles (playriftbound.com) that's still legal after the latest bans; a legend
//! with no such list gets the most-viewed legal community list from Piltover Archive instead,
//! marked as a community list. The pull is bundled (`decks/top/manifest.json`); a re-pull from the
//! app can be installed over it, like a meta update.

use crate::catalog::catalog;
use crate::decks::{self, Deck};
use serde::{Deserialize, Serialize};
use std::sync::{OnceLock, RwLock};

pub const BEST_OF: &str = "best-of";
pub const COMMUNITY: &str = "community";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct TopDeck {
    /// the legend's full name ("Kai'Sa, Daughter of the Void")
    pub legend: String,
    /// `BEST_OF` (Riot's best finisher with this legend at an event) or `COMMUNITY`
    pub kind: String,
    pub title: String,
    /// who played it (best-of) or wrote it (community)
    #[serde(default)]
    pub player: String,
    /// "RQ Los Angeles", "European Championship (Stuttgart)", "Piltover Archive"
    #[serde(default)]
    pub event: String,
    /// when the article came out, or when the community list was read (YYYY-MM-DD)
    #[serde(default)]
    pub date: String,
    /// "Legend rank 1 of 79 · #3 overall", "9.2k views · updated 6 hours ago"
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub url: String,
    pub code: String,
}

impl TopDeck {
    pub fn best_of(&self) -> bool {
        self.kind == BEST_OF
    }
    /// "Kai'Sa"; both Master Yis keep their titles so they stay apart.
    pub fn short(&self) -> String {
        let name = self.legend.split(", ").next().unwrap_or(&self.legend);
        let shared =
            catalog().deckable().filter(|(_, c)| c.is_legend() && c.full.split(", ").next() == Some(name)).count() > 1;
        if shared {
            format!("{name} ({})", self.legend.split(", ").nth(1).unwrap_or(""))
        } else {
            name.to_string()
        }
    }
    pub fn deck(&self) -> Deck {
        let mut d = decks::import(&self.code).expect("top deck code").deck;
        d.name = format!("Top: {}", self.short());
        d
    }
    /// "Nov 2026"
    pub fn month(&self) -> String {
        let mut it = self.date.split('-');
        let (Some(y), Some(m)) = (it.next(), it.next().and_then(|m| m.parse::<usize>().ok())) else {
            return String::new();
        };
        let names = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
        names.get(m.wrapping_sub(1)).map(|n| format!("{n} {y}")).unwrap_or_default()
    }
    /// One line for the library: where the list is from.
    pub fn provenance(&self) -> String {
        let when = self.month();
        if self.best_of() {
            let mut s = format!("Best-of at {}", self.event);
            if !when.is_empty() {
                s += &format!(" ({when})");
            }
            if !self.player.is_empty() {
                s += &format!(" · {}", self.player);
            }
            if !self.detail.is_empty() {
                s += &format!(" · {}", self.detail);
            }
            s
        } else {
            let by = if self.player.is_empty() { String::new() } else { format!(" by {}", self.player) };
            format!(
                "Community list: {}{by} ({}{})",
                self.title,
                self.event,
                if self.detail.is_empty() { String::new() } else { format!(", {}", self.detail) }
            )
        }
    }
}

#[derive(Deserialize)]
struct Manifest {
    decks: Vec<TopDeck>,
}

static OVERRIDE: RwLock<Option<&'static [TopDeck]>> = RwLock::new(None);

/// The top decks in use: an installed re-pull if there is one, else the bundled pull.
pub fn entries() -> &'static [TopDeck] {
    OVERRIDE.read().unwrap_or_else(|e| e.into_inner()).unwrap_or_else(bundled)
}

/// Use these instead of the bundled ones (their codes must import). Kept sorted by legend.
pub fn install(mut v: Vec<TopDeck>) -> Result<(), String> {
    if v.is_empty() {
        return Err("No decks".into());
    }
    for e in &v {
        decks::import(&e.code).map_err(|err| format!("{}: {err}", e.legend))?;
    }
    v.sort_by(|a, b| a.legend.cmp(&b.legend));
    *OVERRIDE.write().unwrap_or_else(|e| e.into_inner()) = Some(Box::leak(v.into_boxed_slice()));
    Ok(())
}
pub fn uninstall() {
    *OVERRIDE.write().unwrap_or_else(|e| e.into_inner()) = None;
}
pub fn is_updated() -> bool {
    OVERRIDE.read().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// The pull bundled with the app.
pub fn bundled() -> &'static [TopDeck] {
    static M: OnceLock<Vec<TopDeck>> = OnceLock::new();
    M.get_or_init(|| {
        let m: Manifest =
            crate::content::get().and_then(|o| o.top).and_then(|s| serde_json::from_str(s).ok()).unwrap_or_else(|| {
                serde_json::from_str(include_str!("../../../decks/top/manifest.json")).expect("top decks manifest")
            });
        let mut v = m.decks;
        v.retain(|e| crate::decks::import(&e.code).is_ok());
        v.sort_by(|a, b| a.legend.cmp(&b.legend));
        v
    })
}

/// A deck title the app's fonts can show: brackets like 【】 become [ ], emoji and other symbols go.
pub fn plain(title: &str) -> String {
    let t: String = title
        .chars()
        .map(|c| match c {
            '【' | '「' | '『' | '〔' => '[',
            '】' | '」' | '』' | '〕' => ']',
            '´' | '`' | '‘' | '’' => '\'',
            '“' | '”' => '"',
            c => c,
        })
        .filter(|c| (' '..='~').contains(c) || ('\u{a0}'..='\u{24f}').contains(c) || matches!(c, '–' | '—' | '·' | '…'))
        .collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    t.replace("[ ", "[").replace(" ]", "]").replace("[]", "").trim().to_string()
}

/// Legal in Standard today: no construction errors, no banned card, and it has a deck code.
pub fn legal(d: &Deck) -> bool {
    d.validate().iter().all(|i| !i.error) && d.banned().is_empty() && d.to_code().is_ok()
}

/// Every legend in the card pool, by full name.
pub fn all_legends() -> Vec<String> {
    let mut v: Vec<String> = catalog().deckable().filter(|(_, c)| c.is_legend()).map(|(_, c)| c.full.clone()).collect();
    v.sort();
    v.dedup();
    v
}

// ============================================================================ re-pulling

/// A Best-of list read from a Top Decks article.
#[derive(Clone, Debug)]
pub struct Found {
    pub event: String,
    pub date: String,
    pub url: String,
    pub player: String,
    pub detail: String,
    pub deck: Deck,
}

/// A community list, in the order to prefer them (most viewed first).
#[derive(Clone, Debug)]
pub struct Community {
    pub title: String,
    pub author: String,
    pub url: String,
    pub detail: String,
    pub date: String,
    pub deck: Deck,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    BestOf,
    Community,
    Kept,
}

#[derive(Clone, Debug)]
pub struct TopPick {
    pub entry: TopDeck,
    pub source: Source,
    /// differs from what's in use for this legend: the cards, or where the list is from
    pub changed: bool,
    /// the cards differ (not just the event or player)
    pub new_cards: bool,
    /// the kept list breaks a rule or uses a banned card now
    pub stale: bool,
}

fn legend_of(d: &Deck) -> Option<String> {
    d.legend.map(|l| catalog().get(l).full.clone())
}

/// One list per legend: the first legal Best-of in `found` (newest event first), else the first
/// legal community list, else the list in use now (kept).
pub fn choose(found: &[Found], community: &[Community], current: &[TopDeck]) -> Vec<TopPick> {
    let mut legends = all_legends();
    for e in current {
        if !legends.contains(&e.legend) {
            legends.push(e.legend.clone());
        }
    }
    legends.sort();
    let mut out = vec![];
    for l in legends {
        let now = current.iter().find(|e| e.legend == l);
        let fresh = found
            .iter()
            .find(|f| legend_of(&f.deck).as_deref() == Some(&l) && legal(&f.deck))
            .and_then(|f| {
                Some((
                    Source::BestOf,
                    TopDeck {
                        legend: l.clone(),
                        kind: BEST_OF.into(),
                        title: format!("Best-of {}", l.split(", ").next().unwrap_or(&l)),
                        player: f.player.clone(),
                        event: f.event.clone(),
                        date: f.date.clone(),
                        detail: f.detail.clone(),
                        url: f.url.clone(),
                        code: f.deck.to_code().ok()?,
                    },
                ))
            })
            .or_else(|| {
                community.iter().find(|c| legend_of(&c.deck).as_deref() == Some(&l) && legal(&c.deck)).and_then(|c| {
                    Some((
                        Source::Community,
                        TopDeck {
                            legend: l.clone(),
                            kind: COMMUNITY.into(),
                            title: plain(&c.title),
                            player: c.author.clone(),
                            event: "Piltover Archive".into(),
                            date: c.date.clone(),
                            detail: c.detail.clone(),
                            url: c.url.clone(),
                            code: c.deck.to_code().ok()?,
                        },
                    ))
                })
            });
        match (fresh, now) {
            (Some((source, entry)), _) => {
                let new_cards = now.is_none_or(|n| !same_list(&n.code, &entry.code));
                let changed = new_cards
                    || now.is_none_or(|n| n.kind != entry.kind || n.event != entry.event || n.player != entry.player);
                out.push(TopPick { entry, source, changed, new_cards, stale: false });
            }
            (None, Some(n)) => {
                let stale = decks::import(&n.code).map_or(true, |im| !legal(&im.deck));
                out.push(TopPick { entry: n.clone(), source: Source::Kept, changed: false, new_cards: false, stale });
            }
            (None, None) => {}
        }
    }
    out
}

/// Same cards, whatever order the code lists them in.
pub fn same_list(a: &str, b: &str) -> bool {
    let key = |c: &str| {
        decks::import(c).ok().map(|im| {
            let d = im.deck;
            let mut m = d.main.clone();
            m.sort();
            let mut s = d.side.clone();
            s.sort();
            let mut r = d.runes.clone();
            r.sort();
            let mut bf = d.bfs.clone();
            bf.sort();
            (d.legend, d.champion, m, s, r, bf)
        })
    };
    key(a).is_some() && key(a) == key(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_legend_has_a_legal_bundled_list() {
        let b = bundled();
        let legends = all_legends();
        assert_eq!(b.len(), legends.len(), "one list per legend");
        for l in &legends {
            let e = b.iter().find(|e| &e.legend == l).unwrap_or_else(|| panic!("no top deck for {l}"));
            let d = decks::import(&e.code).unwrap_or_else(|err| panic!("{l}: {err}")).deck;
            assert_eq!(legend_of(&d).as_deref(), Some(l.as_str()), "{l}'s code is for another legend");
            assert!(
                legal(&d),
                "{l}: not legal now: {:?} {:?}",
                d.validate().iter().filter(|i| i.error).map(|i| &i.msg).collect::<Vec<_>>(),
                d.banned()
            );
            assert!(e.kind == BEST_OF || e.kind == COMMUNITY, "{l}: kind {}", e.kind);
            assert!(!e.url.is_empty() && !e.event.is_empty() && e.date.len() == 10, "{l}: needs where and when");
            if e.best_of() {
                assert!(e.url.contains("playriftbound.com"), "{l}: a best-of comes from Riot's articles");
            } else {
                assert!(e.url.contains("piltoverarchive.com/decks/view/"), "{l}: a community list links to its page");
            }
        }
    }

    #[test]
    fn names_keep_the_two_master_yis_apart() {
        let names: Vec<String> = bundled().iter().map(|e| e.deck().name).collect();
        let mut u = names.clone();
        u.sort();
        u.dedup();
        assert_eq!(u.len(), names.len(), "deck names are unique: {names:?}");
        assert!(names.iter().any(|n| n == "Top: Master Yi (Wuju Master)"));
        assert!(names.iter().any(|n| n == "Top: Kai'Sa"));
    }

    #[test]
    fn provenance_reads_well() {
        let b = bundled().iter().find(|e| e.best_of()).unwrap();
        assert!(b.provenance().starts_with("Best-of at "), "{}", b.provenance());
        assert!(b.month().ends_with("2026"));
        let c = bundled().iter().find(|e| !e.best_of()).unwrap();
        assert!(c.provenance().starts_with("Community list: "), "{}", c.provenance());
    }

    fn deck_of(e: &TopDeck) -> Deck {
        decks::import(&e.code).unwrap().deck
    }

    #[test]
    fn a_newer_best_of_wins_then_community_then_the_old_list() {
        let b = bundled();
        let kai = b.iter().find(|e| e.legend.starts_with("Kai'Sa")).unwrap();
        let jinx = b.iter().find(|e| e.legend.starts_with("Jinx")).unwrap();
        let ahri = b.iter().find(|e| e.legend.starts_with("Ahri")).unwrap();
        // an illegal newer list (a banned card added) is passed over for the next one
        let mut banned = deck_of(kai);
        let hook = catalog().by_name("Baited Hook").unwrap();
        banned.side.push((hook, 1));
        let found = vec![
            Found {
                event: "RQ Newest".into(),
                date: "2026-12-20".into(),
                url: "https://playriftbound.com/x".into(),
                player: "A".into(),
                detail: String::new(),
                deck: banned,
            },
            Found {
                event: "RQ Newer".into(),
                date: "2026-12-10".into(),
                url: "https://playriftbound.com/y".into(),
                player: "B".into(),
                detail: String::new(),
                deck: deck_of(kai),
            },
            Found {
                event: "RQ Old".into(),
                date: "2026-01-01".into(),
                url: "https://playriftbound.com/z".into(),
                player: "C".into(),
                detail: String::new(),
                deck: deck_of(jinx),
            },
        ];
        let community = vec![Community {
            title: "Fox".into(),
            author: "D".into(),
            url: "https://piltoverarchive.com/decks/view/1".into(),
            detail: "1k views".into(),
            date: "2026-12-04".into(),
            deck: deck_of(ahri),
        }];
        let picks = choose(&found, &community, b);
        assert_eq!(picks.len(), b.len());
        let p = picks.iter().find(|p| p.entry.legend == kai.legend).unwrap();
        assert_eq!((p.source, p.entry.event.as_str(), p.entry.player.as_str()), (Source::BestOf, "RQ Newer", "B"));
        assert!(p.changed && !p.new_cards, "same cards as the list in use, from a newer event");
        let p = picks.iter().find(|p| p.entry.legend == jinx.legend).unwrap();
        assert_eq!(p.source, Source::BestOf);
        assert!(p.changed && p.new_cards == !same_list(&jinx.code, &p.entry.code));
        let p = picks.iter().find(|p| p.entry.legend == ahri.legend).unwrap();
        assert_eq!((p.source, p.entry.kind.as_str()), (Source::Community, COMMUNITY));
        // everyone else keeps their list
        assert!(picks.iter().filter(|p| p.source == Source::Kept).count() == b.len() - 3);
        assert!(picks.iter().all(|p| !p.stale), "the bundled lists are all legal");
        // reading the same thing twice changes nothing
        let again: Vec<TopDeck> = picks.iter().map(|p| p.entry.clone()).collect();
        assert!(choose(&found, &community, &again).iter().all(|p| !p.changed));
    }

    #[test]
    fn titles_lose_what_the_fonts_cant_draw() {
        assert_eq!(plain("【THE BEST KHA´ZIX】🟠🟣 Post Ban"), "[THE BEST KHA'ZIX] Post Ban");
        assert_eq!(plain("🏆 Best of Stuttgart 🟢🔵 Ornn 👤 EclipseFactor"), "Best of Stuttgart Ornn EclipseFactor");
        assert_eq!(plain("Kai'Sa – Post-Ban Testing"), "Kai'Sa – Post-Ban Testing");
        for e in bundled() {
            assert_eq!(plain(&e.title), e.title, "bundled titles are already plain");
        }
    }

    #[test]
    fn installing_swaps_the_lists() {
        let mut v = bundled().to_vec();
        v[0].title = "Changed".into();
        install(v).unwrap();
        assert!(is_updated() && entries()[0].title == "Changed");
        uninstall();
        assert!(!is_updated() && entries()[0].title != "Changed");
        assert!(install(vec![]).is_err());
    }
}
