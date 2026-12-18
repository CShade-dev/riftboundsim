//! Decks from the web, for the deck builder ("decks like this"), theorycraft and meta updates.
//!
//! Two sources, each read in turn and each reporting how it went (see [`report`]):
//! - **Piltover Archive** (piltoverarchive.com). Its robots rules allow reading the deck list
//!   pages and deck pages. Every deck page carries the deck's code (Piltover Archive's own
//!   format, which the engine reads), so nothing depends on the page layout. Lists are
//!   community-written; a placing is read from the title when it has one ("1st", "Top 8",
//!   "#7", "Best of").
//! - **riftdecks.com**: tournament results with placings. It turns many apps away (a Cloudflare
//!   browser check, 403). It gets one honest request; a refusal is reported, not worked around.
//!
//! Requests say who they're from (the user agent ends "riftbound-sim"), are spaced out, and
//! happen at most once a day unless you press Refresh. Results are cached in `webdecks.json`.
//! [`probe`] is the quick source test: a list page and a deck page from each source.

use crate::net::{self, Got};
use rb_engine::catalog::catalog;
use rb_engine::decks::{self, Deck};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

const FILE: &str = "webdecks.json";
const MAX_AGE: u64 = 24 * 3600;
/// Pause between requests to the same site.
const GAP_MS: u64 = 300;

const PA: &str = "https://piltoverarchive.com";
pub const PA_NAME: &str = "Piltover Archive";
const PA_PAGES: usize = 4;
const PA_MAX: usize = 96;

const RD: &str = "https://riftdecks.com";
pub const RD_NAME: &str = "riftdecks.com";
/// riftdecks pages that list decks or tournaments.
const RD_INDEXES: &[&str] = &["/riftbound-metagame", "/riftbound-tournaments", "/riftbound-decks", "/"];
const RD_TOURNAMENTS: usize = 12;
const RD_MAX: usize = 120;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WebDeck {
    pub url: String,
    pub title: String,
    /// "1st", "Top8", "Best of"... when the page or title says
    #[serde(default)]
    pub place: String,
    /// the list: a deck code or a text deck list (re-imported on load)
    pub text: String,
    /// which source it came from (`PA_NAME`, `RD_NAME`)
    #[serde(default)]
    pub source: String,
}

/// How one source went.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct SourceReport {
    pub name: String,
    pub ok: bool,
    pub decks: usize,
    pub requests: usize,
    /// what happened, in a sentence ("96 decks", "asks for a browser check (Cloudflare)...")
    pub note: String,
    /// request-level details for a copied report: status, server, time, size
    #[serde(default)]
    pub detail: Vec<String>,
}

#[derive(Serialize, Deserialize, Default)]
struct Cache {
    fetched: u64,
    decks: Vec<WebDeck>,
    #[serde(default)]
    report: Vec<SourceReport>,
}

#[derive(Default)]
struct State {
    cache: Cache,
    parsed: Vec<(WebDeck, Deck)>,
    running: bool,
    progress: (usize, usize),
    /// what's being read now ("Piltover Archive")
    reading: String,
    error: Option<String>,
    loaded: bool,
    /// the source test: running, and its results
    probing: bool,
    probe: Option<(u64, Vec<SourceReport>)>,
    /// when the last read started (a failed read is tried again an hour later)
    tried: u64,
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();
fn st() -> &'static Mutex<State> {
    STATE.get_or_init(|| Mutex::new(State::default()))
}

fn parse_all(c: &Cache) -> Vec<(WebDeck, Deck)> {
    c.decks
        .iter()
        .filter_map(|w| decks::import(&w.text).ok().map(|im| (w.clone(), im.deck)))
        .filter(|(_, d)| d.legend.is_some() && d.main_count() >= 20)
        .collect()
}

