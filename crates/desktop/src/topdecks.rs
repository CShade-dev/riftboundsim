//! Re-pulling the top decks (one list per legend, see `rb_engine::top`).
//!
//! - **Best-of lists** come from Riot's "Top Decks" articles on playriftbound.com (its robots rules
//!   allow everything). The site map lists the articles with their dates; each article shows every
//!   deck as a table: the player, "Legend Rank: 1/24", "Overall Ranking: #567", then the list
//!   under "Legend:", "Champion:", "Main Deck:", "Battlefields:", "Rune Pool:" and "Sideboard:",
//!   one "3 Card Name" per line. For each legend an article gives its Legend Rank 1 deck (or its
//!   first deck when no rank is shown).
//! - **Community lists** come from the Piltover Archive decks already read for the deck builder
//!   (`webdecks`), in the order that site lists them (trending). Its robots rules don't allow
//!   sorted or filtered lists, so the app can't ask for "most viewed".
//!
//! Requests are spaced out and happen at most once a day unless you press Refresh. Results are
//! cached in `topdecks.json`. Nothing changes in the library until you approve a re-pull.

use crate::net::{self, Got};
use crate::webdecks::{self, SourceReport};
use rb_engine::decks::{self, Deck};
use rb_engine::top::{Community, Found};
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};

const FILE: &str = "topdecks.json";
const MAX_AGE: u64 = 24 * 3600;
pub const NAME: &str = "playriftbound.com";
const SITEMAP: &str = "https://playriftbound.com/en-us/sitemap_loc.xml";
/// Articles read per pull, newest first (Riot posts one per big event).
const MAX_ARTICLES: usize = 16;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Article {
    pub url: String,
    pub event: String,
    pub date: String,
    pub decks: usize,
}

/// One legend's Best-of from one article.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Rec {
    pub event: String,
    pub date: String,
    pub url: String,
    pub player: String,
    pub detail: String,
    pub code: String,
}

#[derive(Serialize, Deserialize, Default)]
struct Cache {
    fetched: u64,
    articles: Vec<Article>,
    found: Vec<Rec>,
    #[serde(default)]
    report: Vec<SourceReport>,
}

#[derive(Default)]
struct State {
    cache: Cache,
    running: bool,
    progress: (usize, usize),
    error: Option<String>,
    loaded: bool,
    tried: u64,
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();
fn st() -> &'static Mutex<State> {
    STATE.get_or_init(|| Mutex::new(State::default()))
}

/// Load the cache (once) and re-read in the background if it's missing or a day old.
pub fn ensure() {
    let mut s = st().lock().unwrap();
    if !s.loaded {
        s.loaded = true;
        if let Some(c) =
            std::fs::read_to_string(net::cache_path(FILE)).ok().and_then(|t| serde_json::from_str::<Cache>(&t).ok())
        {
            s.cache = c;
        }
    }
    let now = net::now();
    if !s.running
        && (s.error.is_none() || now.saturating_sub(s.tried) > 3600)
        && now.saturating_sub(s.cache.fetched) > MAX_AGE
        && !cfg!(test)
    {
        s.running = true;
        s.tried = now;
        drop(s);
        spawn();
    }
}
pub fn refresh() {
    let mut s = st().lock().unwrap();
    if s.running {
        return;
    }
    s.running = true;
    s.error = None;
    s.tried = net::now();
    drop(s);
    spawn();
}

fn spawn() {
    std::thread::spawn(|| {
        let r = crawl(&|u| net::fetch(u), &|done, of| {
            st().lock().unwrap().progress = (done, of);
        });
        let mut s = st().lock().unwrap();
        s.running = false;
        s.progress = (0, 0);
        match r {
            Ok(c) => {
                net::write_cache(FILE, &serde_json::to_string(&c).unwrap_or_default());
                s.cache = c;
                s.error = None;
            }
            Err((e, report)) => {
                s.error = Some(e);
                s.cache.report = report;
            }
        }
    });
}

/// (Best-of lists read, when, reading now, (done, of), the last error)
pub fn status() -> (usize, u64, bool, (usize, usize), Option<String>) {
    let s = st().lock().unwrap();
    (s.cache.found.len(), s.cache.fetched, s.running, s.progress, s.error.clone())
}
pub fn articles() -> Vec<Article> {
    st().lock().unwrap().cache.articles.clone()
}
pub fn report() -> Vec<SourceReport> {
    st().lock().unwrap().cache.report.clone()
}

