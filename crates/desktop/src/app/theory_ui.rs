//! Theorycraft: pick a legend, lock in a core of cards, and let the engine build a list around
//! them, tune it with AI-vs-AI games and test it against the 20 meta decks.

use super::decks_ui::{chip, clip_text, dots, status};
use super::*;
use rb_engine::catalog::{catalog, CardData};
use rb_engine::decks::Deck;
use rb_engine::theory::{self, Report, Settings, Shared};
use std::sync::atomic::Ordering;
use std::sync::Arc;

fn cd(i: usize) -> &'static CardData {
    catalog().get(i)
}

pub(super) const T_LEGEND: u8 = 0;
pub(super) const T_CARDS: u8 = 1;
pub(super) const T_RESULTS: u8 = 2;
pub(super) const T_START: u8 = 3;
/// Tuning time (seconds). Every game is Hard vs Hard (a few seconds each), so tuning needs minutes:
/// on 8 cores a swap takes about a minute to try. The long ones are for leaving it overnight.
pub(super) const TUNE: [(u32, &str); 7] =
    [(0, "Off"), (300, "5m"), (900, "15m"), (1800, "30m"), (3600, "1h"), (7200, "2h"), (28800, "8h")];
/// Games per meta deck for each swap tried: more is surer about each swap, but tries fewer in the time.
pub(super) const PER_SWAP: [u32; 3] = [4, 8, 16];
/// The AI on both sides of every theorycraft game. (Tests play Normal so they finish in seconds.)
pub(super) const LEVEL: ai::Level = ai::Level::Hard;
/// Final-test sizes (games per meta deck).
pub(super) const FINAL: [u32; 3] = [10, 20, 50];

/// A library deck to start from: where it was in the library (for the highlight), its name and a
/// copy of the list as it was when picked.
#[derive(Clone)]
pub(super) struct StartDeck {
    pub idx: usize,
    pub name: String,
    pub deck: Deck,
}
impl StartDeck {
    fn key(&self) -> (usize, String) {
        (self.idx, self.name.clone())
    }
}

pub(super) struct Theory {
    pub legend: Option<usize>,
    pub core: Vec<(usize, u32)>,
    pub tab: u8,
    pub search: String,
    pub results: Vec<usize>,
    results_key: String,
    pub scroll: [f32; 4],
    pub tune: u8,
    /// index into `PER_SWAP`
    pub per: u8,
    pub fin: u8,
    /// the library deck to start from (None: the closest list it knows)
    pub start: Option<StartDeck>,
    ran_start: Option<(usize, String)>,
    pending_start: Option<(usize, String)>,
    /// `LEVEL` (Normal in tests)
    pub level: ai::Level,
    pub job: Option<Arc<Shared>>,
    pub started: f64,
    pub report: Option<Report>,
    pub error: Option<String>,
    /// library index the report's deck was saved to
    pub saved: Option<usize>,
    /// the legend and core the report (or the run in progress) was made for
    pub ran_for: Option<(usize, Vec<(usize, u32)>)>,
    pending_for: Option<(usize, Vec<(usize, u32)>)>,
    /// legends you can build around, and the meta ranks of those in the top 20
    pub legends: Vec<usize>,
    pub ranks: Vec<(usize, u32)>,
    /// build only from cards in your collection; the setting the results on screen (and the run going) used
    pub owned_only: bool,
    ran_owned: bool,
    pending_owned: bool,
}

/// Each meta legend's rank in the meta in use.
pub(super) fn meta_ranks() -> Vec<(usize, u32)> {
    rb_engine::meta::entries().iter().filter_map(|m| m.deck().legend.map(|l| (l, m.rank))).collect()
}

impl Theory {
    pub fn new() -> Theory {
        crate::webdecks::ensure();
        let ranks = meta_ranks();
        Theory {
            legend: None,
            core: vec![],
            tab: T_LEGEND,
            search: String::new(),
            results: vec![],
            results_key: String::new(),
            scroll: [0.0; 4],
            tune: 1,
            per: 0,
            fin: 1,
            start: None,
            ran_start: None,
            pending_start: None,
            level: if cfg!(test) { ai::Level::Normal } else { LEVEL },
            job: None,
            started: 0.0,
            report: None,
            error: None,
            saved: None,
            ran_for: None,
            pending_for: None,
            legends: theory::legends(),
            ranks,
            owned_only: false,
            ran_owned: false,
            pending_owned: false,
        }
    }
    pub fn running(&self) -> bool {
        self.job.is_some()
    }
    pub fn refilter(&mut self) {
        let k = format!("{:?}|{}", self.legend, self.search.to_lowercase());
        if k == self.results_key {
            return;
        }
        self.results_key = k;
        let Some(l) = self.legend else {
            self.results.clear();
            return;
        };
        let q = self.search.trim().to_lowercase();
        let mut v: Vec<usize> = theory::pool(l)
            .into_iter()
            .filter(|&i| {
                let c = cd(i);
                q.is_empty()
                    || c.full.to_lowercase().contains(&q)
                    || c.tags.iter().any(|t| t.to_lowercase() == q)
                    || c.text.to_lowercase().contains(&q)
            })
            .collect();
        let order = |c: &CardData| {
            if c.is_unit() {
                0
            } else if c.ctype == "Spell" {
                1
            } else {
                2
            }
        };
        v.sort_by_key(|&i| {
            let c = cd(i);
            (!q.is_empty() && !c.full.to_lowercase().contains(&q), order(c), c.energy.unwrap_or(0), c.full.clone())
        });
        self.results = v;
        self.scroll[1] = 0.0;
    }
    pub fn copies(&self, i: usize) -> u32 {
        self.core.iter().find(|x| x.0 == i).map_or(0, |x| x.1)
    }
    pub fn add(&mut self, i: usize) -> Result<(), String> {
        let Some(l) = self.legend else { return Err("Choose a legend first.".into()) };
        theory::fits(l, i)?;
        let lim = cd(i).copy_limit().min(3);
        let total: u32 = self.core.iter().map(|x| x.1).sum();
        if total >= 40 {
            return Err("The core is already 40 cards.".into());
        }
        if cd(i).is_signature()
            && self.copies(i) == 0
            && self.core.iter().filter(|x| cd(x.0).is_signature()).map(|x| x.1).sum::<u32>() >= 3
        {
            return Err("At most 3 Signature cards in a deck.".into());
        }
        match self.core.iter_mut().find(|x| x.0 == i) {
            Some(x) => {
                if x.1 >= lim {
                    return Err(format!(
                        "{} is already at {lim} {}.",
                        cd(i).full,
                        if lim == 1 { "copy" } else { "copies" }
                    ));
                }
                x.1 += 1;
            }
            None => self.core.push((i, 1)),
        }
        Ok(())
    }
    pub fn remove(&mut self, i: usize) {
        if let Some(x) = self.core.iter_mut().find(|x| x.0 == i) {
            x.1 -= 1;
        }
        self.core.retain(|x| x.1 > 0);
    }
    /// Choose the legend; core cards that don't fit are dropped (how many comes back), and a
    /// starting deck for another legend is let go.
    pub fn set_legend(&mut self, l: usize) -> usize {
        self.legend = Some(l);
        if self.start.as_ref().is_some_and(|s| s.deck.legend != Some(l)) {
            self.start = None;
        }
        let before = self.core.len();
        self.core.retain(|x| theory::fits(l, x.0).is_ok());
        self.results_key.clear();
        self.refilter();
        before - self.core.len()
    }
    /// Start from a library deck: its legend becomes the legend. Returns how many core cards were dropped.
    pub fn set_start(&mut self, idx: usize, name: &str, deck: &Deck) -> Result<usize, String> {
        let l = deck.legend.ok_or_else(|| format!("{name} has no legend."))?;
        if !self.legends.contains(&l) {
            return Err(format!("{} can't be built around yet.", cd(l).full));
        }
        let dropped = if self.legend == Some(l) { 0 } else { self.set_legend(l) };
        self.start = Some(StartDeck { idx, name: name.to_string(), deck: deck.clone() });
        Ok(dropped)
    }
    pub fn settings(&self) -> Settings {
        Settings {
            tune_secs: TUNE[self.tune as usize].0,
            tune_games: PER_SWAP[self.per as usize],
            final_games: FINAL[self.fin as usize],
            level: self.level,
            ..Settings::default()
        }
    }
    pub fn rank(&self, l: usize) -> Option<u32> {
        self.ranks.iter().find(|x| x.0 == l).map(|x| x.1)
    }
    /// The setup changed since the results on screen were made.
    pub fn stale(&self) -> bool {
        self.report.is_some()
            && (self.ran_owned != self.owned_only
                || self.ran_start != self.start.as_ref().map(|s| s.key())
                || self.ran_for.as_ref().is_none_or(|(l, c)| Some(*l) != self.legend || *c != self.core))
    }
    pub fn start(&mut self, now: f64, owned: Option<rb_engine::collection::Owned>) {
        let Some(l) = self.legend else { return };
        let sh = Arc::new(Shared::default());
        // tournament lists for this legend from riftdecks.com (cached) help pick the starting list
        let n = crate::webdecks::status().0;
        let extra: Vec<(String, Deck)> = (0..n)
            .filter_map(crate::webdecks::deck)
            .filter(|(_, d)| d.legend == Some(l) || d.identity().iter().any(|x| cd(l).doms().contains(x)))
            .map(|(w, d)| (format!("{} ({})", w.title, w.source), d))
            .collect();
        // a fresh seed each run, so running again is a second opinion rather than the same games
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1)
            ^ (now * 1000.0) as u64;
        let (core, st, s2) = (self.core.clone(), Settings { seed, ..self.settings() }, sh.clone());
        let from = self.start.as_ref().map(|s| (s.name.clone(), s.deck.clone()));
        std::thread::spawn(move || {
            // long runs are left alone for hours: don't let the computer fall asleep part-way
            let _awake = crate::awake::KeepAwake::new();
            theory::run_from(l, core, extra, from, st, owned, &s2)
        });
        // the last report stays until this run finishes (or is cancelled)
        self.job = Some(sh);
        self.started = now;
        self.error = None;
        self.tab = T_RESULTS;
        self.pending_for = Some((l, self.core.clone()));
        self.pending_owned = self.owned_only;
        self.pending_start = self.start.as_ref().map(|s| s.key());
    }
    /// Pick up a finished run: a message for a toast when one just ended.
    pub fn poll(&mut self) -> Option<(String, Color32)> {
        let sh = self.job.as_ref()?;
        let r = sh.result.lock().unwrap().take()?;
        let cancelled = sh.cancel.load(Ordering::Relaxed);
        self.job = None;
        let pending = self.pending_for.take();
        Some(match r {
            Ok(rep) => {
                let m = format!(
                    "Theorycraft done: {} wins {:.0}% vs the meta.",
                    cd(rep.legend).name,
                    rep.overall.rate() * 100.0
                );
                self.report = Some(rep);
                self.saved = None;
                self.ran_for = pending;
                self.ran_owned = self.pending_owned;
                self.ran_start = self.pending_start.take();
                (m, OK)
            }
            Err(_) if cancelled => ("Theorycraft run cancelled.".into(), DIM),
            Err(e) => {
                self.error = Some(e.clone());
                (format!("Theorycraft couldn't finish: {e}"), OPP)
            }
        })
    }
}