/// Load the cache (once) and refresh it in the background if it's missing or a day old.
pub fn ensure() {
    let mut s = st().lock().unwrap();
    if !s.loaded {
        s.loaded = true;
        if let Some(c) =
            std::fs::read_to_string(net::cache_path(FILE)).ok().and_then(|t| serde_json::from_str::<Cache>(&t).ok())
        {
            s.parsed = parse_all(&c);
            s.cache = c;
        }
    }
    let now = net::now();
    if !s.running
        && (s.error.is_none() || now.saturating_sub(s.tried) > 3600)
        && now.saturating_sub(s.cache.fetched) > MAX_AGE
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
        let r = crawl(
            &|u| net::fetch(u),
            &|done, of, what| {
                let mut s = st().lock().unwrap();
                s.progress = (done, of);
                s.reading = what.to_string();
            },
            false,
        );
        let mut s = st().lock().unwrap();
        s.running = false;
        s.progress = (0, 0);
        s.reading.clear();
        match r {
            Ok(c) => {
                net::write_cache(FILE, &serde_json::to_string(&c).unwrap_or_default());
                s.parsed = parse_all(&c);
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

/// The source test: a list page and a deck page from each source, nothing saved.
pub fn probe() {
    {
        let mut s = st().lock().unwrap();
        if s.probing {
            return;
        }
        s.probing = true;
    }
    std::thread::spawn(|| {
        let rep = match crawl(&|u| net::fetch(u), &|_, _, _| {}, true) {
            Ok(c) => c.report,
            Err((_, r)) => r,
        };
        let mut s = st().lock().unwrap();
        s.probing = false;
        s.probe = Some((net::now(), rep));
    });
}
/// (testing now, the last test's time and results)
pub fn probe_status() -> (bool, Option<(u64, Vec<SourceReport>)>) {
    let s = st().lock().unwrap();
    (s.probing, s.probe.clone())
}
/// Screenshots: a source test result as it looks when riftdecks.com turns the app away.
pub fn demo_probe() {
    let mut s = st().lock().unwrap();
    s.probe = Some((net::now(), vec![
        SourceReport { name: PA_NAME.into(), ok: true, decks: 2, requests: 3, note: "2 decks".into(), detail: vec!["GET https://piltoverarchive.com/decks?page=1 → 200 · 412 ms · 380 KB · server Vercel".into()] },
        SourceReport { name: RD_NAME.into(), ok: false, decks: 0, requests: 1, note: "riftdecks.com asks for a browser check (Cloudflare), which apps can't pass (403)".into(), detail: vec!["GET https://riftdecks.com/riftbound-metagame → 403 · 95 ms · 6 KB · server cloudflare · Cloudflare browser check".into()] },
    ]));
}

/// How each source went in the last read.
pub fn report() -> Vec<SourceReport> {
    st().lock().unwrap().cache.report.clone()
}
/// The source being read now (empty when idle).
pub fn reading() -> String {
    st().lock().unwrap().reading.clone()
}

/// One line for a source: "Piltover Archive: works · 96 decks", "riftdecks.com asks for a browser check…".
pub fn source_line(r: &SourceReport) -> String {
    if r.ok {
        return format!("{}: works · {}", r.name, r.note);
    }
    let host = if r.name == PA_NAME { "piltoverarchive.com" } else { r.name.as_str() };
    if r.note.starts_with(host) {
        r.note.clone()
    } else {
        format!("{}: {}", r.name, r.note)
    }
}

/// A source test or last read as text to paste somewhere.
pub fn report_text(when: u64, rep: &[SourceReport]) -> String {
    let mut out = format!(
        "riftbound-sim {} · deck sources, checked {}\n",
        env!("CARGO_PKG_VERSION"),
        if when == 0 { "now".into() } else { net::ago(when) }
    );
    for r in rep {
        out += &format!(
            "\n{} — {} ({} requests): {}\n",
            r.name,
            if r.ok { "works" } else { "doesn't work" },
            r.requests,
            r.note
        );
        for d in &r.detail {
            out += &format!("  {d}\n");
        }
    }
    out
}

/// Read every source. `quick`: one list page and one or two deck pages each (the source test).
/// `Err` carries the reason and the reports when no source gave a single deck.
fn crawl(
    fetch: &dyn Fn(&str) -> Result<Got, String>,
    progress: &dyn Fn(usize, usize, &str),
    quick: bool,
) -> Result<Cache, (String, Vec<SourceReport>)> {
    let mut out = vec![];
    let mut report = vec![];
    for (name, f) in [
        (
            PA_NAME,
            piltover
                as fn(
                    &dyn Fn(&str) -> Result<Got, String>,
                    &dyn Fn(usize, usize, &str),
                    bool,
                    &mut Vec<WebDeck>,
                ) -> SourceReport,
        ),
        (RD_NAME, riftdecks),
    ] {
        progress(0, 0, name);
        let before = out.len();
        let mut r = f(fetch, progress, quick, &mut out);
        r.decks = out.len() - before;
        r.ok = r.decks > 0;
        if r.ok && r.note.is_empty() {
            r.note = format!("{} deck{}", r.decks, if r.decks == 1 { "" } else { "s" });
        }
        report.push(r);
    }
    if out.is_empty() {
        let why = report.iter().map(|r| r.note.clone()).collect::<Vec<_>>().join(" · ");
        return Err((if why.is_empty() { "No decks found.".into() } else { why }, report));
    }
    Ok(Cache { fetched: net::now(), decks: out, report })
}

/// One request, with its outcome noted in the report. `Ok(body)` only for a 2xx page.
pub(crate) fn get(
    fetch: &dyn Fn(&str) -> Result<Got, String>,
    url: &str,
    r: &mut SourceReport,
) -> Result<String, String> {
    r.requests += 1;
    match fetch(url) {
        Ok(g) => {
            r.detail.push(format!(
                "GET {url} → {} · {} ms · {} KB{}{}",
                g.status,
                g.ms,
                g.body.len() / 1024,
                if g.server.is_empty() { String::new() } else { format!(" · server {}", g.server) },
                if g.challenge { " · Cloudflare browser check" } else { "" }
            ));
            if (200..300).contains(&g.status) {
                Ok(g.body)
            } else {
                Err(net::describe(url, &g))
            }
        }
        Err(e) => {
            r.detail.push(format!("GET {url} → no answer: {e}"));
            Err(e)
        }
    }
}

pub(crate) fn pause(quick: bool) {
    if !cfg!(test) {
        std::thread::sleep(std::time::Duration::from_millis(if quick { 100 } else { GAP_MS }));
    }
}

// ============================================================================ Piltover Archive

/// Deck page paths anywhere in a page (links or embedded data), in order, as "/decks/<uuid>".
/// Reads both the current "/decks/<uuid>" links and the older "/decks/view/<uuid>" ones.
fn pa_links(html: &str, out: &mut Vec<String>) {
    let key = "/decks/";
    let mut rest = html;
    while let Some(p) = rest.find(key) {
        let mut tail = &rest[p + key.len()..];
        if let Some(t) = tail.strip_prefix("view/") {
            tail = t;
        }
        let id: String = tail.chars().take_while(|c| c.is_ascii_hexdigit() || *c == '-').collect();
        let next = tail[id.len().min(tail.len())..].chars().next();
        // a whole uuid, not the start of a longer path segment
        if id.len() == 36 && id.matches('-').count() == 4 && !next.is_some_and(|c| c.is_ascii_alphanumeric()) {
            let path = format!("{key}{id}");
            if !out.contains(&path) {
                out.push(path);
            }
        }
        rest = &tail[id.len().min(tail.len())..];
    }
}

/// The deck code in a Piltover Archive deck page. First the `code=` of its deck-builder link, then
/// any long run of code letters that reads as a playable list (wherever the page puts it).
fn pa_code(html: &str) -> Option<String> {
    let b = html.as_bytes();
    let code_ch = |c: u8| c.is_ascii_uppercase() || (b'2'..=b'7').contains(&c);
    let ok =
        |cand: &str| decks::import(cand).ok().is_some_and(|im| im.deck.legend.is_some() && im.deck.main_count() >= 30);
    let mut rest = html;
    while let Some(p) = rest.find("code=") {
        let tail = &rest[p + 5..];
        let n = tail.bytes().take_while(|&c| code_ch(c)).count();
        if n >= 24 && ok(&tail[..n]) {
            return Some(tail[..n].to_string());
        }
        rest = &tail[n.min(tail.len())..];
    }
    let mut i = 0;
    while i < b.len() {
        if !code_ch(b[i]) {
            i += 1;
            continue;
        }
        let s = i;
        while i < b.len() && code_ch(b[i]) {
            i += 1;
        }
        // part of a longer word (lowercase or other digits right next to it) isn't a code
        let clean = (s == 0 || !b[s - 1].is_ascii_alphanumeric()) && (i == b.len() || !b[i].is_ascii_alphanumeric());
        if clean && i - s >= 24 && ok(&html[s..i]) {
            return Some(html[s..i].to_string());
        }
    }
    None
}

/// No code on the page: read the list from the card pictures instead. Sections come from the
/// headings ("Legend", "Champion", "Main Deck", "Battlefields", "Runes", "Sideboard"), cards from
/// image names ("/cards/OGN-247.webp"), copies from a "×6" after the picture (1 when there's none).
fn pa_images(html: &str) -> Option<String> {
    let cat = catalog();
    // byte offsets into `html` itself (lowercasing can change lengths): tags are lowercase there
    let low = html;
    #[derive(PartialEq, Clone, Copy)]
    enum S {
        Legend,
        Champion,
        Main,
        Bf,
        Rune,
        Side,
    }
    let mut secs: Vec<(S, Vec<(u32, usize)>)> = vec![];
    let mut i = 0;
    while i < low.len() {
        let next_h = low[i..].find("<h").map(|x| i + x);
        let next_img = low[i..].find("/cards/").map(|x| i + x);
        let next_x = low[i..].find('×').map(|x| i + x);
        let Some(at) = [next_h, next_img, next_x].into_iter().flatten().min() else { break };
        if Some(at) == next_h && !low[at + 2..].starts_with(|c: char| c.is_ascii_digit()) {
            i = at + 2;
            continue;
        }
        if Some(at) == next_h {
            let end = low[at..].find("</h").map(|x| at + x).unwrap_or(low.len());
            let text = webdecks_text(&html[at..end]).to_lowercase();
            let word: String =
                text.chars().filter(|c| c.is_alphabetic() || *c == ' ').collect::<String>().trim().to_string();
            let sec = match word.as_str() {
                "legend" | "legends" => Some(S::Legend),
                "champion" | "chosen champion" => Some(S::Champion),
                "main deck" | "main" | "units" | "spells" | "gear" | "deck" => Some(S::Main),
                "battlefields" | "battlefield" => Some(S::Bf),
                "runes" | "rune pool" => Some(S::Rune),
                "sideboard" => Some(S::Side),
                _ => None,
            };
            if let Some(sx) = sec {
                secs.push((sx, vec![]));
            }
            i = end + 2;
        } else if Some(at) == next_img {
            let tail = &html[at + 7..];
            let code: String = tail.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
            if let (Some(ix), Some(last)) = (cat.by_code(&code), secs.last_mut()) {
                last.1.push((1, ix));
            }
            i = at + 7 + code.len();
        } else {
            let tail = &html[at + '×'.len_utf8()..];
            let n: String = tail.trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
            if let (Ok(k), Some(last)) = (n.parse::<u32>(), secs.last_mut()) {
                if let Some(e) = last.1.last_mut() {
                    if (1..=12).contains(&k) {
                        e.0 = k;
                    }
                }
            }
            i = at + '×'.len_utf8();
        }
    }
    let main: u32 =
        secs.iter().filter(|s| matches!(s.0, S::Main | S::Champion)).flat_map(|s| s.1.iter()).map(|x| x.0).sum();
    if main < 30 || !secs.iter().any(|s| s.0 == S::Legend && !s.1.is_empty()) {
        return None;
    }
    let mut text = String::new();
    for (sx, v) in &secs {
        if v.is_empty() {
            continue;
        }
        text += match sx {
            S::Legend => "Legend:\n",
            S::Champion => "Champion:\n",
            S::Main => "Main Deck:\n",
            S::Bf => "Battlefields:\n",
            S::Rune => "Runes:\n",
            S::Side => "Sideboard:\n",
        };
        for (n, ix) in v {
            text += &format!("{n} {}\n", cat.get(*ix).full);
        }
        text.push('\n');
    }
    Some(text)
}
fn webdecks_text(s: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in s.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    decode(&out)
}

/// "1st", "2nd", "Top4", "Top8", "Top16", "Top32", "Top64" or "Best of" from a deck's title.
pub fn place_in_title(title: &str) -> String {
    let low = title.to_lowercase();
    let words: Vec<&str> = low.split(|c: char| !(c.is_alphanumeric() || c == '#')).filter(|w| !w.is_empty()).collect();
    let by_rank = |n: u32| -> Option<&'static str> {
        match n {
            1 => Some("1st"),
            2 => Some("2nd"),
            3..=4 => Some("Top4"),
            5..=8 => Some("Top8"),
            9..=16 => Some("Top16"),
            17..=32 => Some("Top32"),
            33..=64 => Some("Top64"),
            _ => None,
        }
    };
    for (k, w) in words.iter().enumerate() {
        // "1st", "22nd", "3rd", "7th"
        for suf in ["st", "nd", "rd", "th"] {
            if let Some(n) = w.strip_suffix(suf).and_then(|d| d.parse::<u32>().ok()) {
                if let Some(p) = by_rank(n) {
                    return p.into();
                }
            }
        }
        // "#7"
        if let Some(n) = w.strip_prefix('#').and_then(|d| d.parse::<u32>().ok()) {
            if let Some(p) = by_rank(n) {
                return p.into();
            }
        }
        // "top 8", "top8", "t8"
        let top = w
            .strip_prefix("top")
            .filter(|d| !d.is_empty())
            .or_else(|| w.strip_prefix('t').filter(|d| d.chars().all(|c| c.is_ascii_digit()) && !d.is_empty()))
            .or_else(|| (*w == "top").then(|| words.get(k + 1).copied()).flatten());
        if let Some(n) = top.and_then(|d| d.parse::<u32>().ok()) {
            if [4, 8, 16, 32, 64].contains(&n) {
                return format!("Top{n}");
            }
        }
    }
    if low.contains("best of") || low.contains("best-of") {
        return "Best of".into();
    }
    String::new()
}

/// One Piltover Archive deck page.
fn pa_deck(url: &str, html: &str) -> Option<WebDeck> {
    let code = pa_code(html).or_else(|| pa_images(html))?;
    let raw = html
        .find("<title>")
        .and_then(|a| html[a + 7..].find("</title>").map(|b| decode(html[a + 7..a + 7 + b].trim())))
        .unwrap_or_default();
    let raw = raw.split(" | Piltover").next().unwrap_or("").trim().to_string();
    let title = raw.rsplit_once(" by ").map(|x| x.0.trim().to_string()).filter(|t| !t.is_empty()).unwrap_or(raw);
    // emoji and brackets like 【】 that the fonts can't draw
    let title = rb_engine::top::plain(&title);
    let title = if title.is_empty() { url.rsplit('/').next().unwrap_or("").to_string() } else { title };
    Some(WebDeck { url: url.to_string(), place: place_in_title(&title), title, text: code, source: PA_NAME.into() })
}

fn piltover(
    fetch: &dyn Fn(&str) -> Result<Got, String>,
    progress: &dyn Fn(usize, usize, &str),
    quick: bool,
    out: &mut Vec<WebDeck>,
) -> SourceReport {
    let mut r = SourceReport { name: PA_NAME.into(), ..Default::default() };
    let mut links = vec![];
    for page in 1..=if quick { 1 } else { PA_PAGES } {
        match get(fetch, &format!("{PA}/decks?page={page}"), &mut r) {
            Ok(h) => pa_links(&h.replace("\\/", "/"), &mut links),
            Err(e) => {
                if links.is_empty() {
                    r.note = e;
                    return r;
                }
                break;
            }
        }
        pause(quick);
    }
    if links.is_empty() {
        r.note = "piltoverarchive.com: no deck links on the list page".into();
        return r;
    }
    let max = if quick { 2 } else { PA_MAX };
    let todo: Vec<String> = links.into_iter().take(max).collect();
    let mut unread = 0;
    for (k, l) in todo.iter().enumerate() {
        let url = format!("{PA}{l}");
        match get(fetch, &url, &mut r) {
            Ok(h) => match pa_deck(&url, &h) {
                Some(w) => out.push(w),
                None => unread += 1,
            },
            Err(e) => {
                r.note = e;
                if k == 0 {
                    return r;
                }
                break;
            }
        }
        progress(k + 1, todo.len(), PA_NAME);
        pause(quick);
    }
    if unread > 0 && out.is_empty() {
        r.note = format!(
            "piltoverarchive.com: {unread} deck page{} read, no deck list found in them",
            if unread == 1 { "" } else { "s" }
        );
    }
    r
}

// ============================================================================ riftdecks.com

fn riftdecks(
    fetch: &dyn Fn(&str) -> Result<Got, String>,
    progress: &dyn Fn(usize, usize, &str),
    quick: bool,
    out: &mut Vec<WebDeck>,
) -> SourceReport {
    let mut r = SourceReport { name: RD_NAME.into(), ..Default::default() };
    let mut deck_links: Vec<String> = vec![];
    let mut tour_links: Vec<String> = vec![];
    for ix in RD_INDEXES.iter().take(if quick { 1 } else { RD_INDEXES.len() }) {
        match get(fetch, &format!("{RD}{ix}"), &mut r) {
            Ok(h) => collect(&h, &mut deck_links, &mut tour_links),
            // turned away: say so and stop (no retrying, no other pages)
            Err(e) => {
                if deck_links.is_empty() {
                    r.note = e;
                    return r;
                }
                break;
            }
        }
        if deck_links.len() >= RD_MAX {
            break;
        }
        pause(quick);
    }
    if !quick {
        for t in tour_links.iter().take(RD_TOURNAMENTS) {
            if deck_links.len() >= RD_MAX {
                break;
            }
            if let Ok(h) = get(fetch, &format!("{RD}{t}"), &mut r) {
                let mut ignore = vec![];
                collect(&h, &mut deck_links, &mut ignore);
            }
            pause(quick);
        }
    }
    if deck_links.is_empty() {
        r.note = "riftdecks.com: no deck links found (the site layout may have changed)".into();
        return r;
    }
    deck_links.truncate(if quick { 1 } else { RD_MAX });
    let n = deck_links.len();
    let before = out.len();
    for (k, l) in deck_links.iter().enumerate() {
        let url = format!("{RD}{l}");
        match get(fetch, &url, &mut r) {
            Ok(h) => {
                if let Some(w) = parse_deck_page(&url, &h) {
                    out.push(w);
                }
            }
            Err(e) => {
                r.note = e;
                break;
            }
        }
        progress(k + 1, n, RD_NAME);
        pause(quick);
    }
    if out.len() == before && r.note.is_empty() {
        r.note =
            "riftdecks.com: deck pages were found but none could be read (the site layout may have changed)".into();
    }
    r
}

/// Deck and tournament links in a page (site-relative paths, de-duplicated, in page order).
fn collect(html: &str, decks: &mut Vec<String>, tours: &mut Vec<String>) {
    let mut rest = html;
    while let Some(p) = rest.find("href=") {
        rest = &rest[p + 5..];
        let q = rest.chars().next().unwrap_or(' ');
        if q != '"' && q != '\'' {
            continue;
        }
        let Some(end) = rest[1..].find(q) else { break };
        let mut h = rest[1..1 + end].to_string();
        rest = &rest[1 + end..];
        if let Some(x) = h.strip_prefix(RD) {
            h = x.to_string();
        }
        let h = h.split(['?', '#']).next().unwrap_or("").to_string();
        let is_deck = h.starts_with("/riftbound-metagame/deck-")
            && h.rsplit('-').next().is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
        let is_tour = h.starts_with("/riftbound-tournaments/") && h.contains("tournament-decks-");
        if is_deck && !decks.contains(&h) {
            decks.push(h);
        } else if is_tour && !tours.contains(&h) {
            tours.push(h);
        }
    }
}

/// Visible text of a page, one line per text node.
pub fn page_lines(html: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut i = 0;
    let b = html.as_bytes();
    let mut skip_until: Option<&str> = None;
    while i < b.len() {
        if let Some(end) = skip_until {
            match html[i..].to_ascii_lowercase().find(end) {
                Some(p) => {
                    i += p + end.len();
                    skip_until = None;
                    continue;
                }
                None => break,
            }
        }
        if b[i] == b'<' {
            let close = html[i..].find('>').map(|p| i + p + 1).unwrap_or(b.len());
            let tag = html[i..close].to_ascii_lowercase();
            if tag.starts_with("<script") {
                skip_until = Some("</script>");
            } else if tag.starts_with("<style") {
                skip_until = Some("</style>");
            }
            if !cur.trim().is_empty() {
                out.push(decode(cur.trim()));
            }
            cur.clear();
            i = close;
            continue;
        }
        let ch = html[i..].chars().next().unwrap();
        cur.push(ch);
        i += ch.len_utf8();
    }
    if !cur.trim().is_empty() {
        out.push(decode(cur.trim()));
    }
    out.into_iter().map(|s| s.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|s| !s.is_empty()).collect()
}

pub(crate) fn decode(s: &str) -> String {
    let mut t = s
        .replace("&amp;", "&")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&quot;", "\"")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&middot;", "·")
        .replace("&#183;", "·");
    // the site swaps some Latin letters in player names for look-alike Cyrillic ones; card names are plain
    t = t.replace('\u{2019}', "'");
    t
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Sec {
    None,
    Legend,
    Champion,
    Main,
    Bf,
    Rune,
    Side,
}

fn heading(l: &str) -> Option<Sec> {
    let low = l.to_lowercase();
    let word = low.split(" (").next().unwrap_or("").trim().trim_end_matches(':');
    let counted = low.contains('(') && low.trim_end().ends_with(')');
    let s = match word {
        "legend" | "legends" => Sec::Legend,
        "champion" | "chosen champion" => Sec::Champion,
        "unit" | "units" | "gear" | "gears" | "spell" | "spells" | "main deck" | "main" => Sec::Main,
        "battlefield" | "battlefields" => Sec::Bf,
        "rune" | "runes" => Sec::Rune,
        "sideboard" | "side deck" => Sec::Side,
        _ => return None,
    };
    if counted || l.ends_with(':') {
        Some(s)
    } else {
        None
    }
}

fn count_of(s: &str) -> Option<u32> {
    let t = s.trim().trim_matches('·').trim().trim_start_matches(['x', 'X']).trim();
    t.parse::<u32>().ok().filter(|n| (1..=12).contains(n))
}

/// Read one deck page into a text list. `None` if it doesn't look like a deck.
pub fn parse_deck_page(url: &str, html: &str) -> Option<WebDeck> {
    let cat = catalog();
    let lines = page_lines(html);
    let title = html
        .find("<title>")
        .and_then(|a| html[a + 7..].find("</title>").map(|b| decode(html[a + 7..a + 7 + b].trim())))
        .unwrap_or_default();
    let title = title.split(" | ").next().unwrap_or("").trim().to_string();
    let mut secs: Vec<(Sec, Vec<(u32, usize)>)> = vec![];
    let mut sec = Sec::None;
    let mut k = 0;
    while k < lines.len() {
        let l = &lines[k];
        if l.eq_ignore_ascii_case("visual decklist") {
            break;
        }
        if let Some(s) = heading(l) {
            sec = s;
            secs.push((s, vec![]));
            k += 1;
            continue;
        }
        if sec != Sec::None {
            // "rare · 3 · Guardian Angel · $1.82 · calm" on one line
            let parts: Vec<&str> = l.split('·').map(|x| x.trim()).collect();
            let mut hit = None;
            if parts.len() >= 2 {
                for j in 0..parts.len() - 1 {
                    if let (Some(n), Some(i)) = (count_of(parts[j]), cat.by_name(parts[j + 1])) {
                        hit = Some((n, i));
                        break;
                    }
                }
            }
            // or spread over lines: "3" then "Guardian Angel" (maybe with a "·" line between)
            if hit.is_none() {
                if let Some(n) = count_of(l) {
                    for d in 1..=2 {
                        if let Some(nx) = lines.get(k + d) {
                            if let Some(i) = cat.by_name(nx) {
                                hit = Some((n, i));
                                k += d;
                                break;
                            }
                            if nx != "·" {
                                break;
                            }
                        }
                    }
                }
            }
            if let Some(h) = hit {
                if let Some(last) = secs.last_mut() {
                    last.1.push(h);
                }
            }
        }
        k += 1;
    }
    let total: u32 = secs.iter().filter(|s| s.0 != Sec::Side).flat_map(|s| s.1.iter()).map(|x| x.0).sum();
    let mut text = String::new();
    if total >= 20 {
        for (s, v) in &secs {
            if v.is_empty() {
                continue;
            }
            text.push_str(match s {
                Sec::Legend => "Legend:\n",
                Sec::Champion => "Champion:\n",
                Sec::Main | Sec::None => "Main Deck:\n",
                Sec::Bf => "Battlefields:\n",
                Sec::Rune => "Runes:\n",
                Sec::Side => "Sideboard:\n",
            });
            for (n, i) in v {
                text.push_str(&format!("{n} {}\n", cat.get(*i).full));
            }
            text.push('\n');
        }
    } else {
        // fallback: the "Visual Decklist" block, "x 3" / "Card Name" pairs; zones come from card types
        let start = lines.iter().position(|l| l.eq_ignore_ascii_case("visual decklist"))?;
        let mut seen_champ = false;
        let mut k = start;
        let mut out: Vec<(u32, usize)> = vec![];
        while k + 1 < lines.len() {
            if lines[k].to_lowercase().starts_with("sideboard") {
                break;
            }
            if lines[k].starts_with('x') || lines[k].starts_with('X') {
                if let (Some(n), Some(i)) = (count_of(&lines[k]), cat.by_name(&lines[k + 1])) {
                    out.push((n, i));
                    k += 2;
                    continue;
                }
            }
            k += 1;
        }
        if out.iter().map(|x| x.0).sum::<u32>() < 20 {
            return None;
        }
        // the visual list repeats the champion: the first single copy of a champion unit is it
        text.push_str("Main Deck:\n");
        for (n, i) in out {
            let c = cat.get(i);
            if !seen_champ && n == 1 && c.is_champion_unit() {
                seen_champ = true;
                text.push_str(&format!("\nChampion:\n1 {}\n\nMain Deck:\n", c.full));
                continue;
            }
            text.push_str(&format!("{n} {}\n", c.full));
        }
    }
    let place = ["1st", "2nd", "3rd", "4th", "Top4", "Top8", "Top16", "Top32", "Top64"]
        .iter()
        .find(|p| lines.iter().take(400).any(|l| l == *p || l.starts_with(&format!("{p} "))))
        .map(|s| s.to_string())
        .unwrap_or_default();
    Some(WebDeck {
        url: url.to_string(),
        title: if title.is_empty() { url.rsplit('/').next().unwrap_or("").to_string() } else { title },
        place,
        text,
        source: RD_NAME.into(),
    })
}

// ============================================================================ one link

/// A Piltover Archive link pasted into the import box: `Some(page url)` for a deck page,
/// or the code itself for a deck-builder link (no request needed).
pub enum Link {
    Page(String),
    Code(String),
}
pub fn link_of(text: &str) -> Option<Link> {
    let t = text.trim();
    if t.contains(char::is_whitespace)
        || !(t.starts_with("http") || t.starts_with("piltoverarchive.com") || t.starts_with("www."))
    {
        return None;
    }
    if !t.contains("piltoverarchive.com") {
        return None;
    }
    if let Some(p) = t.find("code=") {
        let c: String = t[p + 5..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        if c.len() >= 24 {
            return Some(Link::Code(c));
        }
    }
    let mut v = vec![];
    pa_links(t, &mut v);
    v.first().map(|path| Link::Page(format!("{PA}{path}")))
}
static LINK: OnceLock<Mutex<(String, Option<Result<WebDeck, String>>)>> = OnceLock::new();
fn link_st() -> &'static Mutex<(String, Option<Result<WebDeck, String>>)> {
    LINK.get_or_init(|| Mutex::new((String::new(), None)))
}
/// Read one deck page in the background (once per url); `link_result` has it when done.
pub fn read_link(url: &str) {
    {
        let mut s = link_st().lock().unwrap();
        if s.0 == url {
            return;
        }
        *s = (url.to_string(), None);
    }
    let u = url.to_string();
    std::thread::spawn(move || {
        let mut r = SourceReport { name: PA_NAME.into(), ..Default::default() };
        let res = get(&|x| net::fetch(x), &u, &mut r)
            .and_then(|h| pa_deck(&u, &h).ok_or_else(|| "No deck list found on that page".to_string()));
        let mut s = link_st().lock().unwrap();
        if s.0 == u {
            s.1 = Some(res);
        }
    });
}
/// The last link read: (url, None while reading, else the deck or why not).
pub fn link_result() -> (String, Option<Result<WebDeck, String>>) {
    link_st().lock().unwrap().clone()
}

/// How a cached deck relates to the deck being built.
pub struct Similar {
    pub idx: usize,
    pub shared: u32,
    pub of: u32,
    pub same_legend: bool,
}

/// Cached decks ranked by how many main-deck cards (counting copies) they share with `d`.
pub fn similar(d: &Deck, n: usize) -> Vec<Similar> {
    let s = st().lock().unwrap();
    let mine: HashMap<usize, u32> = d.main_with_champion().into_iter().collect();
    let mut v: Vec<Similar> = s
        .parsed
        .iter()
        .enumerate()
        .map(|(k, (_, w))| {
            let theirs = w.main_with_champion();
            let shared = theirs.iter().map(|(i, c)| (*c).min(*mine.get(i).unwrap_or(&0))).sum();
            Similar {
                idx: k,
                shared,
                of: theirs.iter().map(|x| x.1).sum(),
                same_legend: d.legend.is_some() && d.legend == w.legend,
            }
        })
        .filter(|x| x.shared > 0 || x.same_legend)
        .collect();
    v.sort_by_key(|x| (std::cmp::Reverse(x.shared * 2 + if x.same_legend { 8 } else { 0 }), x.idx));
    v.truncate(n);
    v
}
pub fn deck(k: usize) -> Option<(WebDeck, Deck)> {
    st().lock().unwrap().parsed.get(k).cloned()
}
/// How many cached decks play a card, and their average copies.
pub fn usage(i: usize) -> (usize, usize, f32) {
    let s = st().lock().unwrap();
    let n = s.parsed.len();
    let with: Vec<u32> = s
        .parsed
        .iter()
        .filter_map(|(_, d)| {
            let c = d.main_with_champion().iter().find(|x| x.0 == i).map(|x| x.1).unwrap_or(0)
                + d.bfs.iter().filter(|&&b| b == i).count() as u32
                + (d.legend == Some(i)) as u32;
            (c > 0).then_some(c)
        })
        .collect();
    (with.len(), n, if with.is_empty() { 0.0 } else { with.iter().sum::<u32>() as f32 / with.len() as f32 })
}
/// (decks cached, when fetched, fetching now, (decks read, decks to read), last error)
pub fn status() -> (usize, u64, bool, (usize, usize), Option<String>) {
    let s = st().lock().unwrap();
    (s.parsed.len(), s.cache.fetched, s.running, s.progress, s.error.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    const PAGE: &str = r#"<html><head><title>Vex, Gloomist by Tester | RiftDecks</title><script>var x = "<div>3 Gust</div>";</script></head><body>
<h1>Vex, Gloomist by Tester</h1><span>1st</span>
<h3>legend (1)</h3><div>uncommon <span>·</span> 1 · <a href="/c/1">Vex, Gloomist</a> · $1.00 · calm</div>
<h3>champion (1)</h3><div><span>epic</span><span>1</span><a>Vex, Apathetic</a><span>$18.94</span></div>
<h3>unit (12)</h3><div>common · 3 · Sunlit Guardian · $0.06 · calm</div><div>common · 3 · Mutated Mouser · $0.06 · calm</div><div>rare · 3 · Fizz, Trickster · $4.43 · chaos</div><div>epic · 2 · Vex, Apathetic · $24 · chaos</div>
<h3>spell (27)</h3><div>common · 3 · Charm · $0.42 · calm</div><div>common · 3 · Defy · $2.56 · calm</div><div>common · 3 · En Garde · $0.2 · calm</div><div>common · 3 · Stacked Deck · $0.2 · chaos</div><div>common · 3 · Discipline · $0.2 · calm</div><div>common · 3 · Rebuke · $0.2 · chaos</div><div>common · 3 · Gust · $0.2 · chaos</div><div>common · 3 · Back Off · $0.2 · calm</div><div>common · 3 · Hard Bargain · $0.2 · chaos</div><div>common · 1 · Ember Monk · $0.1 · chaos</div>
<h3>battlefields (3)</h3><div>uncommon · 1 · Bandle Tree · $0.22 · colorless</div><div>uncommon · 1 · Fortified Position · $0.1</div><div>uncommon · 1 · Startipped Peak · $0.1</div>
<h3>runes (12)</h3><div>showcase · 6 · Calm Rune · $0.10</div><div>showcase · 6 · Chaos Rune · $0.10</div>
<h3>sideboard (2)</h3><div>rare · 2 · Decree of Focus · $0.47 · calm</div>
<h2>Visual Decklist</h2><div>x 3</div><div>Gust</div>
<a href="/riftbound-metagame/deck-vex-gloomist-353995">deck</a><a href='https://riftdecks.com/riftbound-tournaments/foo-tournament-decks-19869?x=1'>t</a>
</body></html>"#;
    #[test]
    fn reads_a_deck_page() {
        let w = parse_deck_page("https://riftdecks.com/riftbound-metagame/deck-vex-gloomist-1", PAGE).expect("parsed");
        assert_eq!(w.title, "Vex, Gloomist by Tester");
        assert_eq!(w.place, "1st");
        let d = decks::from_text(&w.text).unwrap().deck;
        assert_eq!(catalog().get(d.legend.unwrap()).full, "Vex, Gloomist");
        assert_eq!(catalog().get(d.champion.unwrap()).full, "Vex, Apathetic");
        assert_eq!(d.main_count(), 40, "{}", w.text);
        assert_eq!((d.bfs.len(), d.rune_count(), d.side.iter().map(|x| x.1).sum::<u32>()), (3, 12, 2));
    }
    use rb_engine::cards::DeckId;

    // ---- Piltover Archive
    fn uuid(k: u32) -> String {
        format!("{k:08x}-b2d7-496f-8264-df343938c2b6")
    }
    /// A list page the way a Next.js site sends it: real links, and the same paths again inside
    /// embedded data with escaped quotes.
    fn pa_list(ids: &[u32]) -> String {
        let mut h = String::from("<html><body><h1>Decks</h1>");
        for &k in ids {
            h += &format!("<a href=\"/decks/{}\"><span>UNLOGNVENRADSFD</span></a>", uuid(k));
        }
        h += "<a href=\"/decks?page=2\">2</a><a href=\"/decks/new\">New</a>";
        h += "<script>self.__next_f.push([1,\"";
        for &k in ids {
            h += &format!("{{\\\"href\\\":\\\"/decks/view/{}\\\"}}", uuid(k));
        }
        h + "\"])</script></body></html>"
    }
    fn pa_page(title: &str, author: &str, code: &str) -> String {
        format!("<html><head><title>{title} by {author} | Piltover Archive</title><meta name=\"x\" content=\"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567ABCD\"></head><body><h1>{title}</h1><span>UNLOGNVENRADSFD</span><a href=\"/deckbuilder?code={code}\">Build</a><a>Export</a></body></html>")
    }
    fn code_of(d: DeckId) -> String {
        Deck::from_list(&d.list()).to_code().unwrap()
    }

    #[test]
    fn piltover_links_and_deck_pages() {
        let mut v = vec![];
        pa_links(&pa_list(&[1, 2, 3, 2]), &mut v);
        assert_eq!(
            v,
            vec![format!("/decks/{}", uuid(1)), format!("/decks/{}", uuid(2)), format!("/decks/{}", uuid(3))],
            "new and old link styles, one each"
        );
        let w = pa_deck(
            "https://piltoverarchive.com/decks/view/x",
            &pa_page(
                "【Regional Qualifier】Hartford - #7 (Tester)",
                "Piltover Archive (System)",
                &code_of(DeckId::Jinx),
            ),
        )
        .expect("read");
        assert_eq!(
            w.title, "[Regional Qualifier]Hartford - #7 (Tester)",
            "brackets the fonts can't draw become plain ones"
        );
        assert_eq!((w.place.as_str(), w.source.as_str()), ("Top8", PA_NAME));
        let d = decks::import(&w.text).unwrap().deck;
        assert_eq!(catalog().get(d.legend.unwrap()).full, "Jinx, Loose Cannon");
        assert_eq!(d.main_count(), 40);
        // a title with " by " in it keeps everything before the author
        let w = pa_deck("u", &pa_page("Death by a Thousand Cuts", "Someone", &code_of(DeckId::Viktor))).unwrap();
        assert_eq!(w.title, "Death by a Thousand Cuts");
        // no code: not a deck
        assert!(pa_deck("u", "<title>Nothing | Piltover Archive</title>").is_none());
    }

    /// A real Piltover Archive deck (Dec 2026): its title and its Build link exactly as the page has them.
    const PA_REAL_CODE: &str = "CQAAAAAAAAAAEAIAAMAH4AIDAEAQKAAAAQAQGAAAMEBQIAAAOAAJMAIAZIAQCBIAABPQCBQAABUQMAIAAAAJYAIBAMAABDABAICAAADYACAACAIFAAAFGAIFAEAHCAIGAAAFKBQBAAAABKQCAMBQAADJACFQCAERAEBQIAAAL4AI2AIA5QAQCBABACHQCAQFAAAFCAFEAEBAMAAANIAKIAIAAMBAAAAASEAQBKIBAECQAACVAEDAAADFAEBAGAAANEAIQAIBAQAQBDYB";
    #[test]
    fn a_real_piltover_deck_page_reads() {
        let html = format!("<html><head><title>【THE BEST KHA´ZIX】🟠🟣 Post Ban by TCGPrizmatic | Piltover Archive</title></head><body>\
            <span>UNLOGNVENRADSFD</span><p>2.1k</p><a href=\"https://piltoverarchive.com/deckbuilder?code={PA_REAL_CODE}\">Build</a></body></html>");
        let w = pa_deck("https://piltoverarchive.com/decks/view/4b0150a1-b2d7-496f-8264-df343938c2b6", &html)
            .expect("read");
        assert_eq!(w.title, "[THE BEST KHA'ZIX] Post Ban", "emoji and 【】 are dropped for the fonts");
        assert_eq!(w.place, "");
        let d = decks::import(&w.text).unwrap().deck;
        let c = catalog();
        assert_eq!(c.get(d.legend.unwrap()).full, "Kha'Zix, Voidreaver");
        assert_eq!(c.get(d.champion.unwrap()).full, "Kha'Zix, Mutating Horror");
        assert_eq!((d.main_count(), d.rune_count(), d.side.iter().map(|x| x.1).sum::<u32>()), (40, 12, 10));
        let mut bfs: Vec<String> = d.bfs.iter().map(|&b| c.get(b).full.clone()).collect();
        bfs.sort();
        assert_eq!(bfs, vec!["Packed Amphitheater", "Sandswept Tomb", "Zaun Warrens"]);
        assert!(!d.validate().iter().any(|i| i.error));
    }

    /// A deck page with no code anywhere: the list comes from the card pictures (Dec 2026 layout).
    #[test]
    fn a_piltover_page_without_a_code_reads_from_its_pictures() {
        let c = catalog();
        let d = Deck::from_list(&DeckId::Jinx.list());
        let img = |i: usize, n: u32| {
            format!(
                "<div><img src=\"https://cdn.piltoverarchive.com/cards/{}.webp?width=3840\"/>{}</div>",
                c.get(i).key,
                if n > 1 { format!("<span>×{n}</span>") } else { String::new() }
            )
        };
        let mut h = String::from(
            "<html><head><title>Jinx test by Me | Piltover Archive</title></head><body><header>x</header>",
        );
        h += &format!("<h3>Legend<span>1</span></h3>{}", img(d.legend.unwrap(), 1));
        h += &format!("<h3>Champion<span>1</span></h3>{}", img(d.champion.unwrap(), 1));
        h += "<h3>Main Deck<span>39</span></h3>";
        for &(i, n) in &d.main {
            h += &img(i, n);
        }
        h += "<h3>Battlefields<span>3</span></h3>";
        for &b in &d.bfs {
            h += &img(b, 1);
        }
        h += "<h3>Runes<span>12</span></h3>";
        for &(r, n) in &d.runes {
            h += &img(r, n);
        }
        h += "</body></html>";
        let w = pa_deck("https://piltoverarchive.com/decks/x", &h).expect("read from pictures");
        let back = decks::import(&w.text).unwrap().deck;
        assert_eq!(
            (back.legend, back.champion, back.main_count(), back.bfs.len(), back.rune_count()),
            (d.legend, d.champion, d.main_count(), 3, 12),
            "{}",
            w.text
        );
    }

    #[test]
    fn pasted_links() {
        assert!(
            matches!(link_of("https://piltoverarchive.com/decks/a378f5db-f239-4993-9591-5ac39d2fe660"), Some(Link::Page(u)) if u == "https://piltoverarchive.com/decks/a378f5db-f239-4993-9591-5ac39d2fe660")
        );
        assert!(
            matches!(link_of("https://piltoverarchive.com/decks/view/a378f5db-f239-4993-9591-5ac39d2fe660?x=1"), Some(Link::Page(u)) if u.ends_with("/decks/a378f5db-f239-4993-9591-5ac39d2fe660"))
        );
        let code = code_of(DeckId::Jinx);
        assert!(
            matches!(link_of(&format!("https://piltoverarchive.com/deckbuilder?code={code}")), Some(Link::Code(c)) if c == code)
        );
        assert!(
            link_of("3 Gust").is_none() && link_of("https://riftdecks.com/x").is_none() && link_of(&code).is_none()
        );
    }

    #[test]
    fn placings_from_titles() {
        for (t, p) in [
            ("S3RQ - Hartford - 2nd - Diana - bsweitz", "2nd"),
            ("Shawn Dhaliwal 1st Place - Regional Qualifier: Houston", "1st"),
            ("【Regional Qualifier】Hartford - #7 (x)", "Top8"),
            ("Kai'Sa: CCS Weekend Top 8 (Stan)", "Top8"),
            ("Houston RQ Top4", "Top4"),
            ("Best of Vi Vancouver - 88th - Violetexe", "Best of"),
            ("Vancouver Best of Ahri", "Best of"),
            ("Houston Regional Qualifier Best-Of (TrinityJohn)", "Best of"),
            ("Controlled Bombing 3.0", ""),
            ("Token Control - Full Guide", ""),
            ("Jinx T16 list", "Top16"),
            ("Set 3 brew", ""),
        ] {
            assert_eq!(place_in_title(t), p, "{t}");
        }
    }

    // ---- the whole read, offline
    fn ok(body: &str) -> Result<Got, String> {
        Ok(Got { status: 200, body: body.into(), server: "test".into(), challenge: false, ms: 1 })
    }
    fn cf() -> Result<Got, String> {
        Ok(Got {
            status: 403,
            body: "<title>Just a moment...</title><script src=/cdn-cgi/challenge-platform/x></script>".into(),
            server: "cloudflare".into(),
            challenge: true,
            ms: 1,
        })
    }

    #[test]
    fn riftdecks_refusing_is_reported_and_piltover_still_works() {
        let seen = std::cell::RefCell::new(vec![]);
        let fetch = |u: &str| -> Result<Got, String> {
            seen.borrow_mut().push(u.to_string());
            if u.starts_with(RD) {
                return cf();
            }
            if u.contains("/decks?page=1") {
                return ok(&pa_list(&[1, 2]));
            }
            if u.contains("/decks?page=") {
                return ok("<html>no more</html>");
            }
            if u.ends_with(&uuid(1)) {
                return ok(&pa_page("Best of Rengar RQ Hartford", "mashallah", &code_of(DeckId::Jinx)));
            }
            ok(&pa_page("Spell Viktor", "me", &code_of(DeckId::Viktor)))
        };
        let c = crawl(&fetch, &|_, _, _| {}, false).unwrap();
        assert_eq!(c.decks.len(), 2);
        assert_eq!(c.decks[0].place, "Best of");
        let (pa, rd) = (&c.report[0], &c.report[1]);
        assert!(pa.ok && pa.decks == 2 && pa.note == "2 decks", "{pa:?}");
        assert!(!rd.ok && rd.requests == 1 && rd.note.contains("browser check"), "{rd:?}");
        assert_eq!(seen.borrow().iter().filter(|u| u.starts_with(RD)).count(), 1, "one request to a site that says no");
        assert!(rd.detail[0].contains("403") && rd.detail[0].contains("cloudflare"));
        // the copied report says it plainly
        let t = report_text(0, &c.report);
        assert!(t.contains("Piltover Archive — works") && t.contains("riftdecks.com — doesn't work"), "{t}");
    }

    #[test]
    fn nothing_anywhere_is_an_error_with_both_reasons() {
        let fetch = |u: &str| -> Result<Got, String> {
            if u.starts_with(RD) {
                cf()
            } else {
                Err("piltoverarchive.com: couldn't find the site (no internet, or DNS)".into())
            }
        };
        let (e, rep) = crawl(&fetch, &|_, _, _| {}, false).err().unwrap();
        assert!(e.contains("couldn't find the site") && e.contains("browser check"), "{e}");
        assert_eq!(rep.len(), 2);
        // and the quick test touches each source once or twice at most
        let n = std::cell::Cell::new(0);
        let count = |u: &str| -> Result<Got, String> {
            n.set(n.get() + 1);
            if u.starts_with(RD) {
                cf()
            } else if u.contains("?page=") {
                ok(&pa_list(&[1, 2, 3]))
            } else {
                ok(&pa_page("x", "y", &code_of(DeckId::Jinx)))
            }
        };
        let c = crawl(&count, &|_, _, _| {}, true).unwrap();
        assert_eq!((c.decks.len(), n.get()), (2, 4), "1 list + 2 decks + 1 riftdecks");
    }

    #[test]
    fn riftdecks_still_reads_when_it_answers() {
        let fetch = |u: &str| -> Result<Got, String> {
            if u.starts_with(PA) {
                Ok(Got { status: 404, ..Default::default() })
            } else if u.contains("deck-vex") {
                ok(PAGE)
            } else {
                ok(PAGE)
            }
        };
        let c = crawl(&fetch, &|_, _, _| {}, false).unwrap();
        assert_eq!(c.decks.len(), 1);
        assert_eq!((c.decks[0].source.as_str(), c.decks[0].place.as_str()), (RD_NAME, "1st"));
        assert!(!c.report[0].ok && c.report[0].note.contains("404"));
    }

    #[test]
    fn finds_links() {
        let (mut d, mut t) = (vec![], vec![]);
        collect(PAGE, &mut d, &mut t);
        assert_eq!(d, vec!["/riftbound-metagame/deck-vex-gloomist-353995".to_string()]);
        assert_eq!(t, vec!["/riftbound-tournaments/foo-tournament-decks-19869".to_string()]);
    }
}