/// The Best-of lists read, newest article first.
pub fn found() -> Vec<Found> {
    st().lock()
        .unwrap()
        .cache
        .found
        .iter()
        .filter_map(|r| {
            decks::import(&r.code).ok().map(|im| Found {
                event: r.event.clone(),
                date: r.date.clone(),
                url: r.url.clone(),
                player: r.player.clone(),
                detail: r.detail.clone(),
                deck: im.deck,
            })
        })
        .collect()
}

/// The Piltover Archive decks read for the deck builder, in the site's (trending) order.
pub fn community() -> Vec<Community> {
    let (n, fetched, ..) = webdecks::status();
    let date = ymd(fetched);
    (0..n)
        .filter_map(webdecks::deck)
        .filter(|(w, _)| w.source == webdecks::PA_NAME)
        .map(|(w, d)| Community {
            title: w.title,
            author: String::new(),
            url: w.url,
            detail: "trending on Piltover Archive".into(),
            date: date.clone(),
            deck: d,
        })
        .collect()
}

/// Scenes and tests: articles as if read, made from the bundled Best-of lists.
pub fn demo() {
    let mut s = st().lock().unwrap();
    s.loaded = true;
    let b = rb_engine::top::bundled();
    let found: Vec<Rec> = b
        .iter()
        .filter(|e| e.best_of())
        .map(|e| Rec {
            event: e.event.clone(),
            date: e.date.clone(),
            url: e.url.clone(),
            player: e.player.clone(),
            detail: e.detail.clone(),
            code: e.code.clone(),
        })
        .collect();
    let mut arts: Vec<Article> = vec![];
    for r in &found {
        match arts.iter_mut().find(|a| a.url == r.url) {
            Some(a) => a.decks += 1,
            None => arts.push(Article { url: r.url.clone(), event: r.event.clone(), date: r.date.clone(), decks: 1 }),
        }
    }
    arts.sort_by(|a, b| b.date.cmp(&a.date));
    s.cache = Cache {
        fetched: net::now(),
        report: vec![SourceReport {
            name: NAME.into(),
            ok: true,
            decks: found.len(),
            requests: arts.len() + 1,
            note: format!("{} articles, {} Best-of lists", arts.len(), found.len()),
            detail: vec![],
        }],
        articles: arts,
        found,
    };
}

/// "2026-12-04" from a Unix time (UTC).
pub fn ymd(t: u64) -> String {
    if t == 0 {
        return String::new();
    }
    let z = (t / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y:04}-{m:02}-{d:02}")
}

// ============================================================================ reading