impl App {
    /// Screenshot scenes: `theory` (Jinx with a core, card tab), `theory_legends`, `theory_run`
    /// (a run in progress), `theory_results` (a short run done before the first frame).
    pub(super) fn scene_theory(&mut self, which: &str) {
        self.goldfish = None;
        self.open_theory();
        let cat = catalog();
        let t = self.theory.as_mut().unwrap();
        if which == "theory_legends" {
            t.tab = T_LEGEND;
            return;
        }
        if which == "theory_start" || which == "theory_from" {
            // starting from the Jinx top deck: the Start from tab open, or a quick run's results
            let jinx = cat.by_name("Jinx, Loose Cannon");
            let pick = self
                .library
                .iter()
                .position(|d| d.top.is_some() && d.deck.legend == jinx)
                .map(|i| (i, self.library[i].name.clone(), self.library[i].deck.clone()));
            let t = self.theory.as_mut().unwrap();
            if let Some((i, n, d)) = pick {
                let _ = t.set_start(i, &n, &d);
            }
            t.tab = T_START;
            if let Some(k) = std::env::var("RB_THEORY_TUNE").ok().and_then(|v| v.parse().ok()) {
                t.tune = k;
            }
            if let (Some(s), Some(l), "theory_from") = (t.start.clone(), t.legend, which) {
                let sh = Shared::default();
                // Normal so the scene is ready in seconds
                theory::run_from(
                    l,
                    vec![],
                    vec![],
                    Some((s.name.clone(), s.deck.clone())),
                    Settings {
                        tune_secs: 20,
                        tune_games: 1,
                        final_games: 4,
                        level: ai::Level::Normal,
                        ..Settings::default()
                    },
                    None,
                    &sh,
                );
                match sh.result.lock().unwrap().take() {
                    Some(Ok(r)) => {
                        t.report = Some(r);
                        t.ran_for = Some((l, vec![]));
                        t.ran_start = Some(s.key());
                    }
                    Some(Err(e)) => t.error = Some(e),
                    None => {}
                }
                t.tab = T_RESULTS;
            }
            return;
        }
        let Some(l) = cat.by_name("Jinx, Loose Cannon") else { return };
        t.set_legend(l);
        for (n, k) in [("Falling Star", 3), ("Get Excited!", 2), ("Gust", 2)] {
            if let Some(i) = cat.by_name(n) {
                for _ in 0..k {
                    let _ = t.add(i);
                }
            }
        }
        t.tab = T_CARDS;
        match which {
            "theory_run" => t.start(0.0, None),
            "theory_results" | "theory_stale" => {
                let sh = Shared::default();
                // a quick made-up run for the scene (Normal: Hard games would take minutes here)
                theory::run(
                    l,
                    t.core.clone(),
                    vec![],
                    Settings {
                        tune_secs: 8,
                        tune_games: 1,
                        final_games: 4,
                        level: ai::Level::Normal,
                        ..Settings::default()
                    },
                    &sh,
                );
                match sh.result.lock().unwrap().take() {
                    Some(Ok(r)) => {
                        t.report = Some(r);
                        t.ran_for = Some((l, t.core.clone()));
                    }
                    Some(Err(e)) => t.error = Some(e),
                    None => {}
                }
                t.tab = T_RESULTS;
                if which == "theory_stale" {
                    if let Some(i) = cat.by_name("Gust") {
                        t.remove(i);
                    }
                }
            }
            _ => {}
        }
    }
    pub(super) fn open_theory(&mut self) {
        if self.theory.is_none() {
            self.theory = Some(Theory::new());
        }
        self.screen = Screen::Theory;
        // a phone opens on Setup, unless there's a run going or results to see
        let t = self.theory.as_ref().unwrap();
        self.ph.sub = if t.running() || t.report.is_some() { 0 } else { 1 };
    }

    fn theory_save(&mut self, now: f64) -> Option<usize> {
        let t = self.theory.as_mut()?;
        let r = t.report.as_ref()?;
        // reuse the copy saved earlier only if it's still there (decks may have been deleted since,
        // which moves the rest of the library)
        let same = |a: &rb_engine::decks::Deck, b: &rb_engine::decks::Deck| {
            let srt = |v: &Vec<(usize, u32)>| {
                let mut v = v.clone();
                v.sort();
                v
            };
            srt(&a.main) == srt(&b.main)
                && srt(&a.side) == srt(&b.side)
                && a.legend == b.legend
                && a.champion == b.champion
                && a.bfs == b.bfs
                && srt(&a.runes) == srt(&b.runes)
        };
        if let Some(i) = t.saved {
            if self.library.get(i).is_some_and(|d| !d.builtin && same(&d.deck, &r.deck)) {
                return Some(i);
            }
        }
        let name = match &r.from {
            Some(f) => {
                format!("{} {} ({:.0}% vs meta)", f, if r.tuned { "tuned" } else { "tested" }, r.overall.rate() * 100.0)
            }
            None => format!("{} theorycraft ({:.0}% vs meta)", cd(r.legend).name, r.overall.rate() * 100.0),
        };
        self.library.push(LibDeck::new(name.clone(), r.deck.clone(), false));
        let i = self.library.len() - 1;
        t.saved = Some(i);
        match library::save(&self.library) {
            Ok(()) => self.toast(format!("Saved {name} to your decks."), OK, now),
            Err(e) => self.toast(format!("Couldn't save to disk: {e}"), OPP, now),
        }
        Some(i)
    }

    pub(super) fn on_theory_btn(&mut self, b: Btn, now: f64, ctx: &egui::Context) {
        let (you, foe) = self.seats();
        let owned = self.coll.as_ref().map(|c| c.owned.clone());
        // a phone: every step but Setup is one of the run's tabs
        if matches!(b, Btn::TTab(_) | Btn::TRun) {
            self.ph.sub = 0;
        }
        let Some(t) = self.theory.as_mut() else { return };
        match b {
            Btn::TBack => {
                self.screen = Screen::Menu;
            }
            Btn::TOwned(k) => {
                if !t.running() {
                    if k == 1 && owned.is_none() {
                        self.toast("Add your collection first: Deck Library → Add your collection.".into(), WARN, now);
                    } else {
                        t.owned_only = k == 1;
                    }
                }
            }
            Btn::TTab(k) => t.tab = k,
            Btn::TLegend(l) => {
                if !t.running() {
                    let had = t.start.as_ref().map(|s| s.name.clone());
                    let dropped = t.set_legend(l);
                    t.tab = T_CARDS;
                    if dropped > 0 {
                        self.toast(
                            format!("{dropped} core card(s) don't fit {} and were removed.", cd(l).full),
                            WARN,
                            now,
                        );
                    } else if let (Some(n), None) = (had, &t.start) {
                        self.toast(
                            format!("{n} is for another legend, so this starts from the closest list again."),
                            WARN,
                            now,
                        );
                    }
                }
            }
            Btn::TAdd(i) => {
                if !t.running() {
                    if let Err(e) = t.add(i) {
                        self.toast(e, WARN, now);
                    }
                }
            }
            Btn::TDec(i) => {
                if !t.running() {
                    t.remove(i)
                }
            }
            Btn::TRem(i) => {
                if !t.running() {
                    t.core.retain(|x| x.0 != i)
                }
            }
            Btn::TTune(k) => {
                if !t.running() {
                    t.tune = k.min(TUNE.len() as u8 - 1)
                }
            }
            Btn::TPer(k) => {
                if !t.running() {
                    t.per = k.min(PER_SWAP.len() as u8 - 1)
                }
            }
            Btn::TFromAuto => {
                if !t.running() {
                    t.start = None;
                }
            }
            Btn::TFrom(i) => {
                if !t.running() {
                    let Some(d) = self.library.get(i) else { return };
                    match t.set_start(i, &d.name, &d.deck) {
                        Ok(dropped) => {
                            let l = t.legend.unwrap();
                            let m = if dropped > 0 {
                                format!(
                                    "Starting from {}. {dropped} core card(s) don't fit {} and were removed.",
                                    d.name,
                                    cd(l).full
                                )
                            } else {
                                format!("Starting from {}. Tuning can change any card except your core and the Chosen Champion.", d.name)
                            };
                            self.toast(m, if dropped > 0 { WARN } else { OK }, now);
                        }
                        Err(e) => self.toast(e, WARN, now),
                    }
                }
            }
            Btn::TFinal(k) => {
                if !t.running() {
                    t.fin = k
                }
            }
            Btn::TRun => {
                if !t.running() {
                    if t.owned_only && owned.is_none() {
                        t.owned_only = false;
                    }
                    if t.legend.is_some() {
                        t.start(now, if t.owned_only { owned } else { None })
                    } else {
                        self.toast("Choose a legend first.".into(), WARN, now);
                    }
                }
            }
            Btn::TStop => {
                if let Some(sh) = &t.job {
                    sh.stop.store(true, Ordering::Relaxed);
                }
            }
            Btn::TCancel => {
                if let Some(sh) = &t.job {
                    sh.cancel.store(true, Ordering::Relaxed);
                }
            }
            Btn::TSave => {
                self.theory_save(now);
            }
            Btn::TCopy => {
                if let Some(r) = &t.report {
                    match r.deck.to_code() {
                        Ok(c) => {
                            ctx.copy_text(c);
                            self.toast("Deck code copied to the clipboard.".into(), ME, now);
                        }
                        Err(e) => self.toast(e, OPP, now),
                    }
                }
            }
            Btn::TEdit => {
                if let Some(i) = self.theory_save(now) {
                    self.open_builder(Some(i));
                }
            }
            Btn::TPlay(side) => {
                if let Some(i) = self.theory_save(now) {
                    let side = side as usize;
                    self.slots[side] = i;
                    if side == foe && self.meta.on {
                        self.meta.on = false;
                        library::save_meta(&self.meta);
                    }
                    self.screen = Screen::Menu;
                    self.toast(
                        if side == you {
                            "Your deck is set: press Play vs AI.".into()
                        } else {
                            "The AI will play it: press Play vs AI.".into()
                        },
                        ME,
                        now,
                    );
                }
            }
            _ => {}
        }
    }

    pub(super) fn draw_theory(&self, p: &Painter, full: Rect, now: f64, fr: &mut Frame) {
        let Some(t) = &self.theory else { return };
        if self.form.phone() {
            return self.draw_theory_phone(p, full, t, now, fr);
        }
        let hov = |h: Hit| self.cur_hover == Some(h);
        let _ = hov;
        use super::shell::{GUTTER, MARGIN};
        let (x0, x1) = (full.left() + MARGIN, full.right() - MARGIN);
        let (row, _) = self.page_head(
            p,
            x0,
            x1,
            full.top(),
            None,
            "Theorycraft",
            "Build around a legend, tune it with AI games, test it against the top 20 meta decks",
            fr,
        );
        // ---------------- columns
        let body_r = Rect::from_min_max(pos2(x0, row.bottom()), pos2(x1, full.bottom() - MARGIN));
        let left_w = (body_r.width() * 0.26).clamp(320.0, 390.0);
        let left = Rect::from_min_size(body_r.min, vec2(left_w, body_r.height()));
        let main = Rect::from_min_max(pos2(left.right() + GUTTER, body_r.top()), body_r.max);
        self.theory_setup(p, left, t, now, fr);
        // tabs: the steps of a run, in order
        let tabs = [("Legend", T_LEGEND), ("Start From", T_START), ("Core Cards", T_CARDS), ("Results", T_RESULTS)];
        let items: Vec<(&str, Btn, bool)> =
            tabs.iter().map(|(lab, id)| (*lab, Btn::TTab(*id), *id != T_CARDS || t.legend.is_some())).collect();
        let active = tabs.iter().position(|(_, id)| *id == t.tab).unwrap_or(0);
        let tb = self.page_tabs(p, main.min - vec2(0.0, 6.0), main.width(), &items, active, fr);
        let area = Rect::from_min_max(pos2(main.left(), tb + 12.0), main.max);
        match t.tab {
            T_LEGEND => self.theory_legends(p, area, t, fr),
            T_CARDS => self.theory_cards(p, area, t, fr),
            T_START => self.theory_starts(p, area, t, fr),
            _ => self.theory_results(p, area, t, now, fr),
        }
        self.draw_notices(p, full, now);
    }

