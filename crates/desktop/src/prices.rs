//! Card prices: TCGplayer market prices, read from TCGCSV's daily JSON mirror
//! (`tcgcsv.com/tcgplayer/89/...`, category 89 is Riftbound). Cached in `prices.json` and
//! refreshed in the background once a day. Prices are for each card's base printing.

use rb_engine::catalog::catalog;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

const CATEGORY: u32 = 89;
const FILE: &str = "prices.json";
const MAX_AGE: u64 = 24 * 3600;

#[derive(Serialize, Deserialize, Default, Clone)]
struct Cache {
    fetched: u64,
    by_key: HashMap<String, f64>,
}

#[derive(Default)]
struct State {
    cache: Cache,
    by_idx: HashMap<usize, f64>,
    running: bool,
    error: Option<String>,
    loaded: bool,
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();
fn st() -> &'static Mutex<State> {
    STATE.get_or_init(|| Mutex::new(State::default()))
}

fn index(cache: &Cache) -> HashMap<usize, f64> {
    let cat = catalog();
    let mut m = HashMap::new();
    for (k, &v) in &cache.by_key {
        if let Some(i) = cat.by_code(k) {
            if cat.get(i).key == *k {
                m.insert(i, v);
            }
        }
    }
    m
}

/// Load the cache from disk (once) and start a refresh if it's missing or a day old.
pub fn ensure() {
    let mut s = st().lock().unwrap();
    if !s.loaded {
        s.loaded = true;
        if let Some(c) = std::fs::read_to_string(crate::net::cache_path(FILE))
            .ok()
            .and_then(|t| serde_json::from_str::<Cache>(&t).ok())
        {
            s.by_idx = index(&c);
            s.cache = c;
        }
    }
    if !s.running && s.error.is_none() && crate::net::now().saturating_sub(s.cache.fetched) > MAX_AGE {
        s.running = true;
        drop(s);
        spawn();
    }
}
/// Fetch again now (the Refresh button).
pub fn refresh() {
    let mut s = st().lock().unwrap();
    if s.running {
        return;
    }
    s.running = true;
    s.error = None;
    drop(s);
    spawn();
}

fn spawn() {
    std::thread::spawn(|| {
        let r = fetch();
        let mut s = st().lock().unwrap();
        s.running = false;
        match r {
            Ok(c) => {
                crate::net::write_cache(FILE, &serde_json::to_string(&c).unwrap_or_default());
                s.by_idx = index(&c);
                s.cache = c;
                s.error = None;
            }
            Err(e) => s.error = Some(e),
        }
    });
}

#[derive(Deserialize)]
struct List<T> {
    results: Vec<T>,
}
#[derive(Deserialize)]
struct Group {
    #[serde(rename = "groupId")]
    id: u32,
    abbreviation: Option<String>,
}
#[derive(Deserialize)]
struct Ext {
    name: String,
    value: serde_json::Value,
}
#[derive(Deserialize)]
struct Product {
    #[serde(rename = "productId")]
    id: u64,
    name: String,
    #[serde(rename = "extendedData", default)]
    ext: Vec<Ext>,
}
#[derive(Deserialize)]
struct Price {
    #[serde(rename = "productId")]
    id: u64,
    #[serde(rename = "marketPrice")]
    market: Option<f64>,
    #[serde(rename = "lowPrice")]
    low: Option<f64>,
    #[serde(rename = "subTypeName", default)]
    sub: String,
}

fn fetch() -> Result<Cache, String> {
    let base = format!("https://tcgcsv.com/tcgplayer/{CATEGORY}");
    let groups: List<Group> = serde_json::from_str(&crate::net::get_text(&format!("{base}/groups"))?)
        .map_err(|e| format!("tcgcsv groups: {e}"))?;
    let sets: Vec<String> = {
        let mut v: Vec<String> = catalog().cards.iter().map(|c| c.set().to_string()).collect();
        v.sort();
        v.dedup();
        v
    };
    let mut by_key = HashMap::new();
    let mut any = false;
    for g in groups.results {
        let Some(abbr) = g.abbreviation.filter(|a| sets.contains(a)) else { continue };
        let prods: List<Product> = serde_json::from_str(&crate::net::get_text(&format!("{base}/{}/products", g.id))?)
            .map_err(|e| format!("tcgcsv products: {e}"))?;
        let prices: List<Price> = serde_json::from_str(&crate::net::get_text(&format!("{base}/{}/prices", g.id))?)
            .map_err(|e| format!("tcgcsv prices: {e}"))?;
        let mut best: HashMap<u64, f64> = HashMap::new();
        // Normal before Foil: a card's normal market price, else its foil price, else the lowest listing
        for pass in ["Normal", ""] {
            for p in &prices.results {
                if best.contains_key(&p.id) || (pass == "Normal" && p.sub != "Normal") {
                    continue;
                }
                if let Some(v) = p.market.or(p.low).filter(|v| *v > 0.0) {
                    best.insert(p.id, v);
                }
            }
        }
        for pr in prods.results {
            let Some(&v) = best.get(&pr.id) else { continue };
            let num = pr.ext.iter().find(|e| e.name == "Number").and_then(|e| e.value.as_str()).unwrap_or("");
            let num = num.split('/').next().unwrap_or("").trim();
            // base printings only: "030/298", not "030a/298" or "(Alternate Art)"
            if num.is_empty() || pr.name.contains('(') || !num.chars().last().is_some_and(|c| c.is_ascii_digit()) {
                continue;
            }
            let key = format!("{abbr}-{num}");
            let Some(i) = catalog().by_code(&key) else { continue };
            let k = catalog().get(i).key.clone();
            if !k.eq_ignore_ascii_case(&key) && !same_num(&k, &key) {
                continue;
            }
            by_key.entry(k).or_insert(v);
            any = true;
        }
    }
    if !any {
        return Err("tcgcsv returned no Riftbound prices".into());
    }
    Ok(Cache { fetched: crate::net::now(), by_key })
}
/// "OGN-001" and "OGN-1" are the same printing.
fn same_num(a: &str, b: &str) -> bool {
    let n = |s: &str| -> Option<(String, u32)> {
        let (set, num) = s.split_once('-')?;
        Some((set.to_ascii_uppercase(), num.trim_start_matches('0').parse().ok()?))
    };
    n(a).is_some() && n(a) == n(b)
}

/// Market price of a card's base printing, in USD.
pub fn price(i: usize) -> Option<f64> {
    st().lock().unwrap().by_idx.get(&i).copied()
}
/// (number of priced cards, when fetched, fetching now, last error)
pub fn status() -> (usize, u64, bool, Option<String>) {
    let s = st().lock().unwrap();
    (s.by_idx.len(), s.cache.fetched, s.running, s.error.clone())
}
pub fn fmt(v: f64) -> String {
    let v = v.max(0.0);
    if v >= 100.0 {
        format!("${v:.0}")
    } else {
        format!("${v:.2}")
    }
}