/// Top Decks articles in the site map, newest first: (url, YYYY-MM-DD).
fn articles_in(xml: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for chunk in xml.split("<url>").skip(1) {
        let tag = |t: &str| {
            chunk.find(&format!("<{t}>")).and_then(|a| {
                chunk[a + t.len() + 2..]
                    .find(&format!("</{t}>"))
                    .map(|b| chunk[a + t.len() + 2..a + t.len() + 2 + b].trim().to_string())
            })
        };
        let Some(loc) = tag("loc") else { continue };
        let slug = loc.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_lowercase();
        // "los-angeles-top-decks", "best-ofs-for-the-european-championship", "the-best-decks-out-of-bologna"
        if !(slug.contains("top-decks")
            || slug.contains("best-decks")
            || slug.starts_with("best-ofs")
            || slug.starts_with("best-of-")
            || slug.contains("-best-ofs"))
        {
            continue;
        }
        let date: String = tag("lastmod").unwrap_or_default().chars().take(10).collect();
        if !out.iter().any(|x| x.0 == loc) {
            out.push((loc, date));
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out
}

/// "RQ Los Angeles", "European Championship" from the article's heading.
fn event_of(html: &str, url: &str) -> String {
    let inner = |t: &str| {
        html.find(&format!("<{t}"))
            .and_then(|a| html[a..].find('>').map(|b| a + b + 1))
            .and_then(|s| html[s..].find(&format!("</{t}>")).map(|e| strip_tags(&html[s..s + e])))
    };
    let mut h = inner("h1")
        .filter(|t| !t.trim().is_empty())
        .or_else(|| inner("title").map(|t| t.split(" | ").next().unwrap_or("").to_string()))
        .unwrap_or_default();
    h = webdecks::decode(h.trim()).replace('’', "'");
    if h.is_empty() {
        let slug = url.trim_end_matches('/').rsplit('/').next().unwrap_or("");
        h = slug
            .replace("-top-decks", "")
            .split('-')
            .map(|w| {
                let mut c = w.chars();
                c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(" ");
    }
    if let Some((_, b)) = h.rsplit_once(": ") {
        h = b.to_string();
    }
    for suf in ["'s Top Decks", "' Top Decks", "s' Top Decks", " Top Decks"] {
        if let Some(x) = h.strip_suffix(suf) {
            h = x.to_string();
            break;
        }
    }
    for pre in [
        "The Best Decks out of ",
        "The Best Decks Out of ",
        "Best Decks out of ",
        "Best Ofs for the ",
        "Best-Ofs for the ",
        "Best Of the ",
        "Best-ofs for the ",
        "Best ofs for the ",
        "RQ ",
    ] {
        if let Some(x) = h.strip_prefix(pre) {
            h = x.to_string();
        }
    }
    let h = h.trim().to_string();
    if h.to_lowercase().contains("championship") || h.to_lowercase().contains("worlds") {
        h
    } else {
        format!("RQ {h}")
    }
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

fn drop_between(s: &str, open: &str, close: &str) -> String {
    let low = s.to_ascii_lowercase();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while let Some(a) = low[i..].find(open) {
        out.push_str(&s[i..i + a]);
        match low[i + a..].find(close) {
            Some(b) => i = i + a + b + close.len(),
            None => {
                i = s.len();
                break;
            }
        }
    }
    if i < s.len() {
        out.push_str(&s[i..]);
    }
    out
}

/// Visible text, one line per `<br>`, cell, row or paragraph.
fn html_lines(html: &str) -> Vec<String> {
    let s = drop_between(&drop_between(html, "<script", "</script>"), "<style", "</style>");
    let mut t = String::with_capacity(s.len());
    let low = s.to_ascii_lowercase();
    let mut i = 0;
    while let Some(a) = low[i..].find('<') {
        t.push_str(&s[i..i + a]);
        let start = i + a;
        let Some(b) = low[start..].find('>') else {
            i = s.len();
            break;
        };
        let tag = &low[start + 1..start + b];
        let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        if matches!(
            name.as_str(),
            "br" | "p"
                | "div"
                | "td"
                | "th"
                | "tr"
                | "li"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "table"
                | "section"
                | "article"
        ) {
            t.push('\n');
        }
        i = start + b + 1;
    }
    if i < s.len() {
        t.push_str(&s[i..]);
    }
    t.lines().map(|l| webdecks::decode(l.trim()).trim().to_string()).filter(|l| !l.is_empty()).collect()
}

/// One deck from an article.
#[derive(Clone, Debug)]
struct Block {
    player: String,
    rank: Option<(u32, u32)>,
    overall: Option<u32>,
    deck: Deck,
}

fn numbers(s: &str) -> Vec<u32> {
    s.split(|c: char| !c.is_ascii_digit()).filter_map(|w| w.parse().ok()).collect()
}

/// A deck from one table's (or one stretch's) lines.
fn read_block(lines: &[String]) -> Option<Block> {
    let low: Vec<String> = lines.iter().map(|l| l.to_lowercase()).collect();
    let start =
        low.iter().position(|l| (l.starts_with("legend:") || l == "legend") && !l.starts_with("legend rank"))?;
    let text = lines[start..].join("\n");
    let im = decks::import(&text).ok()?;
    if im.deck.legend.is_none() || im.deck.main_count() < 30 {
        return None;
    }
    let ri = low[..start].iter().position(|l| l.starts_with("legend rank"));
    let rank = ri.and_then(|k| {
        let n = numbers(&lines[k]);
        (n.len() >= 2).then(|| (n[0], n[1])).or_else(|| n.first().map(|&r| (r, 0)))
    });
    let overall =
        low[..start].iter().position(|l| l.starts_with("overall")).and_then(|k| numbers(&lines[k]).first().copied());
    // the player is the line just before the rank (or the first line of the block)
    let label =
        |l: &str| l.contains(':') || l.to_lowercase().starts_with("legend") || l.to_lowercase().starts_with("overall");
    let player = match ri {
        Some(k) => lines[..k].iter().rev().find(|l| !label(l)).cloned(),
        None => lines[..start].iter().find(|l| !label(l)).cloned(),
    }
    .unwrap_or_default();
    Some(Block { player, rank, overall, deck: im.deck })
}

/// Every deck in an article.
fn blocks(html: &str) -> Vec<Block> {
    let low = html.to_ascii_lowercase();
    let mut out = vec![];
    // one table per deck
    let mut i = 0;
    while let Some(a) = low[i..].find("<table") {
        let s = i + a;
        let e = low[s..].find("</table>").map(|b| s + b + 8).unwrap_or(low.len());
        if let Some(b) = read_block(&html_lines(&html[s..e])) {
            out.push(b);
        }
        i = e;
    }
    if !out.is_empty() {
        return out;
    }
    // no tables: split the page's text at each "Legend Rank" (taking the player line with it)
    let lines = html_lines(html);
    let marks: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.to_lowercase().starts_with("legend rank"))
        .map(|(k, _)| k.saturating_sub(1))
        .collect();
    for (j, &m) in marks.iter().enumerate() {
        let end = marks.get(j + 1).copied().unwrap_or(lines.len());
        if let Some(b) = read_block(&lines[m..end]) {
            out.push(b);
        }
    }
    out
}

/// The legend's Best-of in each article: its Legend Rank 1 deck, else its first deck.
fn article_recs(html: &str, url: &str, date: &str) -> (String, Vec<Rec>) {
    let event = event_of(html, url);
    let mut bl = blocks(html);
    if bl.is_empty() && html.contains("\\u003c") {
        // the article only in the page's embedded data (escaped HTML)
        let un = html
            .replace("\\u003c", "<")
            .replace("\\u003e", ">")
            .replace("\\u0026", "&")
            .replace("\\\"", "\"")
            .replace("\\n", "\n")
            .replace("\\/", "/");
        bl = blocks(&un);
    }
    let mut recs: Vec<Rec> = vec![];
    let mut seen: Vec<usize> = vec![];
    let pick = |b: &Block| b.deck.legend.unwrap();
    for b in bl.iter().filter(|b| b.rank.is_some_and(|r| r.0 == 1)).chain(bl.iter()) {
        let l = pick(b);
        if seen.contains(&l) {
            continue;
        }
        seen.push(l);
        let Ok(code) = b.deck.to_code() else { continue };
        let mut detail = vec![];
        if let Some((r, of)) = b.rank {
            detail.push(if of > 0 { format!("Legend rank {r} of {of}") } else { format!("Legend rank {r}") });
        }
        if let Some(o) = b.overall {
            detail.push(format!("#{o} overall"));
        }
        recs.push(Rec {
            event: event.clone(),
            date: date.to_string(),
            url: url.to_string(),
            player: b.player.clone(),
            detail: detail.join(" · "),
            code,
        });
    }
    (event, recs)
}

fn crawl(
    fetch: &dyn Fn(&str) -> Result<Got, String>,
    progress: &dyn Fn(usize, usize),
) -> Result<Cache, (String, Vec<SourceReport>)> {
    let mut r = SourceReport { name: NAME.into(), ..Default::default() };
    let fail = |r: SourceReport| {
        let why = r.note.clone();
        Err((why, vec![r]))
    };
    let xml = match webdecks::get(fetch, SITEMAP, &mut r) {
        Ok(x) => x,
        Err(e) => {
            r.note = e;
            return fail(r);
        }
    };
    let list = articles_in(&xml);
    if list.is_empty() {
        r.note = "playriftbound.com: the site map lists no Top Decks articles (the site may have changed)".into();
        return fail(r);
    }
    let todo: Vec<(String, String)> = list.into_iter().take(MAX_ARTICLES).collect();
    let (mut arts, mut found) = (vec![], vec![]);
    for (k, (url, date)) in todo.iter().enumerate() {
        webdecks::pause(false);
        match webdecks::get(fetch, url, &mut r) {
            Ok(h) => {
                let (event, recs) = article_recs(&h, url, date);
                arts.push(Article { url: url.clone(), event, date: date.clone(), decks: recs.len() });
                found.extend(recs);
            }
            Err(e) => {
                r.note = e;
                if k == 0 {
                    return fail(r);
                }
                break;
            }
        }
        progress(k + 1, todo.len());
    }
    r.decks = found.len();
    r.ok = !found.is_empty();
    if !r.ok {
        r.note = format!(
            "playriftbound.com: {} article{} read but no deck lists found in them (the page layout may have changed)",
            arts.len(),
            if arts.len() == 1 { "" } else { "s" }
        );
        return fail(r);
    }
    if r.note.is_empty() {
        r.note = format!("{} articles, {} Best-of lists", arts.len(), found.len());
    }
    Ok(Cache { fetched: net::now(), articles: arts, found, report: vec![r] })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An article laid out like Riot's: a table per deck (image row, player and ranks, the list in two cells).
    fn article(title: &str, decks: &[(&str, &str, &rb_engine::top::TopDeck)]) -> String {
        let mut h = format!("<html><head><title>{title} | Riftbound</title><script>self.__next_f.push([1,\"<table>junk</table>\"])</script></head><body><h1>{title}</h1><p>Intro text with a Legend: mention.</p>");
        for (player, rank, e) in decks {
            let d = e.deck();
            let c = rb_engine::catalog::catalog();
            let line = |i: usize, n: u32| format!("{n} {}<br> ", c.get(i).full.replace('\'', "&#39;"));
            let mut left = format!(
                "<strong>Legend:</strong> <br>{}<strong>Champion:</strong> <br>{}<strong>Main Deck:</strong> <br>",
                line(d.legend.unwrap(), 1),
                line(d.champion.unwrap(), 1)
            );
            for &(i, n) in &d.main {
                let n = if Some(i) == d.champion { n - 1 } else { n };
                if n > 0 {
                    left += &line(i, n);
                }
            }
            let mut right = "<strong>Battlefields:</strong> <br>".to_string();
            for &b in &d.bfs {
                right += &line(b, 1);
            }
            right += "<strong>Rune Pool:</strong> <br>";
            for &(i, n) in &d.runes {
                right += &line(i, n);
            }
            if !d.side.is_empty() {
                right += "<strong>Sideboard:</strong> <br>";
                for &(i, n) in &d.side {
                    right += &line(i, n);
                }
            }
            h += &format!("<table><thead><tr><th><img src=\"x.png\" alt=\"\"></th><th></th></tr></thead><tbody><tr><td>{player}<br><strong>Legend Rank:</strong> {rank} <br><strong>Overall Ranking:</strong> #12</td><td></td></tr><tr><td>{left}</td><td>{right}</td></tr></tbody></table> ");
        }
        h + "</body></html>"
    }

    fn top(name: &str) -> &'static rb_engine::top::TopDeck {
        rb_engine::top::bundled().iter().find(|e| e.legend.starts_with(name)).unwrap()
    }

    #[test]
    fn reads_an_article_laid_out_like_riots() {
        let (kai, azir) = (top("Kai'Sa"), top("Azir"));
        let html = article(
            "Los Angeles' Top Decks",
            &[("Someone", "2/40", kai), ("MICE Squirtle", "1/79", azir), ("Best Kai", "1/40", kai)],
        );
        let (event, recs) = article_recs(
            &html,
            "https://playriftbound.com/en-us/news/organizedplay/los-angeles-top-decks/",
            "2026-09-30",
        );
        assert_eq!(event, "RQ Los Angeles");
        assert_eq!(recs.len(), 2, "one per legend");
        let k = recs.iter().find(|r| r.player == "Best Kai").expect("the rank 1 Kai'Sa wins over the first one");
        assert_eq!(k.detail, "Legend rank 1 of 40 · #12 overall");
        assert!(rb_engine::top::same_list(&k.code, &kai.code), "the list reads back exactly");
        let a = recs.iter().find(|r| r.player == "MICE Squirtle").unwrap();
        assert!(rb_engine::top::same_list(&a.code, &azir.code));
        assert_eq!(a.date, "2026-09-30");
    }

    #[test]
    fn reads_the_text_when_there_are_no_tables() {
        let html = article("Vegas' Top Decks", &[("Player One", "1 / 8 players", top("Garen"))])
            .replace("<table", "<div")
            .replace("</table>", "</div>");
        let (event, recs) = article_recs(&html, "https://playriftbound.com/x/vegas-top-decks/", "2026-03-04");
        assert_eq!(event, "RQ Vegas");
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].player, "Player One");
        assert_eq!(recs[0].detail, "Legend rank 1 of 8 · #12 overall");
    }

    #[test]
    fn reads_an_article_only_in_embedded_data() {
        let real = article("Hartford's Top Decks", &[("TinyGuy", "1/39", top("Vex"))]);
        let body =
            real.split("<body>").nth(1).unwrap().replace('<', "\\u003c").replace('>', "\\u003e").replace('"', "\\\"");
        let html = format!("<html><head><title>Hartford's Top Decks | Riftbound</title></head><body><div id=root></div><script>self.__next_f.push([1,\"{body}\"])</script></body></html>");
        let (event, recs) =
            article_recs(&html, "https://playriftbound.com/en-us/news/hartfords-top-decks/", "2026-06-24");
        assert_eq!(event, "RQ Hartford");
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].player, "TinyGuy");
    }

    #[test]
    fn event_names() {
        let e = |t: &str| event_of(&format!("<h1>{t}</h1>"), "https://x/y/");
        assert_eq!(e("Los Angeles&#39; Top Decks"), "RQ Los Angeles");
        assert_eq!(e("Best Ofs for the European Championship"), "European Championship");
        assert_eq!(e("From Garen to Annie: RQ Houston’s Top Decks"), "RQ Houston");
        assert_eq!(e("Atlanta's Top Decks"), "RQ Atlanta");
        assert_eq!(e("The Best Decks out of Bologna"), "RQ Bologna");
        assert_eq!(event_of("<p>no heading</p>", "https://x/news/singapores-top-decks/"), "RQ Singapores");
    }

    /// A player name whose lowercase is longer in bytes ("İ") mustn't throw the reader off.
    #[test]
    fn names_that_change_length_when_lowercased_are_fine() {
        let html = article("Istanbul's Top Decks", &[("İlker", "1/2", top("Jinx"))]);
        let (_, recs) = article_recs(&html, "https://x/news/istanbuls-top-decks/", "2026-11-30");
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].player, "İlker");
    }

    #[test]
    fn finds_articles_in_the_site_map_newest_first() {
        let xml = r#"<?xml version="1.0"?><urlset>
<url><loc>https://playriftbound.com/en-us/news/organizedplay/vegas-top-decks/</loc><lastmod>2026-03-04T17:00:00.000Z</lastmod></url>
<url><loc>https://playriftbound.com/en-us/news/organizedplay/2026-regional-championship-info/</loc><lastmod>2026-08-04T16:00:00.000Z</lastmod></url>
<url><loc>https://playriftbound.com/en-us/news/organizedplay/los-angeles-top-decks/</loc><lastmod>2026-09-30T16:00:00.000Z</lastmod></url>
<url><loc>https://playriftbound.com/en-us/news/organizedplay/best-ofs-for-the-european-championship/</loc><lastmod>2026-11-11T17:00:00.000Z</lastmod></url>
<url><loc>https://playriftbound.com/en-us/news/organizedplay/the-best-decks-out-of-bologna/</loc><lastmod>2026-02-25T17:00:00.000Z</lastmod></url>
</urlset>"#;
        let a = articles_in(xml);
        assert_eq!(
            a.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(),
            ["2026-11-11", "2026-09-30", "2026-03-04", "2026-02-25"]
        );
        assert!(a[0].0.ends_with("best-ofs-for-the-european-championship/"));
    }

    #[test]
    fn a_crawl_reads_the_map_then_each_article() {
        let xml = "<urlset><url><loc>https://playriftbound.com/en-us/news/a-top-decks/</loc><lastmod>2026-10-01</lastmod></url><url><loc>https://playriftbound.com/en-us/news/b-top-decks/</loc><lastmod>2026-11-01</lastmod></url></urlset>".to_string();
        let a = article("A's Top Decks", &[("P1", "1/2", top("Jinx"))]);
        let b = article("B's Top Decks", &[("P2", "1/3", top("Ahri"))]);
        let fetch = |u: &str| -> Result<Got, String> {
            let body = if u == SITEMAP {
                xml.clone()
            } else if u.contains("/a-top") {
                a.clone()
            } else if u.contains("/b-top") {
                b.clone()
            } else {
                return Ok(Got { status: 404, ..Default::default() });
            };
            Ok(Got { status: 200, body, ..Default::default() })
        };
        let c = crawl(&fetch, &|_, _| {}).unwrap();
        assert_eq!(c.articles.iter().map(|x| x.event.as_str()).collect::<Vec<_>>(), ["RQ B", "RQ A"], "newest first");
        assert_eq!(c.found.len(), 2);
        assert!(c.report[0].ok && c.report[0].note.contains("2 articles"));
        // turned away at the site map: said plainly
        let refuse =
            |_: &str| -> Result<Got, String> { Ok(Got { status: 403, body: "no".into(), ..Default::default() }) };
        let (why, rep) = crawl(&refuse, &|_, _| {}).err().unwrap();
        assert!(why.contains("refused the request (403)"), "{why}");
        assert!(!rep[0].ok);
    }

    #[test]
    fn dates() {
        assert_eq!(ymd(1_796_342_400), "2026-12-04");
        assert_eq!(ymd(0), "");
    }
}