    /// Left column: legend, core cards, run settings, the run button.
    fn theory_setup(&self, p: &Painter, r: Rect, t: &Theory, now: f64, fr: &mut Frame) {
        let hov = |h: Hit| self.cur_hover == Some(h);
        panel(p, r, 14.0, LINE);
        let inner = r.shrink(16.0);
        let run = t.running();
        // legend
        label(p, pos2(inner.left(), inner.top() + 8.0), Align2::LEFT_CENTER, "Legend", 11.0, DIM);
        let fw = 82.0;
        let fh = fw * 1.4;
        let lr = Rect::from_min_size(pos2(inner.left(), inner.top() + 22.0), vec2(fw, fh));
        match t.legend {
            Some(l) => {
                cat_face_code(p, lr, cd(l), &cd(l).key, CardLook::default());
                let x = lr.right() + 14.0;
                let (nm, sub) = match cd(l).full.split_once(", ") {
                    Some((a, b)) => (a.to_string(), b.to_string()),
                    None => (cd(l).full.clone(), String::new()),
                };
                text_rot(
                    p,
                    pos2(x, lr.top() + 16.0),
                    Align2::LEFT_CENTER,
                    &clip_text(p, &nm, display(24.0), inner.right() - x),
                    display(24.0),
                    GOLD2,
                    0.0,
                );
                text_rot(
                    p,
                    pos2(x, lr.top() + 42.0),
                    Align2::LEFT_CENTER,
                    &clip_text(p, &sub, body(13.0), inner.right() - x),
                    body(13.0),
                    TXT,
                    0.0,
                );
                let doms = cd(l).doms();
                dots(p, pos2(x + 6.0, lr.top() + 64.0), &doms, 5.0);
                text_rot(
                    p,
                    pos2(x + doms.len() as f32 * 16.0 + 4.0, lr.top() + 64.0),
                    Align2::LEFT_CENTER,
                    &doms.iter().map(|d| d.name()).collect::<Vec<_>>().join(" / "),
                    body(12.0),
                    DIM,
                    0.0,
                );
                if let Some(rk) = t.rank(l) {
                    label(p, pos2(x, lr.top() + 86.0), Align2::LEFT_CENTER, &format!("Meta #{rk}"), 10.0, ME);
                }
                let cr = Rect::from_min_size(pos2(x, lr.bottom() - 26.0), vec2((inner.right() - x).min(130.0), 26.0));
                button_look(p, cr, "Change", slate(), TXT, hov(Hit::Btn(Btn::TTab(T_LEGEND))), !run, 0.0);
                if !run {
                    fr.hits.push((cr, Hit::Btn(Btn::TTab(T_LEGEND)), false));
                }
            }
            None => {
                card_slot(p, lr);
                text_wrap(
                    p,
                    pos2(lr.right() + 14.0, lr.top() + 8.0),
                    inner.right() - lr.right() - 14.0,
                    "Pick a legend",
                    body(13.0),
                    DIM,
                    0.0,
                    lr.center(),
                );
            }
        }
        // starting list: the row opens the Start from tab, × goes back to the closest list
        let mut y = lr.bottom() + 22.0;
        label(p, pos2(inner.left(), y), Align2::LEFT_CENTER, "Starting list", 11.0, DIM);
        y += 12.0;
        let sr = Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), 30.0));
        row_box(p, sr, t.tab == T_START, hov(Hit::Btn(Btn::TTab(T_START))) && !run);
        let xw = if t.start.is_some() { 30.0 } else { 0.0 };
        let (txt, col) = match &t.start {
            Some(s) => (s.name.clone(), TXT),
            None => ("Closest list it knows (automatic)".to_string(), DIM),
        };
        text_rot(
            p,
            pos2(sr.left() + 12.0, sr.center().y),
            Align2::LEFT_CENTER,
            &clip_text(p, &txt, body(13.0), sr.width() - 24.0 - xw),
            body(13.0),
            col,
            0.0,
        );
        if !run {
            fr.hits.push((sr, Hit::Btn(Btn::TTab(T_START)), false));
        }
        if t.start.is_some() {
            let xr = Rect::from_min_size(pos2(sr.right() - 28.0, sr.top() + 3.0), vec2(24.0, sr.height() - 6.0));
            button_look(p, xr, "×", slate(), OPP, hov(Hit::Btn(Btn::TFromAuto)), !run, 0.0);
            if !run {
                fr.hits.push((xr, Hit::Btn(Btn::TFromAuto), false));
            }
        }
        // core cards
        let mut y = sr.bottom() + 22.0;
        let n_core: u32 = t.core.iter().map(|x| x.1).sum();
        // the bottom block (settings + button) is fixed; the core list gets what's left (in a short
        // window there's no room left: the Core Cards tab has them)
        let bottom_h = 290.0;
        let room = inner.bottom() - bottom_h - (y + 14.0);
        if room >= 24.0 {
            label(p, pos2(inner.left(), y), Align2::LEFT_CENTER, &format!("Core cards · {n_core}"), 11.0, DIM);
        }
        y += 14.0;
        let list = Rect::from_min_max(pos2(inner.left(), y), pos2(inner.right(), inner.bottom() - bottom_h));
        if room < 24.0 {
        } else if t.core.is_empty() {
            text_wrap(
                p,
                pos2(list.left(), list.top() + 4.0),
                list.width(),
                if t.legend.is_some() { "None yet · lock cards in Core cards" } else { "None yet" },
                body(12.5),
                DIM,
                0.0,
                list.center(),
            );
        } else {
            let rh = 30.0;
            let lp = p.with_clip_rect(list.intersect(p.clip_rect()));
            let total_h = t.core.len() as f32 * rh;
            let mx = (total_h - list.height()).max(0.0);
            let sc = t.scroll[2].min(mx);
            for (k, &(c, n)) in t.core.iter().enumerate() {
                let row = Rect::from_min_size(
                    pos2(list.left(), list.top() + k as f32 * rh - sc),
                    vec2(list.width(), rh - 4.0),
                );
                if row.bottom() < list.top() || row.top() > list.bottom() {
                    continue;
                }
                row_box(&lp, row, false, false);
                dots(&lp, pos2(row.left() + 10.0, row.center().y), &cd(c).doms(), 3.5);
                let bx = row.right() - 112.0;
                lp.text(
                    pos2(row.left() + 24.0, row.center().y),
                    Align2::LEFT_CENTER,
                    clip_text(p, &cd(c).full, body(13.0), bx - row.left() - 30.0),
                    body(13.0),
                    TXT,
                );
                // − count + … ×
                for (j, (lab, bt, x)) in
                    [("−", Btn::TDec(c), 0.0), ("+", Btn::TAdd(c), 46.0), ("×", Btn::TRem(c), 80.0)].iter().enumerate()
                {
                    let br = Rect::from_min_size(pos2(bx + x, row.top() + 3.0), vec2(24.0, row.height() - 6.0));
                    button_look(&lp, br, lab, slate(), if j == 2 { OPP } else { TXT }, hov(Hit::Btn(*bt)), !run, 0.0);
                    if !run && list.contains(br.center()) {
                        fr.hits.push((br, Hit::Btn(*bt), false));
                    }
                }
                lp.text(pos2(bx + 35.0, row.center().y), Align2::CENTER_CENTER, n.to_string(), bold(13.0), GOLD2);
            }
            fr.bscroll.push((list, 2, mx));
        }
        // settings
        let sy = inner.bottom() - bottom_h + 14.0;
        p.line_segment(
            [pos2(inner.left(), sy - 6.0), pos2(inner.right(), sy - 6.0)],
            Stroke::new(1.0, alpha(LINE, 0.8)),
        );
        label(p, pos2(inner.left(), sy + 10.0), Align2::LEFT_CENTER, "Tuning time", 11.0, DIM);
        // a row of choices; while running, the chosen one stays lit so you can see what's running
        let chips = |labels: &[String], x0: f32, w: f32, y: f32, cur: u8, mk: fn(u8) -> Btn, fr: &mut Frame| {
            let gap = 4.0;
            let cw = (w - gap * (labels.len() as f32 - 1.0)) / labels.len() as f32;
            for (k, lab) in labels.iter().enumerate() {
                let (b, on) = (mk(k as u8), cur == k as u8);
                let br = Rect::from_min_size(pos2(x0 + k as f32 * (cw + gap), y), vec2(cw, 30.0));
                button_look(
                    p,
                    br,
                    lab,
                    if on { selected() } else { option() },
                    TXT,
                    hov(Hit::Btn(b)) && !run,
                    !run || on,
                    0.0,
                );
                if !run {
                    fr.hits.push((br, Hit::Btn(b), false));
                }
            }
        };
        chips(
            &TUNE.iter().map(|x| x.1.to_string()).collect::<Vec<_>>(),
            inner.left(),
            inner.width(),
            sy + 22.0,
            t.tune,
            Btn::TTune,
            fr,
        );
        // games per swap (tuning) and per meta deck in the final test, side by side
        let half = (inner.width() - 14.0) / 2.0;
        let x2 = inner.left() + half + 14.0;
        label(
            p,
            pos2(inner.left(), sy + 72.0),
            Align2::LEFT_CENTER,
            "Games per swap",
            11.0,
            if st_tunes(t) { DIM } else { alpha(DIM, 0.5) },
        );
        label(p, pos2(x2, sy + 72.0), Align2::LEFT_CENTER, "Final test games", 11.0, DIM);
        chips(
            &PER_SWAP.iter().map(|n| n.to_string()).collect::<Vec<_>>(),
            inner.left(),
            half,
            sy + 84.0,
            t.per,
            Btn::TPer,
            fr,
        );
        chips(&FINAL.iter().map(|n| n.to_string()).collect::<Vec<_>>(), x2, half, sy + 84.0, t.fin, Btn::TFinal, fr);
        label(p, pos2(inner.left(), sy + 132.0), Align2::LEFT_CENTER, "Cards", 11.0, DIM);
        let sw2 = (inner.width() - 6.0) / 2.0;
        for (k, lab) in ["ANY CARD", "ONLY CARDS I OWN"].iter().enumerate() {
            let on = t.owned_only == (k == 1);
            let br = Rect::from_min_size(pos2(inner.left() + k as f32 * (sw2 + 6.0), sy + 144.0), vec2(sw2, 30.0));
            button_look(
                p,
                br,
                lab,
                if on { selected() } else { option() },
                TXT,
                hov(Hit::Btn(Btn::TOwned(k as u8))) && !run,
                !run || on,
                0.0,
            );
            if !run {
                fr.hits.push((br, Hit::Btn(Btn::TOwned(k as u8)), false));
            }
        }
        let st = t.settings();
        let games = 20 * st.final_games * if st.tune_secs > 0 { 2 } else { 1 };
        text_rot(
            p,
            pos2(inner.left(), sy + 188.0),
            Align2::LEFT_CENTER,
            &clip_text(
                p,
                &format!(
                    "{l} vs {l} AI · {} test games · {} thread{}",
                    games,
                    st.threads,
                    if st.threads == 1 { "" } else { "s" },
                    l = st.level.name()
                ),
                body(12.0),
                inner.width(),
            ),
            body(12.0),
            DIM,
            0.0,
        );
        // what the tuning settings mean, and what a long run needs
        let more =
            if st.tune_secs >= 3600 { "Leave the app open (keeps the PC awake)".to_string() } else { String::new() };
        text_rot(
            p,
            pos2(inner.left(), sy + 206.0),
            Align2::LEFT_CENTER,
            &clip_text(p, &more, body(12.0), inner.width()),
            body(12.0),
            if st.tune_secs >= 3600 { WARN } else { DIM },
            0.0,
        );
        // action
        let ar = Rect::from_min_size(pos2(inner.left(), inner.bottom() - 52.0), vec2(inner.width(), 52.0));
        if run {
            let tuning = t.job.as_ref().is_some_and(|sh| {
                let p = sh.progress.lock().unwrap();
                p.frac < 0.65 && st.tune_secs > 0 && !sh.stop.load(Ordering::Relaxed)
            });
            let half = (ar.width() - 8.0) / 2.0;
            let a1 = Rect::from_min_size(ar.min, vec2(half, ar.height()));
            let a2 = Rect::from_min_size(pos2(a1.right() + 8.0, ar.top()), vec2(half, ar.height()));
            button_look(p, a1, "FINISH NOW", slate(), TXT, hov(Hit::Btn(Btn::TStop)), tuning, 0.0);
            if tuning {
                fr.hits.push((a1, Hit::Btn(Btn::TStop), false));
            }
            button_look(p, a2, "CANCEL", red(), TXT, hov(Hit::Btn(Btn::TCancel)), true, 0.0);
            fr.hits.push((a2, Hit::Btn(Btn::TCancel), false));
            let _ = now;
        } else {
            let ok = t.legend.is_some();
            // one orange button a screen: on fresh results it's Save, so this one steps back
            let primary = !(t.tab == T_RESULTS && t.report.is_some() && t.saved.is_none());
            button_look(
                p,
                ar,
                if t.report.is_some() { "BUILD & TEST AGAIN" } else { "BUILD & TEST" },
                if primary { accent() } else { slate() },
                if primary { ON_ACCENT } else { TXT },
                hov(Hit::Btn(Btn::TRun)),
                ok,
                0.0,
            );
            if ok {
                fr.hits.push((ar, Hit::Btn(Btn::TRun), false));
            }
        }
    }

    /// Library decks to start from, grouped as in the library, under a row for the automatic pick.
    fn theory_starts(&self, p: &Painter, area: Rect, t: &Theory, fr: &mut Frame) {
        let hov = |h: Hit| self.cur_hover == Some(h);
        panel(p, area, 14.0, LINE);
        let inner = area.shrink(14.0);
        let run = t.running();
        let intro = "Start from a library deck";
        let ir = text_rot(p, pos2(inner.left(), inner.top() + 10.0), Align2::LEFT_CENTER, intro, body(12.5), DIM, 0.0);
        fr.tip(ir, "Tuning can change any card except your locked core and the Chosen Champion; the final test compares the tuned list with this one.");
        let ih = 20.0;
        let list = Rect::from_min_max(pos2(inner.left(), inner.top() + ih + 12.0), inner.max);
        let lp = p.with_clip_rect(list.intersect(p.clip_rect()));
        let groups: [(&str, Vec<usize>); 4] = [
            ("Your decks", (0..self.library.len()).filter(|&i| !self.library[i].builtin).collect()),
            (
                "Starter decks",
                (0..self.library.len())
                    .filter(|&i| {
                        self.library[i].builtin && self.library[i].meta.is_none() && self.library[i].top.is_none()
                    })
                    .collect(),
            ),
            ("Meta decks", (0..self.library.len()).filter(|&i| self.library[i].meta.is_some()).collect()),
            ("Top decks", (0..self.library.len()).filter(|&i| self.library[i].top.is_some()).collect()),
        ];
        let cols = if list.width() >= 760.0 { 2 } else { 1 };
        let gap = 10.0;
        let cw = (list.width() - gap * (cols as f32 - 1.0)) / cols as f32;
        let rh = 46.0;
        let rows = |n: usize| n.div_ceil(cols) as f32 * (rh + 6.0);
        let content: f32 =
            rh + 10.0 + groups.iter().filter(|g| !g.1.is_empty()).map(|g| 26.0 + rows(g.1.len())).sum::<f32>();
        let mx = (content - list.height()).max(0.0);
        let sc = t.scroll[3].min(mx);
        let mut y = list.top() - sc;
        let vis = |r: Rect| r.bottom() >= list.top() && r.top() <= list.bottom();
        // the automatic pick
        let ar = Rect::from_min_size(pos2(list.left(), y), vec2(cw, rh));
        if vis(ar) {
            let on = t.start.is_none();
            row_box(&lp, ar, on, hov(Hit::Btn(Btn::TFromAuto)) && !run);
            lp.text(
                pos2(ar.left() + 14.0, ar.top() + 15.0),
                Align2::LEFT_CENTER,
                "Closest list it knows",
                bold(14.0),
                if on { GOLD2 } else { TXT },
            );
            lp.text(
                pos2(ar.left() + 14.0, ar.top() + 33.0),
                Align2::LEFT_CENTER,
                clip_text(
                    p,
                    "The legend's meta list, a tournament list, or one sharing its domains",
                    body(12.0),
                    cw - 28.0,
                ),
                body(12.0),
                DIM,
            );
            if !run {
                fr.hits.push((ar.intersect(list), Hit::Btn(Btn::TFromAuto), false));
            }
        }
        y += rh + 10.0;
        for (gname, ids) in &groups {
            if ids.is_empty() {
                continue;
            }
            if vis(Rect::from_min_size(pos2(list.left(), y), vec2(10.0, 26.0))) {
                label(
                    &lp,
                    pos2(list.left() + 4.0, y + 12.0),
                    Align2::LEFT_CENTER,
                    &format!("{gname} · {}", ids.len()),
                    10.5,
                    DIM,
                );
            }
            y += 26.0;
            for (k, &i) in ids.iter().enumerate() {
                let d = &self.library[i];
                let r = Rect::from_min_size(
                    pos2(list.left() + (k % cols) as f32 * (cw + gap), y + (k / cols) as f32 * (rh + 6.0)),
                    vec2(cw, rh),
                );
                if !vis(r) {
                    continue;
                }
                let ok = d.deck.legend.is_some_and(|l| t.legends.contains(&l));
                let on = t.start.as_ref().is_some_and(|s| s.idx == i && s.name == d.name);
                let b = Btn::TFrom(i);
                row_box(&lp, r, on, hov(Hit::Btn(b)) && ok && !run);
                dots(&lp, pos2(r.left() + 16.0, r.center().y), &d.deck.identity(), 4.0);
                let tx = r.left() + 16.0 + d.deck.identity().len().max(1) as f32 * 14.0 + 6.0;
                let (st, stc) = if ok { status(d) } else { ("NO LEGEND TO BUILD ON".to_string(), DIM) };
                let sw = lp.layout_no_wrap(st.clone(), bold(9.5), TXT).size().x + 12.0;
                chip(&lp, pos2(r.right() - 10.0 - sw, r.center().y), &st, stc);
                let tw = r.right() - 20.0 - sw - tx;
                lp.text(
                    pos2(tx, r.top() + 15.0),
                    Align2::LEFT_CENTER,
                    clip_text(p, &d.name, bold(14.0), tw),
                    bold(14.0),
                    if on {
                        GOLD2
                    } else if ok {
                        TXT
                    } else {
                        DIM
                    },
                );
                let sub = d.deck.legend.map(|l| cd(l).full.clone()).unwrap_or_else(|| "No legend".into());
                lp.text(
                    pos2(tx, r.top() + 33.0),
                    Align2::LEFT_CENTER,
                    clip_text(p, &sub, body(12.0), tw),
                    body(12.0),
                    DIM,
                );
                if ok && !run {
                    fr.hits.push((r.intersect(list), Hit::Btn(b), false));
                }
            }
            y += rows(ids.len());
        }
        fr.bscroll.push((list, 3, mx));
    }

    /// Every legend you can build around, with its meta rank.
    fn theory_legends(&self, p: &Painter, area: Rect, t: &Theory, fr: &mut Frame) {
        let hov = |h: Hit| self.cur_hover == Some(h);
        panel(p, area, 14.0, LINE);
        let inner = area.shrink(14.0);
        let lr = text_rot(
            p,
            pos2(inner.left(), inner.top() + 8.0),
            Align2::LEFT_CENTER,
            "Pick a legend",
            body(12.5),
            DIM,
            0.0,
        );
        fr.tip(lr, "Gold numbers are its place in the meta");
        let grid = Rect::from_min_max(pos2(inner.left(), inner.top() + 26.0), inner.max);
        let gp = p.with_clip_rect(grid.intersect(p.clip_rect()));
        let ls = &t.legends;
        let cw = 112.0;
        let gap = 12.0;
        let cols = (((grid.width() + gap) / (cw + gap)).floor() as usize).max(1);
        let cw = (grid.width() - gap * (cols as f32 - 1.0)) / cols as f32;
        let ch = cw * 1.4;
        let rowh = ch + 34.0;
        let total = ls.len().div_ceil(cols) as f32 * rowh;
        let mx = (total - grid.height()).max(0.0);
        let sc = t.scroll[0].min(mx);
        let run = t.running();
        for (k, &l) in ls.iter().enumerate() {
            let cr = Rect::from_min_size(
                pos2(grid.left() + (k % cols) as f32 * (cw + gap), grid.top() - sc + (k / cols) as f32 * rowh + 4.0),
                vec2(cw, ch),
            );
            if cr.bottom() < grid.top() - 40.0 || cr.top() > grid.bottom() {
                continue;
            }
            let rank = t.rank(l);
            let on = t.legend == Some(l);
            let h = hov(Hit::Btn(Btn::TLegend(l)));
            cat_face_code(
                &gp,
                cr,
                cd(l),
                &cd(l).key,
                CardLook {
                    glow: if on {
                        Some(GOLD2)
                    } else if h {
                        Some(GOLD)
                    } else {
                        None
                    },
                    ..Default::default()
                },
            );
            if let Some(rk) = rank {
                badge(&gp, pos2(cr.right() - 16.0, cr.top() + 14.0), &format!("#{rk}"), GOLD2);
            }
            gp.text(
                pos2(cr.center().x, cr.bottom() + 13.0),
                Align2::CENTER_CENTER,
                clip_text(p, &cd(l).full, bold(12.0), cw),
                bold(12.0),
                if on { GOLD2 } else { TXT },
            );
            let vis = cr.intersect(grid);
            if vis.height() > 4.0 && !run {
                fr.hits.push((vis, Hit::Btn(Btn::TLegend(l)), false));
            }
        }
        fr.bscroll.push((grid, 0, mx));
    }

    /// The legend's card pool: click to lock a copy in, right-click to take one out.
    fn theory_cards(&self, p: &Painter, area: Rect, t: &Theory, fr: &mut Frame) {
        let hov = |h: Hit| self.cur_hover == Some(h);
        panel(p, area, 14.0, LINE);
        let inner = area.shrink(14.0);
        let sr = Rect::from_min_size(inner.min, vec2(inner.width().min(520.0), 34.0));
        field(p, sr);
        fr.tsearch = Some(sr);
        let hint = format!("{} cards", t.results.len());
        let hr = text_rot(p, pos2(sr.right() + 14.0, sr.center().y), Align2::LEFT_CENTER, &hint, body(12.5), DIM, 0.0);
        fr.tip(hr, "Click to lock in, right-click to take out");
        let grid = Rect::from_min_max(pos2(inner.left(), sr.bottom() + 12.0), inner.max);
        let gp = p.with_clip_rect(grid.intersect(p.clip_rect()));
        let cw = 104.0;
        let gap = 10.0;
        let cols = (((grid.width() + gap) / (cw + gap)).floor() as usize).max(1);
        let cw = (grid.width() - gap * (cols as f32 - 1.0)) / cols as f32;
        let ch = cw * 1.4;
        let rowh = ch + 12.0;
        let total = t.results.len().div_ceil(cols) as f32 * rowh;
        let mx = (total - grid.height()).max(0.0);
        let sc = t.scroll[1].min(mx);
        for (k, &i) in t.results.iter().enumerate() {
            let cr = Rect::from_min_size(
                pos2(grid.left() + (k % cols) as f32 * (cw + gap), grid.top() - sc + (k / cols) as f32 * rowh + 4.0),
                vec2(cw, ch),
            );
            if cr.bottom() < grid.top() - 20.0 || cr.top() > grid.bottom() {
                continue;
            }
            let n = t.copies(i);
            let h = hov(Hit::Btn(Btn::TAdd(i)));
            cat_face_code(
                &gp,
                cr,
                cd(i),
                &cd(i).key,
                CardLook {
                    glow: if h {
                        Some(GOLD2)
                    } else if n > 0 {
                        Some(alpha(ME, 0.8))
                    } else {
                        None
                    },
                    ..Default::default()
                },
            );
            if n > 0 {
                badge(&gp, pos2(cr.right() - 14.0, cr.top() + 14.0), &format!("x{n}"), ME);
            }
            // building from your collection: how many you own
            if let (true, Some(c)) = (t.owned_only, &self.coll) {
                let k = c.owned.get(&i).copied().unwrap_or(0);
                badge(&gp, pos2(cr.center().x, cr.bottom() + 1.0), &format!("own {k}"), if k == 0 { OPP } else { OK });
            }
            let vis = cr.intersect(grid);
            if vis.height() > 4.0 {
                fr.hits.push((vis, Hit::Btn(Btn::TAdd(i)), false));
            }
        }
        fr.bscroll.push((grid, 1, mx));
    }

    /// While running: what it's doing. After: win rates, matchups, the list and what tuning changed.
    fn theory_results(&self, p: &Painter, area: Rect, t: &Theory, now: f64, fr: &mut Frame) {
        let (you, foe) = self.seats();
        let hov = |h: Hit| self.cur_hover == Some(h);
        panel(p, area, 14.0, LINE);
        let inner = area.shrink(18.0);
        if let Some(sh) = &t.job {
            let pr = sh.progress.lock().unwrap().clone();
            let games = sh.games.load(Ordering::Relaxed);
            let secs = (now - t.started).max(0.0);
            heading(p, pos2(inner.left(), inner.top() + 14.0), "Working", 26.0, Some(inner.right()));
            let bar = Rect::from_min_size(pos2(inner.left(), inner.top() + 44.0), vec2(inner.width(), 14.0));
            p.rect_filled(bar, 2.0, Color32::from_rgb(8, 8, 10));
            // tuning is timed: fill by the clock between swaps (a Hard comparison takes a while)
            let st = t.settings();
            let frac = if pr.final_from.is_none() && st.tune_secs > 0 {
                pr.frac.max(0.65 * (secs as f32 / st.tune_secs as f32).min(1.0))
            } else {
                pr.frac
            };
            p.rect_filled(
                Rect::from_min_size(bar.min, vec2(bar.width() * frac.clamp(0.0, 1.0), bar.height())),
                2.0,
                ACCENT,
            );
            p.rect_stroke(bar, 2.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
            text_rot(
                p,
                pos2(inner.left(), bar.bottom() + 20.0),
                Align2::LEFT_CENTER,
                &clip_text(p, &pr.phase, body(15.0), inner.width()),
                body(15.0),
                TXT,
                0.0,
            );
            // Hard games take seconds each: show the pace that way, and the time left once the final test is under way
            let pace = if games == 0 {
                String::new()
            } else if games as f64 >= secs {
                format!(" · {:.0} games/s", games as f64 / secs.max(0.1))
            } else {
                format!(" · {:.1} s a game", secs / games as f64)
            };
            let left = match (pr.final_from, pr.final_games) {
                (Some(t0), (done, of)) if done > 0 && of > done => {
                    let el = t0.elapsed().as_secs_f64();
                    format!(" · about {} left", short_time(el / done as f64 * (of - done) as f64))
                }
                _ => String::new(),
            };
            text_rot(
                p,
                pos2(inner.left(), bar.bottom() + 44.0),
                Align2::LEFT_CENTER,
                &clip_text(
                    p,
                    &format!("{games} games played · {}{pace}{left}", short_time(secs)),
                    body(13.0),
                    inner.width(),
                ),
                body(13.0),
                DIM,
                0.0,
            );
            let mut y = bar.bottom() + 84.0;
            if let (Some(a), Some(b)) = (pr.start_rate, pr.best_rate) {
                text_rot(
                    p,
                    pos2(inner.left(), y),
                    Align2::LEFT_CENTER,
                    &format!(
                        "Starting list {:.0}%  →  best so far {:.0}%   ({} swaps tried, {} kept)",
                        a * 100.0,
                        b * 100.0,
                        pr.tried,
                        pr.kept.len()
                    ),
                    bold(15.0),
                    GOLD2,
                    0.0,
                );
                fr.tip(
                    Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), 30.0)),
                    "Quick estimates on a few games each; the final test re-checks on new games.",
                );
                y += 54.0;
                label(p, pos2(inner.left(), y), Align2::LEFT_CENTER, "Swaps kept", 11.0, DIM);
                y += 18.0;
                for s in pr.kept.iter().rev().take(((inner.bottom() - y) / 22.0) as usize) {
                    text_rot(
                        p,
                        pos2(inner.left(), y),
                        Align2::LEFT_CENTER,
                        &clip_text(p, s, body(13.5), inner.width()),
                        body(13.5),
                        TXT,
                        0.0,
                    );
                    y += 22.0;
                }
            }
            return;
        }
        if let Some(e) = &t.error {
            heading(p, pos2(inner.left(), inner.top() + 14.0), "Couldn't finish", 26.0, Some(inner.right()));
            text_wrap(
                p,
                pos2(inner.left(), inner.top() + 44.0),
                inner.width(),
                e,
                body(15.0),
                OPP,
                0.0,
                inner.center(),
            );
            return;
        }
        let Some(r) = &t.report else {
            text_wrap(p, pos2(inner.left(), inner.top() + 10.0), inner.width().min(620.0), "Choose a legend, lock in any cards you want to build around, then press Build & Test. It starts from the closest list it knows (the legend's meta list, a tournament list, or one sharing its domains), or from a deck you pick under Start from, tunes the other cards with AI-vs-AI games, then tests the result against each of the top 20 meta decks. Both sides are played by the Hard AI, the strongest one, so a run takes minutes: each game is a few seconds of look-ahead.", body(15.0), DIM, 0.0, inner.center());
            return;
        };
        // ---------------- left: overall + matchups
        let lw = (inner.width() * 0.52).max(420.0).min(inner.width() - 300.0);
        let lc = Rect::from_min_size(inner.min, vec2(lw, inner.height()));
        let rc = Rect::from_min_max(pos2(lc.right() + 24.0, inner.top()), inner.max);
        let o = r.overall;
        let col = if o.rate() >= 0.55 {
            OK
        } else if o.rate() >= 0.45 {
            GOLD2
        } else {
            OPP
        };
        let big = text_rot(
            p,
            pos2(lc.left(), lc.top() + 26.0),
            Align2::LEFT_CENTER,
            &format!("{:.0}%", o.rate() * 100.0),
            display(46.0),
            col,
            0.0,
        );
        text_rot(
            p,
            pos2(big.right() + 14.0, lc.top() + 14.0),
            Align2::LEFT_CENTER,
            &format!("win rate vs the meta, ±{:.0}", o.margin() * 100.0),
            bold(14.0),
            TXT,
            0.0,
        );
        let sub = if r.tuned {
            format!(
                "{} games · starting list {:.0}% · {} swaps tried",
                o.games,
                r.start_overall.rate() * 100.0,
                r.tried
            )
        } else if r.tried > 0 {
            format!("{} games · {} swaps tried", o.games, r.tried)
        } else {
            format!("{} games · no tuning", o.games)
        };
        text_rot(
            p,
            pos2(big.right() + 14.0, lc.top() + 36.0),
            Align2::LEFT_CENTER,
            &clip_text(p, &sub, body(12.5), lc.right() - big.right() - 14.0),
            body(12.5),
            DIM,
            0.0,
        );
        let mut y = lc.top() + 64.0;
        if t.stale() {
            let mut was = t.ran_for.as_ref().map_or(String::new(), |(_, c)| {
                let n: u32 = c.iter().map(|x| x.1).sum();
                if n == 0 {
                    ", no core".into()
                } else {
                    format!(", {n} core cards")
                }
            });
            if let Some((_, n)) = &t.ran_start {
                was += &format!(", from {n}");
            }
            let h = text_wrap(
                p,
                pos2(lc.left(), y),
                lc.width(),
                &format!(
                    "These results are for an earlier setup ({}{was}). Press Build & Test again for the current one.",
                    cd(r.legend).full
                ),
                bold(12.5),
                OPP,
                0.0,
                lc.center(),
            );
            y += h + 6.0;
        }
        for n in &r.notes {
            let h = text_wrap(p, pos2(lc.left(), y), lc.width(), n, body(12.5), WARN, 0.0, lc.center());
            y += h + 4.0;
        }
        y += 6.0;
        label(
            p,
            pos2(lc.left(), y),
            Align2::LEFT_CENTER,
            &format!("Matchups · {} AI on both sides · bar shows the 95% range", r.level.name()),
            10.5,
            DIM,
        );
        y += 14.0;
        let rows = r.opps.len().max(1) as f32;
        let rh = ((lc.bottom() - y) / rows).clamp(13.0, 30.0);
        let name_w = 150.0;
        for (k, (name, l)) in r.opps.iter().enumerate() {
            let row = Rect::from_min_size(pos2(lc.left(), y + k as f32 * rh), vec2(lc.width(), rh - 3.0));
            if row.bottom() > lc.bottom() + 2.0 {
                break;
            }
            if k % 2 == 0 {
                p.rect_filled(row, 2.0, Color32::from_rgb(17, 18, 21));
            }
            dots(p, pos2(row.left() + 8.0, row.center().y), &cd(*l).doms(), 3.5);
            let fs = if rh < 20.0 { 11.5 } else { 13.0 };
            p.text(
                pos2(row.left() + 30.0, row.center().y),
                Align2::LEFT_CENTER,
                clip_text(p, name, body(fs), name_w - 30.0),
                body(fs),
                TXT,
            );
            let m = r.matchups[k];
            let bx = Rect::from_min_max(
                pos2(row.left() + name_w, row.top() + rh * 0.3),
                pos2(row.right() - 96.0, row.bottom() - rh * 0.3),
            );
            p.rect_filled(bx, 1.0, Color32::from_rgb(10, 10, 12));
            let x = |v: f32| bx.left() + bx.width() * v.clamp(0.0, 1.0);
            let (lo, hi) = m.range();
            let mc = if m.rate() >= 0.55 {
                OK
            } else if m.rate() >= 0.45 {
                GOLD
            } else {
                OPP
            };
            p.rect_filled(Rect::from_min_max(pos2(x(lo), bx.top()), pos2(x(hi), bx.bottom())), 1.0, alpha(mc, 0.25));
            p.rect_filled(
                Rect::from_min_max(pos2(bx.left(), bx.top()), pos2(x(m.rate()), bx.bottom())),
                1.0,
                alpha(mc, 0.75),
            );
            p.line_segment(
                [pos2(x(0.5), bx.top() - 2.0), pos2(x(0.5), bx.bottom() + 2.0)],
                Stroke::new(1.0, alpha(DIM, 0.6)),
            );
            p.text(
                pos2(row.right() - 4.0, row.center().y),
                Align2::RIGHT_CENTER,
                format!("{:.0}%  {:.0}–{:.0}", m.rate() * 100.0, lo * 100.0, hi * 100.0),
                bold(fs),
                mc,
            );
        }
        // ---------------- right: the list, what changed, actions
        let mut y = rc.top() + 8.0;
        let ch = r.deck.champion.map(|c| cd(c).full.clone()).unwrap_or_default();
        label(p, pos2(rc.left(), y), Align2::LEFT_CENTER, "Deck", 11.0, DIM);
        text_rot(
            p,
            pos2(rc.left() + 50.0, y),
            Align2::LEFT_CENTER,
            &clip_text(p, &format!("{} · champion {}", cd(r.legend).full, ch), body(12.5), rc.width() - 50.0),
            body(12.5),
            TXT,
            0.0,
        );
        y += 16.0;
        text_rot(
            p,
            pos2(rc.left(), y),
            Align2::LEFT_CENTER,
            &clip_text(p, &format!("Started from {}", r.template), body(12.0), rc.width()),
            body(12.0),
            DIM,
            0.0,
        );
        y += 18.0;
        let btn_h = 36.0;
        let actions_h = btn_h * 2.0 + 8.0 + 8.0;
        let list_bottom = rc.bottom() - actions_h - 8.0;
        // changes, then the list in columns
        let core: Vec<usize> = t.core.iter().map(|x| x.0).collect();
        if !r.changes.is_empty() {
            let s: Vec<String> = r
                .changes
                .iter()
                .map(|(c, d)| format!("{}{} {}", if *d > 0 { "+" } else { "−" }, d.abs(), cd(*c).full))
                .collect();
            let h = text_wrap(
                p,
                pos2(rc.left(), y),
                rc.width(),
                &format!("Tuning changed: {}", s.join(" · ")),
                body(12.0),
                ME,
                0.0,
                rc.center(),
            );
            y += h + 6.0;
        }
        let mut lines: Vec<(usize, u32)> = r.deck.main_with_champion();
        let grp = |i: usize| {
            let c = cd(i);
            if c.is_unit() {
                0
            } else if c.ctype == "Spell" {
                1
            } else {
                2
            }
        };
        lines.sort_by_key(|x| (grp(x.0), cd(x.0).energy.unwrap_or(0), cd(x.0).full.clone()));
        let colw = (rc.width() - 12.0) / 2.0;
        // shrink the lines rather than hide cards when the window is short
        let rows_needed = lines.len().div_ceil(2).max(1) as f32;
        let lh = ((list_bottom - y - 8.0) / rows_needed).clamp(11.0, 17.0);
        let per_col = ((((list_bottom - y - 8.0) / lh).floor() as usize).max(1)).max(lines.len().div_ceil(2));
        for (k, (c, n)) in lines.iter().enumerate() {
            let cx = rc.left() + (k / per_col) as f32 * (colw + 12.0);
            if k / per_col > 1 {
                break;
            }
            let ly = y + (k % per_col) as f32 * lh + lh / 2.0;
            let changed = r.changes.iter().any(|x| x.0 == *c && x.1 > 0);
            let locked = core.contains(c);
            let colr = if locked {
                GOLD
            } else if changed {
                ME
            } else {
                TXT
            };
            // a marker for locked core cards (gold) and cards tuning added (teal)
            if locked || changed {
                p.rect_filled(Rect::from_center_size(pos2(cx + 3.0, ly), vec2(5.0, 5.0)), 1.0, colr);
            }
            let fs = (lh * 0.75).clamp(9.5, 12.5);
            p.text(pos2(cx + 10.0, ly), Align2::LEFT_CENTER, format!("{n}"), bold(fs), colr);
            p.text(
                pos2(cx + 26.0, ly),
                Align2::LEFT_CENTER,
                clip_text(p, &cd(*c).full, body(fs), colw - 50.0),
                body(fs),
                colr,
            );
            if let Some(e) = cd(*c).energy {
                p.text(pos2(cx + colw - 4.0, ly), Align2::RIGHT_CENTER, e.to_string(), body(fs - 1.0), DIM);
            }
        }
        text_rot(
            p,
            pos2(rc.left(), list_bottom + 2.0),
            Align2::LEFT_CENTER,
            "Gold: your locked core · teal: added by tuning",
            body(11.0),
            DIM,
            0.0,
        );
        // actions
        let ay = rc.bottom() - actions_h + 8.0;
        let saved = t.saved.is_some();
        let w2 = (rc.width() - 8.0) / 2.0;
        let w3 = (rc.width() - 16.0) / 3.0;
        let btns: [(Rect, &str, Btn, bool); 5] = [
            (
                Rect::from_min_size(pos2(rc.left(), ay), vec2(w2, btn_h)),
                if saved { "SAVED TO LIBRARY" } else { "SAVE TO LIBRARY" },
                Btn::TSave,
                true,
            ),
            (Rect::from_min_size(pos2(rc.left() + w2 + 8.0, ay), vec2(w2, btn_h)), "COPY DECK CODE", Btn::TCopy, false),
            (
                Rect::from_min_size(pos2(rc.left(), ay + btn_h + 8.0), vec2(w3, btn_h)),
                "EDIT IN BUILDER",
                Btn::TEdit,
                false,
            ),
            (
                Rect::from_min_size(pos2(rc.left() + w3 + 8.0, ay + btn_h + 8.0), vec2(w3, btn_h)),
                "PLAY WITH IT",
                Btn::TPlay(you as u8),
                false,
            ),
            (
                Rect::from_min_size(pos2(rc.left() + 2.0 * (w3 + 8.0), ay + btn_h + 8.0), vec2(w3, btn_h)),
                "PLAY AGAINST IT",
                Btn::TPlay(foe as u8),
                false,
            ),
        ];
        for (br, lab, b, primary) in btns {
            button_look(
                p,
                br,
                lab,
                if primary && !saved { accent() } else { slate() },
                if primary && !saved { ON_ACCENT } else { TXT },
                hov(Hit::Btn(b)),
                true,
                0.0,
            );
            fr.hits.push((br, Hit::Btn(b), false));
        }
    }
}

// ---------------------------------------------------------------------- theorycraft on a phone
impl App {
    /// Theorycraft on a phone: tabs for Setup (legend, start, core, settings) and each step of a run,
    /// with Build & Test (or Finish Now and Cancel while running) pinned at the foot.
    fn draw_theory_phone(&self, p: &Painter, full: Rect, t: &Theory, now: f64, fr: &mut Frame) {
        use super::phone::{pg, PAD};
        let hov = |h: Hit| self.cur_hover == Some(h);
        let run = t.running();
        let (_row, bd) = self.ph_head(p, full, None, "Theorycraft", fr);
        let x0 = bd.left() + PAD;
        let x1 = bd.right() - PAD;
        let setup = self.ph.sub == 1;
        let tabs: [(&str, Btn, bool, bool); 5] = [
            ("Setup", Btn::PhSub(1), setup, true),
            ("Legend", Btn::TTab(T_LEGEND), !setup && t.tab == T_LEGEND, !run),
            ("Start", Btn::TTab(T_START), !setup && t.tab == T_START, !run),
            ("Cards", Btn::TTab(T_CARDS), !setup && t.tab == T_CARDS, t.legend.is_some() && !run),
            ("Results", Btn::TTab(T_RESULTS), !setup && t.tab == T_RESULTS, true),
        ];
        let tw = (x1 - x0 - 4.0 * 4.0) / 5.0;
        for (j, (lab, b, on, en)) in tabs.iter().enumerate() {
            let r = Rect::from_min_size(pos2(x0 + j as f32 * (tw + 4.0), bd.top() + 8.0), vec2(tw, 34.0));
            button_look(
                p,
                r,
                lab,
                if *on { selected() } else { option() },
                if *on { GOLD2 } else { TXT },
                hov(Hit::Btn(*b)),
                *en,
                0.0,
            );
            if *en {
                fr.hits.push((r, Hit::Btn(*b), false));
            }
        }
        let body_r = Rect::from_min_max(pos2(bd.left(), bd.top() + 50.0), bd.max);
        // the action, pinned
        let page = if run {
            let tuning = t.job.as_ref().is_some_and(|sh| {
                let pr = sh.progress.lock().unwrap();
                pr.frac < 0.65 && t.settings().tune_secs > 0 && !sh.stop.load(Ordering::Relaxed)
            });
            let r = Rect::from_min_max(pos2(x0, body_r.bottom() - 58.0), pos2(x1, body_r.bottom() - 8.0));
            p.rect_filled(Rect::from_min_max(pos2(body_r.left(), r.top() - 8.0), body_r.max), 0.0, alpha(BG0, 0.92));
            let half = (r.width() - 8.0) / 2.0;
            let a1 = Rect::from_min_size(r.min, vec2(half, r.height()));
            let a2 = Rect::from_min_size(pos2(a1.right() + 8.0, r.top()), vec2(half, r.height()));
            button_look(p, a1, "Finish Now", slate(), TXT, hov(Hit::Btn(Btn::TStop)), tuning, 0.0);
            if tuning {
                fr.hits.push((a1, Hit::Btn(Btn::TStop), false));
            }
            button_look(p, a2, "Cancel", red(), TXT, hov(Hit::Btn(Btn::TCancel)), true, 0.0);
            fr.hits.push((a2, Hit::Btn(Btn::TCancel), false));
            Rect::from_min_max(body_r.min, pos2(body_r.right(), r.top() - 8.0))
        } else {
            let primary = !(t.tab == T_RESULTS && !setup && t.report.is_some() && t.saved.is_none());
            self.ph_footer(
                p,
                body_r,
                if t.report.is_some() { "Build & Test Again" } else { "Build & Test" },
                Btn::TRun,
                if primary { accent() } else { slate() },
                t.legend.is_some(),
                fr,
            )
        };
        let wide = self.form == super::phone::Form::Wide;
        if setup {
            self.ph_scroll(p, page, pg::THEORY, fr, |p, mut y, fr| {
                y += 4.0;
                text_wrap(
                    p,
                    pos2(x0, y),
                    x1 - x0,
                    "Build around a legend, tune it with AI games, test it against the top 20 meta decks.",
                    body(12.5),
                    DIM,
                    0.0,
                    pos2(x0, y),
                );
                y += 40.0;
                // legend
                label(p, pos2(x0, y + 6.0), Align2::LEFT_CENTER, "Legend", 10.5, DIM);
                y += 18.0;
                let fw = 78.0;
                let fh = fw * 1.4;
                let lr = Rect::from_min_size(pos2(x0, y), vec2(fw, fh));
                match t.legend {
                    Some(l) => {
                        cat_face_code(p, lr, cd(l), &cd(l).key, CardLook::default());
                        fr.hits.push((lr, Hit::Cat(l), false));
                        let x = lr.right() + 12.0;
                        let (nm, sub) = match cd(l).full.split_once(", ") {
                            Some((a, b)) => (a.to_string(), b.to_string()),
                            None => (cd(l).full.clone(), String::new()),
                        };
                        text_rot(
                            p,
                            pos2(x, lr.top() + 14.0),
                            Align2::LEFT_CENTER,
                            &clip_text(p, &nm, display(21.0), x1 - x),
                            display(21.0),
                            GOLD2,
                            0.0,
                        );
                        text_rot(
                            p,
                            pos2(x, lr.top() + 38.0),
                            Align2::LEFT_CENTER,
                            &clip_text(p, &sub, body(12.5), x1 - x),
                            body(12.5),
                            TXT,
                            0.0,
                        );
                        let doms = cd(l).doms();
                        dots(p, pos2(x + 6.0, lr.top() + 58.0), &doms, 5.0);
                        if let Some(rk) = t.rank(l) {
                            label(
                                p,
                                pos2(x + doms.len() as f32 * 16.0 + 8.0, lr.top() + 58.0),
                                Align2::LEFT_CENTER,
                                &format!("Meta #{rk}"),
                                10.0,
                                ME,
                            );
                        }
                        let cr = Rect::from_min_size(pos2(x, lr.bottom() - 34.0), vec2((x1 - x).min(140.0), 34.0));
                        button_look(p, cr, "Change", slate(), TXT, hov(Hit::Btn(Btn::TTab(T_LEGEND))), !run, 0.0);
                        if !run {
                            fr.hits.push((cr, Hit::Btn(Btn::TTab(T_LEGEND)), false));
                        }
                    }
                    None => {
                        card_slot(p, lr);
                        let cr = Rect::from_min_size(
                            pos2(lr.right() + 12.0, lr.center().y - 20.0),
                            vec2((x1 - lr.right() - 12.0).min(200.0), 40.0),
                        );
                        button_look(
                            p,
                            cr,
                            "Pick a Legend",
                            accent(),
                            ON_ACCENT,
                            hov(Hit::Btn(Btn::TTab(T_LEGEND))),
                            !run,
                            0.0,
                        );
                        if !run {
                            fr.hits.push((cr, Hit::Btn(Btn::TTab(T_LEGEND)), false));
                        }
                    }
                }
                y += fh + 16.0;
                // starting list
                label(p, pos2(x0, y + 6.0), Align2::LEFT_CENTER, "Starting list", 10.5, DIM);
                y += 18.0;
                let sr = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 42.0));
                row_box(p, sr, false, hov(Hit::Btn(Btn::TTab(T_START))) && !run);
                let xw = if t.start.is_some() { 44.0 } else { 0.0 };
                let (txt, col) = match &t.start {
                    Some(s) => (s.name.clone(), TXT),
                    None => ("Closest list it knows (automatic)".to_string(), DIM),
                };
                text_rot(
                    p,
                    pos2(sr.left() + 12.0, sr.center().y),
                    Align2::LEFT_CENTER,
                    &clip_text(p, &txt, body(13.5), sr.width() - 24.0 - xw),
                    body(13.5),
                    col,
                    0.0,
                );
                if !run {
                    fr.hits.push((sr, Hit::Btn(Btn::TTab(T_START)), false));
                }
                if t.start.is_some() {
                    let xr =
                        Rect::from_min_size(pos2(sr.right() - 40.0, sr.top() + 4.0), vec2(36.0, sr.height() - 8.0));
                    button_look(p, xr, "×", slate(), OPP, hov(Hit::Btn(Btn::TFromAuto)), !run, 0.0);
                    if !run {
                        fr.hits.push((xr, Hit::Btn(Btn::TFromAuto), false));
                    }
                }
                y += 56.0;
                // core cards
                let n_core: u32 = t.core.iter().map(|x| x.1).sum();
                label(p, pos2(x0, y + 6.0), Align2::LEFT_CENTER, &format!("Core cards · {n_core}"), 10.5, DIM);
                if t.legend.is_some() && !run {
                    let ar = Rect::from_min_size(pos2(x1 - 110.0, y - 6.0), vec2(110.0, 28.0));
                    button_look(p, ar, "Add Cards", slate(), TXT, hov(Hit::Btn(Btn::TTab(T_CARDS))), true, 0.0);
                    fr.hits.push((ar, Hit::Btn(Btn::TTab(T_CARDS)), false));
                }
                y += 26.0;
                if t.core.is_empty() {
                    y += text_wrap(
                        p,
                        pos2(x0, y),
                        x1 - x0,
                        if t.legend.is_some() { "None yet · lock cards in under Cards" } else { "None yet" },
                        body(13.0),
                        DIM,
                        0.0,
                        pos2(x0, y),
                    ) + 10.0;
                }
                for &(c, n) in &t.core {
                    let row = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 40.0));
                    y += 44.0;
                    row_box(p, row, false, false);
                    dots(p, pos2(row.left() + 10.0, row.center().y), &cd(c).doms(), 3.5);
                    let bx = row.right() - 136.0;
                    p.text(
                        pos2(row.left() + 24.0, row.center().y),
                        Align2::LEFT_CENTER,
                        clip_text(p, &cd(c).full, body(13.5), bx - row.left() - 30.0),
                        body(13.5),
                        TXT,
                    );
                    fr.hits.push((Rect::from_min_max(row.min, pos2(bx, row.bottom())), Hit::Cat(c), false));
                    for (j, (lab, bt, x)) in
                        [("−", Btn::TDec(c), 0.0), ("+", Btn::TAdd(c), 62.0), ("×", Btn::TRem(c), 100.0)]
                            .iter()
                            .enumerate()
                    {
                        let br = Rect::from_min_size(pos2(bx + x, row.top() + 4.0), vec2(34.0, row.height() - 8.0));
                        button_look(p, br, lab, slate(), if j == 2 { OPP } else { TXT }, hov(Hit::Btn(*bt)), !run, 0.0);
                        if !run {
                            fr.hits.push((br, Hit::Btn(*bt), false));
                        }
                    }
                    p.text(pos2(bx + 48.0, row.center().y), Align2::CENTER_CENTER, n.to_string(), bold(14.0), GOLD2);
                }
                y += 8.0;
                // settings
                let chips = |labels: &[String], x0: f32, w: f32, y: f32, cur: u8, mk: fn(u8) -> Btn, fr: &mut Frame| {
                    let gap = 4.0;
                    let cw = (w - gap * (labels.len() as f32 - 1.0)) / labels.len() as f32;
                    for (k, lab) in labels.iter().enumerate() {
                        let (b, on) = (mk(k as u8), cur == k as u8);
                        let br = Rect::from_min_size(pos2(x0 + k as f32 * (cw + gap), y), vec2(cw, 36.0));
                        button_look(
                            p,
                            br,
                            lab,
                            if on { selected() } else { option() },
                            TXT,
                            hov(Hit::Btn(b)) && !run,
                            !run || on,
                            0.0,
                        );
                        if !run {
                            fr.hits.push((br, Hit::Btn(b), false));
                        }
                    }
                };
                label(p, pos2(x0, y + 6.0), Align2::LEFT_CENTER, "Tuning time", 10.5, DIM);
                chips(
                    &TUNE.iter().map(|x| x.1.to_string()).collect::<Vec<_>>(),
                    x0,
                    x1 - x0,
                    y + 18.0,
                    t.tune,
                    Btn::TTune,
                    fr,
                );
                y += 64.0;
                let half = (x1 - x0 - 12.0) / 2.0;
                label(
                    p,
                    pos2(x0, y + 6.0),
                    Align2::LEFT_CENTER,
                    "Games per swap",
                    10.5,
                    if st_tunes(t) { DIM } else { alpha(DIM, 0.5) },
                );
                label(p, pos2(x0 + half + 12.0, y + 6.0), Align2::LEFT_CENTER, "Final test games", 10.5, DIM);
                chips(
                    &PER_SWAP.iter().map(|n| n.to_string()).collect::<Vec<_>>(),
                    x0,
                    half,
                    y + 18.0,
                    t.per,
                    Btn::TPer,
                    fr,
                );
                chips(
                    &FINAL.iter().map(|n| n.to_string()).collect::<Vec<_>>(),
                    x0 + half + 12.0,
                    half,
                    y + 18.0,
                    t.fin,
                    Btn::TFinal,
                    fr,
                );
                y += 64.0;
                label(p, pos2(x0, y + 6.0), Align2::LEFT_CENTER, "Cards", 10.5, DIM);
                let sw2 = (x1 - x0 - 6.0) / 2.0;
                for (k, lab) in ["Any Card", "Only Cards I Own"].iter().enumerate() {
                    let on = t.owned_only == (k == 1);
                    let br = Rect::from_min_size(pos2(x0 + k as f32 * (sw2 + 6.0), y + 18.0), vec2(sw2, 36.0));
                    button_look(
                        p,
                        br,
                        lab,
                        if on { selected() } else { option() },
                        TXT,
                        hov(Hit::Btn(Btn::TOwned(k as u8))) && !run,
                        !run || on,
                        0.0,
                    );
                    if !run {
                        fr.hits.push((br, Hit::Btn(Btn::TOwned(k as u8)), false));
                    }
                }
                y += 66.0;
                let st = t.settings();
                let games = 20 * st.final_games * if st.tune_secs > 0 { 2 } else { 1 };
                y += text_wrap(
                    p,
                    pos2(x0, y),
                    x1 - x0,
                    &format!(
                        "{l} vs {l} AI · {} test games · {} thread{}",
                        games,
                        st.threads,
                        if st.threads == 1 { "" } else { "s" },
                        l = st.level.name()
                    ),
                    body(12.0),
                    DIM,
                    0.0,
                    pos2(x0, y),
                ) + 4.0;
                if st.tune_secs >= 600 {
                    y += text_wrap(
                        p,
                        pos2(x0, y),
                        x1 - x0,
                        "A long run: keep the app open. The screen stays on while it runs; leaving the app pauses it.",
                        body(12.0),
                        WARN,
                        0.0,
                        pos2(x0, y),
                    ) + 4.0;
                }
                y + 10.0
            });
            self.draw_notices(p, full, now);
            return;
        }
        match t.tab {
            T_LEGEND => self.ph_scroll(p, page, pg::THEORY + 100, fr, |p, mut y, fr| {
                y += 4.0;
                text_rot(
                    p,
                    pos2(x0, y + 8.0),
                    Align2::LEFT_CENTER,
                    "Pick a legend · gold numbers are its place in the meta",
                    body(12.5),
                    DIM,
                    0.0,
                );
                y += 24.0;
                let cols = if wide { 6 } else { 3 };
                let gap = 10.0;
                let cw = (x1 - x0 - gap * (cols as f32 - 1.0)) / cols as f32;
                let ch = cw * 1.4;
                let rowh = ch + 30.0;
                let clip = p.clip_rect();
                for (k, &l) in t.legends.iter().enumerate() {
                    let cr = Rect::from_min_size(
                        pos2(x0 + (k % cols) as f32 * (cw + gap), y + (k / cols) as f32 * rowh),
                        vec2(cw, ch),
                    );
                    if cr.bottom() < clip.top() - 40.0 || cr.top() > clip.bottom() + 40.0 {
                        continue;
                    }
                    let on = t.legend == Some(l);
                    cat_face_code(
                        p,
                        cr,
                        cd(l),
                        &cd(l).key,
                        CardLook {
                            glow: if on {
                                Some(GOLD2)
                            } else if hov(Hit::Btn(Btn::TLegend(l))) {
                                Some(GOLD)
                            } else {
                                None
                            },
                            ..Default::default()
                        },
                    );
                    if let Some(rk) = t.rank(l) {
                        badge(p, pos2(cr.right() - 16.0, cr.top() + 14.0), &format!("#{rk}"), GOLD2);
                    }
                    p.text(
                        pos2(cr.center().x, cr.bottom() + 12.0),
                        Align2::CENTER_CENTER,
                        clip_text(p, &cd(l).full, bold(11.5), cw),
                        bold(11.5),
                        if on { GOLD2 } else { TXT },
                    );
                    if !run {
                        fr.hits.push((cr, Hit::Btn(Btn::TLegend(l)), false));
                    }
                }
                y + t.legends.len().div_ceil(cols) as f32 * rowh + 8.0
            }),
            T_START => self.ph_scroll(p, page, pg::THEORY + 101, fr, |p, mut y, fr| {
                y += 4.0;
                text_wrap(
                    p,
                    pos2(x0, y),
                    x1 - x0,
                    "Start from a library deck. Tuning can change any card except your core and the Chosen Champion.",
                    body(12.5),
                    DIM,
                    0.0,
                    pos2(x0, y),
                );
                y += 42.0;
                let rh = 52.0;
                let ar = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, rh));
                let on = t.start.is_none();
                row_box(p, ar, on, hov(Hit::Btn(Btn::TFromAuto)) && !run);
                p.text(
                    pos2(ar.left() + 12.0, ar.top() + 17.0),
                    Align2::LEFT_CENTER,
                    "Closest list it knows",
                    bold(14.0),
                    if on { GOLD2 } else { TXT },
                );
                p.text(
                    pos2(ar.left() + 12.0, ar.top() + 36.0),
                    Align2::LEFT_CENTER,
                    clip_text(
                        p,
                        "The legend's meta list, a tournament list, or one sharing its domains",
                        body(12.0),
                        ar.width() - 24.0,
                    ),
                    body(12.0),
                    DIM,
                );
                if !run {
                    fr.hits.push((ar, Hit::Btn(Btn::TFromAuto), false));
                }
                y += rh + 12.0;
                let groups: [(&str, Vec<usize>); 4] = [
                    ("Your decks", (0..self.library.len()).filter(|&i| !self.library[i].builtin).collect()),
                    (
                        "Starter decks",
                        (0..self.library.len())
                            .filter(|&i| {
                                self.library[i].builtin
                                    && self.library[i].meta.is_none()
                                    && self.library[i].top.is_none()
                            })
                            .collect(),
                    ),
                    ("Meta decks", (0..self.library.len()).filter(|&i| self.library[i].meta.is_some()).collect()),
                    ("Top decks", (0..self.library.len()).filter(|&i| self.library[i].top.is_some()).collect()),
                ];
                let cols = if wide { 2 } else { 1 };
                let cw = (x1 - x0 - 8.0 * (cols as f32 - 1.0)) / cols as f32;
                for (gname, ids) in &groups {
                    if ids.is_empty() {
                        continue;
                    }
                    label(p, pos2(x0, y + 10.0), Align2::LEFT_CENTER, &format!("{gname} · {}", ids.len()), 10.5, DIM);
                    y += 26.0;
                    for (k, &i) in ids.iter().enumerate() {
                        let d = &self.library[i];
                        let r = Rect::from_min_size(
                            pos2(x0 + (k % cols) as f32 * (cw + 8.0), y + (k / cols) as f32 * (rh + 6.0)),
                            vec2(cw, rh),
                        );
                        let ok = d.deck.legend.is_some_and(|l| t.legends.contains(&l));
                        let on = t.start.as_ref().is_some_and(|s| s.idx == i && s.name == d.name);
                        let b = Btn::TFrom(i);
                        row_box(p, r, on, hov(Hit::Btn(b)) && ok && !run);
                        dots(p, pos2(r.left() + 14.0, r.center().y), &d.deck.identity(), 4.0);
                        let tx = r.left() + 14.0 + d.deck.identity().len().max(1) as f32 * 14.0 + 6.0;
                        let tw = r.right() - 12.0 - tx;
                        p.text(
                            pos2(tx, r.top() + 17.0),
                            Align2::LEFT_CENTER,
                            clip_text(p, &d.name, bold(14.0), tw),
                            bold(14.0),
                            if on {
                                GOLD2
                            } else if ok {
                                TXT
                            } else {
                                DIM
                            },
                        );
                        let sub = if ok {
                            d.deck.legend.map(|l| cd(l).full.clone()).unwrap_or_default()
                        } else {
                            "No legend to build on".into()
                        };
                        p.text(
                            pos2(tx, r.top() + 36.0),
                            Align2::LEFT_CENTER,
                            clip_text(p, &sub, body(12.0), tw),
                            body(12.0),
                            DIM,
                        );
                        if ok && !run {
                            fr.hits.push((r, Hit::Btn(b), false));
                        }
                    }
                    y += ids.len().div_ceil(cols) as f32 * (rh + 6.0) + 4.0;
                }
                y + 8.0
            }),
            T_CARDS => {
                let sr = Rect::from_min_size(pos2(x0, page.top()), vec2(x1 - x0, 38.0));
                field(p, sr);
                fr.tsearch = Some(sr);
                let grid_r = Rect::from_min_max(pos2(page.left(), sr.bottom() + 8.0), page.max);
                self.ph_scroll(p, grid_r, pg::THEORY + 102, fr, |p, mut y, fr| {
                    text_rot(
                        p,
                        pos2(x0, y + 8.0),
                        Align2::LEFT_CENTER,
                        &format!("{} cards · tap to lock one in, hold to read", t.results.len()),
                        body(12.0),
                        DIM,
                        0.0,
                    );
                    y += 22.0;
                    let cols = if wide { 5 } else { 3 };
                    let gap = 10.0;
                    let cw = (x1 - x0 - gap * (cols as f32 - 1.0)) / cols as f32;
                    let ch = cw * 1.4;
                    let rowh = ch + 18.0;
                    let clip = p.clip_rect();
                    for (k, &i) in t.results.iter().enumerate() {
                        let cr = Rect::from_min_size(
                            pos2(x0 + (k % cols) as f32 * (cw + gap), y + (k / cols) as f32 * rowh),
                            vec2(cw, ch),
                        );
                        if cr.bottom() < clip.top() - 30.0 || cr.top() > clip.bottom() + 30.0 {
                            continue;
                        }
                        let n = t.copies(i);
                        cat_face_code(
                            p,
                            cr,
                            cd(i),
                            &cd(i).key,
                            CardLook {
                                glow: if hov(Hit::Btn(Btn::TAdd(i))) {
                                    Some(GOLD2)
                                } else if n > 0 {
                                    Some(alpha(ME, 0.8))
                                } else {
                                    None
                                },
                                ..Default::default()
                            },
                        );
                        fr.hits.push((cr, Hit::Btn(Btn::TAdd(i)), false));
                        if n > 0 {
                            badge(p, pos2(cr.right() - 14.0, cr.top() + 14.0), &format!("x{n}"), ME);
                            let mr =
                                Rect::from_center_size(pos2(cr.left() + 16.0, cr.bottom() - 16.0), vec2(30.0, 30.0));
                            p.circle_filled(
                                mr.center(),
                                12.0,
                                if hov(Hit::Btn(Btn::TDec(i))) { OPP } else { alpha(BG0, 0.9) },
                            );
                            p.circle_stroke(mr.center(), 12.0, Stroke::new(1.2, OPP));
                            p.text(mr.center(), Align2::CENTER_CENTER, "−", bold(16.0), TXT);
                            fr.hits.push((mr, Hit::Btn(Btn::TDec(i)), false));
                        }
                        if let (true, Some(c)) = (t.owned_only, &self.coll) {
                            let k = c.owned.get(&i).copied().unwrap_or(0);
                            badge(
                                p,
                                pos2(cr.center().x, cr.bottom() + 1.0),
                                &format!("own {k}"),
                                if k == 0 { OPP } else { OK },
                            );
                        }
                    }
                    y + t.results.len().div_ceil(cols) as f32 * rowh + 8.0
                });
            }
            _ => self.ph_scroll(p, page, pg::THEORY + 103, fr, |p, y, fr| {
                self.theory_results_phone(p, x0, x1, y + 8.0, t, now, fr)
            }),
        }
        self.draw_notices(p, full, now);
    }

    /// The Results tab on a phone, in one column. Returns the y under it.
    fn theory_results_phone(
        &self,
        p: &Painter,
        x0: f32,
        x1: f32,
        mut y: f32,
        t: &Theory,
        now: f64,
        fr: &mut Frame,
    ) -> f32 {
        let (you, foe) = self.seats();
        let w = x1 - x0;
        if let Some(sh) = &t.job {
            let pr = sh.progress.lock().unwrap().clone();
            let games = sh.games.load(Ordering::Relaxed);
            let secs = (now - t.started).max(0.0);
            text_rot(p, pos2(x0, y + 12.0), Align2::LEFT_CENTER, "Working", display(22.0), GOLD2, 0.0);
            y += 32.0;
            let bar = Rect::from_min_size(pos2(x0, y), vec2(w, 12.0));
            let st = t.settings();
            let frac = if pr.final_from.is_none() && st.tune_secs > 0 {
                pr.frac.max(0.65 * (secs as f32 / st.tune_secs as f32).min(1.0))
            } else {
                pr.frac
            };
            p.rect_filled(bar, 2.0, Color32::from_rgb(8, 8, 10));
            p.rect_filled(
                Rect::from_min_size(bar.min, vec2(bar.width() * frac.clamp(0.0, 1.0), bar.height())),
                2.0,
                ACCENT,
            );
            y += 22.0;
            y += text_wrap(p, pos2(x0, y), w, &pr.phase, body(14.0), TXT, 0.0, pos2(x0, y)) + 6.0;
            let pace = if games == 0 {
                String::new()
            } else if games as f64 >= secs {
                format!(" · {:.0} games/s", games as f64 / secs.max(0.1))
            } else {
                format!(" · {:.1} s a game", secs / games as f64)
            };
            y += text_wrap(
                p,
                pos2(x0, y),
                w,
                &format!("{games} games played · {}{pace}", short_time(secs)),
                body(12.5),
                DIM,
                0.0,
                pos2(x0, y),
            ) + 12.0;
            if let (Some(a), Some(b)) = (pr.start_rate, pr.best_rate) {
                y += text_wrap(
                    p,
                    pos2(x0, y),
                    w,
                    &format!(
                        "Starting list {:.0}% → best so far {:.0}% ({} swaps tried, {} kept)",
                        a * 100.0,
                        b * 100.0,
                        pr.tried,
                        pr.kept.len()
                    ),
                    bold(14.0),
                    GOLD2,
                    0.0,
                    pos2(x0, y),
                ) + 12.0;
                label(p, pos2(x0, y + 6.0), Align2::LEFT_CENTER, "Swaps kept", 10.5, DIM);
                y += 20.0;
                for s in pr.kept.iter().rev().take(12) {
                    y += text_wrap(p, pos2(x0, y), w, s, body(13.0), TXT, 0.0, pos2(x0, y)) + 4.0;
                }
            }
            return y + 8.0;
        }
        if let Some(e) = &t.error {
            text_rot(p, pos2(x0, y + 12.0), Align2::LEFT_CENTER, "Couldn't finish", display(22.0), OPP, 0.0);
            return y + 34.0 + text_wrap(p, pos2(x0, y + 34.0), w, e, body(14.0), OPP, 0.0, pos2(x0, y)) + 10.0;
        }
        let Some(r) = &t.report else {
            return y + text_wrap(p, pos2(x0, y), w, "Choose a legend, lock in any cards you want to build around, then press Build & Test. It starts from the closest list it knows, or from a deck you pick under Start, tunes the other cards with AI-vs-AI games, then tests the result against each of the top 20 meta decks. Both sides are played by the Hard AI, so a run takes minutes.", body(14.0), DIM, 0.0, pos2(x0, y)) + 10.0;
        };
        let o = r.overall;
        let col = if o.rate() >= 0.55 {
            OK
        } else if o.rate() >= 0.45 {
            GOLD2
        } else {
            OPP
        };
        let big = text_rot(
            p,
            pos2(x0, y + 22.0),
            Align2::LEFT_CENTER,
            &format!("{:.0}%", o.rate() * 100.0),
            display(40.0),
            col,
            0.0,
        );
        text_rot(
            p,
            pos2(big.right() + 12.0, y + 12.0),
            Align2::LEFT_CENTER,
            &clip_text(p, &format!("vs the meta, ±{:.0}", o.margin() * 100.0), bold(13.5), x1 - big.right() - 12.0),
            bold(13.5),
            TXT,
            0.0,
        );
        let sub = if r.tuned {
            format!("{} games · start {:.0}% · {} swaps", o.games, r.start_overall.rate() * 100.0, r.tried)
        } else if r.tried > 0 {
            format!("{} games · {} swaps tried", o.games, r.tried)
        } else {
            format!("{} games · no tuning", o.games)
        };
        text_rot(
            p,
            pos2(big.right() + 12.0, y + 32.0),
            Align2::LEFT_CENTER,
            &clip_text(p, &sub, body(12.0), x1 - big.right() - 12.0),
            body(12.0),
            DIM,
            0.0,
        );
        y += 54.0;
        if t.stale() {
            y += text_wrap(
                p,
                pos2(x0, y),
                w,
                &format!(
                    "These results are for an earlier setup ({}). Press Build & Test again for the current one.",
                    cd(r.legend).full
                ),
                bold(12.5),
                OPP,
                0.0,
                pos2(x0, y),
            ) + 6.0;
        }
        for n in &r.notes {
            y += text_wrap(p, pos2(x0, y), w, n, body(12.5), WARN, 0.0, pos2(x0, y)) + 4.0;
        }
        // the actions
        let saved = t.saved.is_some();
        y = self.ph_button_row(
            p,
            x0,
            x1,
            y + 6.0,
            &[
                (
                    if saved { "Saved" } else { "Save to Library" },
                    Btn::TSave,
                    if saved { slate() } else { accent() },
                    true,
                ),
                ("Copy Code", Btn::TCopy, slate(), true),
            ],
            fr,
        );
        y = self.ph_button_row(
            p,
            x0,
            x1,
            y,
            &[
                ("Edit", Btn::TEdit, slate(), true),
                ("Play With It", Btn::TPlay(you as u8), slate(), true),
                ("Play Against", Btn::TPlay(foe as u8), slate(), true),
            ],
            fr,
        ) + 6.0;
        // matchups
        label(
            p,
            pos2(x0, y + 6.0),
            Align2::LEFT_CENTER,
            &format!("Matchups · {} AI · bar shows the 95% range", r.level.name()),
            10.0,
            DIM,
        );
        y += 20.0;
        for (k, (name, l)) in r.opps.iter().enumerate() {
            let row = Rect::from_min_size(pos2(x0, y), vec2(w, 40.0));
            y += 42.0;
            if k % 2 == 0 {
                p.rect_filled(row, 2.0, Color32::from_rgb(17, 18, 21));
            }
            dots(p, pos2(row.left() + 8.0, row.top() + 12.0), &cd(*l).doms(), 3.5);
            let m = r.matchups[k];
            let (lo, hi) = m.range();
            let mc = if m.rate() >= 0.55 {
                OK
            } else if m.rate() >= 0.45 {
                GOLD
            } else {
                OPP
            };
            let pr = text_rot(
                p,
                pos2(row.right() - 4.0, row.top() + 12.0),
                Align2::RIGHT_CENTER,
                &format!("{:.0}%  {:.0}–{:.0}", m.rate() * 100.0, lo * 100.0, hi * 100.0),
                bold(12.5),
                mc,
                0.0,
            );
            p.text(
                pos2(row.left() + 30.0, row.top() + 12.0),
                Align2::LEFT_CENTER,
                clip_text(p, name, body(12.5), pr.left() - row.left() - 40.0),
                body(12.5),
                TXT,
            );
            let bx =
                Rect::from_min_max(pos2(row.left() + 8.0, row.top() + 26.0), pos2(row.right() - 8.0, row.top() + 34.0));
            p.rect_filled(bx, 1.0, Color32::from_rgb(10, 10, 12));
            let x = |v: f32| bx.left() + bx.width() * v.clamp(0.0, 1.0);
            p.rect_filled(Rect::from_min_max(pos2(x(lo), bx.top()), pos2(x(hi), bx.bottom())), 1.0, alpha(mc, 0.25));
            p.rect_filled(Rect::from_min_max(bx.min, pos2(x(m.rate()), bx.bottom())), 1.0, alpha(mc, 0.75));
            p.line_segment(
                [pos2(x(0.5), bx.top() - 2.0), pos2(x(0.5), bx.bottom() + 2.0)],
                Stroke::new(1.0, alpha(DIM, 0.6)),
            );
        }
        // the deck
        y += 8.0;
        let ch = r.deck.champion.map(|c| cd(c).full.clone()).unwrap_or_default();
        label(p, pos2(x0, y + 6.0), Align2::LEFT_CENTER, "Deck", 10.5, DIM);
        y += 20.0;
        y += text_wrap(
            p,
            pos2(x0, y),
            w,
            &format!("{} · champion {}", cd(r.legend).full, ch),
            body(13.0),
            TXT,
            0.0,
            pos2(x0, y),
        ) + 2.0;
        y += text_wrap(p, pos2(x0, y), w, &format!("Started from {}", r.template), body(12.0), DIM, 0.0, pos2(x0, y))
            + 6.0;
        if !r.changes.is_empty() {
            let s: Vec<String> = r
                .changes
                .iter()
                .map(|(c, d)| format!("{}{} {}", if *d > 0 { "+" } else { "−" }, d.abs(), cd(*c).full))
                .collect();
            y += text_wrap(
                p,
                pos2(x0, y),
                w,
                &format!("Tuning changed: {}", s.join(" · ")),
                body(12.5),
                ME,
                0.0,
                pos2(x0, y),
            ) + 6.0;
        }
        let core: Vec<usize> = t.core.iter().map(|x| x.0).collect();
        let mut lines: Vec<(usize, u32)> = r.deck.main_with_champion();
        let grp = |i: usize| {
            let c = cd(i);
            if c.is_unit() {
                0
            } else if c.ctype == "Spell" {
                1
            } else {
                2
            }
        };
        lines.sort_by_key(|x| (grp(x.0), cd(x.0).energy.unwrap_or(0), cd(x.0).full.clone()));
        for (c, n) in &lines {
            let changed = r.changes.iter().any(|x| x.0 == *c && x.1 > 0);
            let locked = core.contains(c);
            let colr = if locked {
                GOLD
            } else if changed {
                ME
            } else {
                TXT
            };
            let ly = y + 11.0;
            if locked || changed {
                p.rect_filled(Rect::from_center_size(pos2(x0 + 3.0, ly), vec2(5.0, 5.0)), 1.0, colr);
            }
            p.text(pos2(x0 + 12.0, ly), Align2::LEFT_CENTER, format!("{n}"), bold(13.0), colr);
            p.text(
                pos2(x0 + 30.0, ly),
                Align2::LEFT_CENTER,
                clip_text(p, &cd(*c).full, body(13.0), w - 60.0),
                body(13.0),
                colr,
            );
            if let Some(e) = cd(*c).energy {
                p.text(pos2(x1, ly), Align2::RIGHT_CENTER, e.to_string(), body(12.0), DIM);
            }
            fr.hits.push((Rect::from_min_size(pos2(x0, y), vec2(w, 22.0)), Hit::Cat(*c), false));
            y += 22.0;
        }
        y += 4.0;
        y + text_wrap(
            p,
            pos2(x0, y),
            w,
            "Gold: your locked core · teal: added by tuning",
            body(11.5),
            DIM,
            0.0,
            pos2(x0, y),
        ) + 10.0
    }
}

/// Tuning is on (games per swap only matters then).
fn st_tunes(t: &Theory) -> bool {
    TUNE[t.tune as usize].0 > 0
}

/// "45 s", "4 min", "1 h 5 min"
pub(super) fn short_time(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    if s < 90 {
        format!("{s} s")
    } else if s < 3600 {
        format!("{} min", (s + 30) / 60)
    } else {
        let (h, m) = ((s + 30) / 3600, ((s + 30) % 3600) / 60);
        if m == 0 {
            format!("{h} h")
        } else {
            format!("{h} h {m} min")
        }
    }
}
