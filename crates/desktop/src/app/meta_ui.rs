//! Meta updates: build a new meta cycle from recent tournament lists on the web (riftdecks.com, and
//! Piltover Archive lists whose titles give a placing), look it
//! over against the one in use, and approve it (or go back to the bundled one). Nothing changes
//! until you approve. An approved update is kept in `meta_update.json` and loaded at start.

use super::decks_ui::{chip, clip_text, dots};
use super::*;
use rb_engine::meta::{self, MetaEntry, Pick, WebList};
use serde::{Deserialize, Serialize};

/// Legends in a proposed meta (the bundled one has 20).
const TOP: usize = 20;
/// Fewer legends than this isn't a meta worth installing.
const MIN_LEGENDS: usize = 8;

#[derive(Serialize, Deserialize)]
pub(super) struct Saved {
    pub when: u64,
    pub source: String,
    pub decks: Vec<MetaEntry>,
}

pub(super) fn path() -> std::path::PathBuf {
    std::env::var("RB_META_UPDATE_FILE")
        .map(Into::into)
        .unwrap_or_else(|_| library::data_dir().join("meta_update.json"))
}
/// Install the saved update, if there is one. Called before the library loads.
pub(super) fn load_and_install() -> Result<Option<u64>, String> {
    let Ok(t) = std::fs::read_to_string(path()) else { return Ok(None) };
    let r = serde_json::from_str::<Saved>(&t).map_err(|e| format!("couldn't be read ({e})")).and_then(|s| {
        meta::install(s.decks).map(|_| s.when).map_err(|e| format!("has a deck that doesn't import ({e})"))
    });
    match r {
        Ok(when) => Ok(Some(when)),
        // set it aside, so it isn't tried (and reported) at every start
        Err(e) => {
            let bad = path().with_extension("bad.json");
            let _ = std::fs::rename(path(), &bad);
            Err(format!("The saved meta update {e}, so the bundled meta is in use. It was moved to {}.", bad.display()))
        }
    }
}

/// The update screen.
pub(super) struct MetaView {
    /// the proposal, and how many web lists it was built from (rebuilt when that changes)
    pub picks: Vec<Pick>,
    pub from: usize,
    /// the web deck count when built (not all are tournament lists, so `from` can be smaller)
    pub src_n: usize,
    pub built_at: u64,
    /// legends in the meta now that the proposal drops
    pub out: Vec<String>,
    pub scroll: f32,
    /// built from given lists (scenes and tests): don't rebuild from the web decks
    pub pinned: bool,
}

/// The cached web decks that count toward a meta: tournament lists. riftdecks.com lists all are;
/// a Piltover Archive list counts when its title gives a placing ("1st", "Top 8", "Best of").
fn web_lists() -> Vec<WebList> {
    let n = crate::webdecks::status().0;
    (0..n)
        .filter_map(crate::webdecks::deck)
        .filter(|(w, _)| w.source == crate::webdecks::RD_NAME || !w.place.is_empty())
        .map(|(w, d)| WebList { title: w.title, url: w.url, place: w.place, deck: d, source: w.source })
        .collect()
}

impl MetaView {
    pub fn build(lists: &[WebList], fetched: u64) -> MetaView {
        let picks = meta::propose(lists, TOP);
        let out = meta::entries()
            .iter()
            .filter(|e| !picks.iter().any(|p| p.entry.legend == e.legend))
            .map(|e| e.legend.clone())
            .collect();
        MetaView {
            picks,
            from: lists.len(),
            src_n: crate::webdecks::status().0,
            built_at: fetched,
            out,
            scroll: 0.0,
            pinned: false,
        }
    }
}

/// Made-up tournament lists from the bundled decks (scenes and tests: the deck sites aren't reachable there).
pub(super) fn sample_lists() -> Vec<WebList> {
    let b = meta::bundled();
    let places = ["1st", "Top8", "2nd", "Top4", "Top16", "", "Top32", "1st", "Top8", ""];
    let mut v = vec![];
    for (k, e) in b.iter().enumerate().rev() {
        let mut d = e.deck();
        d.name = e.legend.clone();
        for r in 0..(1 + (k * 7) % 3) {
            v.push(WebList {
                title: format!("{} · {}", e.legend, ["Regional", "Nexus Night", "Store Champs"][r % 3]),
                url: format!("https://riftdecks.com/riftbound-metagame/deck-{k}{r}"),
                place: places[(k + r) % places.len()].into(),
                deck: d.clone(),
                source: "riftdecks.com".into(),
            });
        }
    }
    v
}

impl App {
    pub(super) fn open_meta_update(&mut self) {
        crate::webdecks::ensure();
        let (_, fetched, ..) = crate::webdecks::status();
        self.meta_view = Some(MetaView::build(&web_lists(), fetched));
        self.screen = Screen::MetaUpdate;
        self.overlay = None;
    }

    /// Rebuild the proposal when the web decks finish reading.
    pub(super) fn poll_meta_view(&mut self, ctx: &egui::Context) {
        if self.screen != Screen::MetaUpdate {
            return;
        }
        let (n, fetched, running, ..) = crate::webdecks::status();
        if running {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        if let Some(v) = self.meta_view.as_ref().filter(|v| !v.pinned) {
            if v.built_at != fetched || (v.src_n != n && !running) {
                self.meta_view = Some(MetaView::build(&web_lists(), fetched));
            }
        }
    }

    /// Library reload after the meta or the top decks change: keep your picks where they still
    /// exist. `new_cycle`: the meta decks changed, so the cycle starts over.
    pub(super) fn reload_library(
        &mut self,
        old: &'static [MetaEntry],
        old_top: &'static [rb_engine::top::TopDeck],
        new_cycle: bool,
        now: f64,
    ) {
        // a game or match left on the menu ends here (its replay is kept): its decks are library indices
        if self.mp.is_none() {
            if let Some(g) = self.g.take() {
                self.save_live(&g, now);
            }
            self.mtch = None;
            self.goldfish = None;
        }
        // a meta or top deck is followed by its legend (its list may change), anything else by name
        let keys: Vec<(String, Option<String>, Option<String>)> = self
            .slots
            .iter()
            .chain(std::iter::once(&self.deck_sel))
            .map(|&i| {
                self.library.get(i).map_or((String::new(), None, None), |d| {
                    (
                        d.name.clone(),
                        d.meta.and_then(|k| old.get(k)).map(|e| e.legend.clone()),
                        d.top.and_then(|k| old_top.get(k)).map(|e| e.legend.clone()),
                    )
                })
            })
            .collect();
        let (lib, warn) = library::load();
        self.library = lib;
        let find = |k: &(String, Option<String>, Option<String>), dflt: usize, lib: &Vec<LibDeck>| -> usize {
            let (now, now_top) = (meta::entries(), rb_engine::top::entries());
            match (&k.1, &k.2) {
                (Some(l), _) => lib
                    .iter()
                    .position(|d| d.meta.and_then(|m| now.get(m)).is_some_and(|e| e.legend == *l))
                    .or_else(|| lib.iter().position(|d| d.meta.is_some())),
                (None, Some(l)) => lib
                    .iter()
                    .position(|d| d.top.and_then(|m| now_top.get(m)).is_some_and(|e| e.legend == *l))
                    .or_else(|| lib.iter().position(|d| d.top.is_some())),
                (None, None) => lib.iter().position(|d| d.name == k.0),
            }
            .unwrap_or(dflt.min(lib.len() - 1))
        };
        self.slots = [find(&keys[0], 0, &self.library), find(&keys[1], 1, &self.library)];
        self.deck_sel = find(&keys[2], 0, &self.library);
        if let Some(m) = self.mp.as_mut() {
            m.my_deck = m.my_deck.min(self.library.len() - 1);
        }
        // a new set of meta decks starts a new cycle; it stays on only if every deck plays
        if new_cycle {
            self.meta.cycle = meta::Cycle::default();
            if self.meta.on && !self.meta_ready() {
                self.meta.on = false;
                self.toast("The meta cycle is off until every meta deck is scripted.".into(), WARN, now);
            }
            library::save_meta(&self.meta);
        }
        if let Some(t) = self.theory.as_mut() {
            t.ranks = super::theory_ui::meta_ranks();
        }
        if let Some(w) = warn {
            self.toast(w, OPP, now);
        }
    }

    pub(super) fn on_meta_btn(&mut self, b: Btn, now: f64) {
        match b {
            Btn::MetaUpd => self.open_meta_update(),
            Btn::MetaBack => {
                self.screen = Screen::Decks;
                self.meta_view = None;
            }
            Btn::MetaRefresh => {
                crate::webdecks::refresh();
            }
            Btn::MetaApprove => {
                let Some(v) = &self.meta_view else { return };
                if v.picks.len() < MIN_LEGENDS {
                    return;
                }
                let decks: Vec<MetaEntry> = v.picks.iter().map(|p| p.entry.clone()).collect();
                let n = decks.len();
                let old = meta::entries();
                if let Err(e) = meta::install(decks.clone()) {
                    self.toast(format!("Couldn't install it: {e}"), OPP, now);
                    return;
                }
                let mut srcs: Vec<String> =
                    v.picks.iter().map(|p| p.entry.event.split(", ").nth(1).unwrap_or("the web").to_string()).collect();
                srcs.sort();
                srcs.dedup();
                let src = srcs.join(" and ");
                let s = Saved { when: crate::replays::now_secs(), source: src.clone(), decks };
                let p = path();
                if let Some(d) = p.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                if let Err(e) = serde_json::to_string_pretty(&s)
                    .map_err(|e| e.to_string())
                    .and_then(|t| std::fs::write(&p, t).map_err(|e| e.to_string()))
                {
                    self.toast(format!("In use now, but couldn't save it for next time: {e}"), OPP, now);
                }
                self.meta_updated = Some(s.when);
                self.reload_library(old, rb_engine::top::entries(), true, now);
                self.toast(format!("Meta updated: {n} legends from {src}."), OK, now);
                self.screen = Screen::Decks;
                self.meta_view = None;
            }
            Btn::MetaRevert => {
                if !meta::is_updated() {
                    return;
                }
                let _ = std::fs::remove_file(path());
                let old = meta::entries();
                meta::uninstall();
                self.meta_updated = None;
                self.reload_library(old, rb_engine::top::entries(), true, now);
                self.toast("Back to the bundled meta.".into(), DIM, now);
                if let Some(v) = self.meta_view.as_mut().filter(|v| !v.pinned) {
                    let (_, f, ..) = crate::webdecks::status();
                    *v = MetaView::build(&web_lists(), f);
                }
            }
            _ => {}
        }
    }

    pub(super) fn meta_input(
        &mut self,
        ctx: &egui::Context,
        resp: &egui::Response,
        pointer: Option<Pos2>,
        fr: &Frame,
        now: f64,
    ) {
        if let (Some(pos), Some(v)) = (pointer, self.meta_view.as_mut()) {
            let dy = ctx.input(|i| i.smooth_scroll_delta.y);
            if dy != 0.0 {
                for (r, k, mx) in &fr.bscroll {
                    if r.contains(pos) && *k == 0 {
                        v.scroll = (v.scroll - dy).clamp(0.0, *mx);
                    }
                }
            }
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.on_meta_btn(Btn::MetaBack, now);
            return;
        }
        if resp.clicked() {
            if let Some(pos) = pointer {
                if let Some((_, Hit::Btn(b), _)) = fr.hits.iter().rev().find(|(r, _, _)| r.contains(pos)) {
                    self.on_meta_btn(*b, now);
                }
            }
        }
    }

    /// The meta update on a phone: what's new and the actions first, then a row per legend.
    fn draw_meta_update_phone(&self, p: &Painter, full: Rect, fr: &mut Frame) {
        use super::phone::{pg, PAD};
        let Some(v) = &self.meta_view else { return };
        let (n, fetched, running, (done, of), err) = crate::webdecks::status();
        let (_row, bd) = self.ph_head(p, full, Some(Btn::MetaBack), "Meta Update", fr);
        let ok = v.picks.len() >= MIN_LEGENDS && !running;
        let page = self.ph_footer(p, bd, "Approve & Use It", Btn::MetaApprove, accent(), ok, fr);
        let x0 = bd.left() + PAD;
        let x1 = bd.right() - PAD;
        self.ph_scroll(p, page, pg::META, fr, |p, mut y, fr| {
            y += 6.0;
            let now_line = match self.meta_updated { Some(t) => format!("In use: an update from {}", super::replay_ui::date(t)), None => "In use: the meta bundled with the app".into() };
            y += text_wrap(p, pos2(x0, y), x1 - x0, &now_line, body(12.5), DIM, 0.0, pos2(x0, y)) + 8.0;
            let src = if fetched == 0 { "Not read yet".to_string() } else { format!("From the web: {} placed lists · {n} decks · {}", v.from, super::replay_ui::date(fetched)) };
            y += text_wrap(p, pos2(x0, y), x1 - x0, &src, body(13.0), TXT, 0.0, pos2(x0, y)) + 6.0;
            if running { y += text_wrap(p, pos2(x0, y), x1 - x0, &format!("Reading {} · {done}/{of}", crate::webdecks::reading()), body(13.0), ME, 0.0, pos2(x0, y)) + 6.0; }
            else { let rep = crate::webdecks::report(); y = self.source_chips(p, x0, y, x1, &rep, None, fr); }
            if let (Some(e), false) = (&err, running) { y += text_wrap(p, pos2(x0, y), x1 - x0, &format!("Last read failed: {e}"), body(12.5), OPP, 0.0, pos2(x0, y)) + 6.0; }
            if !v.picks.is_empty() {
                let new = v.picks.iter().filter(|x| x.was.is_none()).count();
                let lists = v.picks.iter().filter(|x| meta::entries().iter().find(|o| o.legend == x.entry.legend).is_none_or(|o| o.code != x.entry.code)).count();
                let unplayable = v.picks.iter().filter(|x| x.unscripted > 0).count();
                y += text_wrap(p, pos2(x0, y), x1 - x0, &format!("{new} new legend{}, {lists} new list{}.", if new == 1 { "" } else { "s" }, if lists == 1 { "" } else { "s" }), bold(14.0), TXT, 0.0, pos2(x0, y)) + 4.0;
                if !v.out.is_empty() { y += text_wrap(p, pos2(x0, y), x1 - x0, &format!("Out: {}.", v.out.join(", ")), body(12.5), DIM, 0.0, pos2(x0, y)) + 4.0; }
                if unplayable > 0 { y += text_wrap(p, pos2(x0, y), x1 - x0, &format!("{unplayable} list{} with unscripted cards", if unplayable == 1 { "" } else { "s" }), body(12.5), WARN, 0.0, pos2(x0, y)) + 4.0; }
                if v.picks.len() < MIN_LEGENDS { y += text_wrap(p, pos2(x0, y), x1 - x0, &format!("Only {} legends: too few for a meta", v.picks.len()), body(12.5), OPP, 0.0, pos2(x0, y)) + 4.0; }
            }
            y += 6.0;
            let mut acts: Vec<(&str, Btn, (Color32, Color32), bool)> = vec![(if running { "Reading…" } else { "Read Again" }, Btn::MetaRefresh, slate(), !running)];
            if meta::is_updated() { acts.push(("Use Bundled", Btn::MetaRevert, slate(), true)); }
            y = self.ph_button_row(p, x0, x1, y, &acts, fr);
            y += text_wrap(p, pos2(x0, y), x1 - x0, "Legends are ranked by placings: 1st counts 8, 2nd 6, top 4 5, top 8 3, top 16 2, top 32 or \"best of\" 1.5, anything else 1. Each gets its best-placed legal list, a fully scripted one when there is one.", body(11.5), DIM, 0.0, pos2(x0, y)) + 12.0;
            label(p, pos2(x0, y + 6.0), Align2::LEFT_CENTER, &format!("Proposed · top {} legends", v.picks.len()), 10.5, DIM);
            y += 20.0;
            if v.picks.is_empty() {
                let msg = if running { "Reading the deck sites…".to_string() } else if err.is_some() { "Couldn't reach the deck sites".to_string() } else if n > 0 { format!("No placed tournament lists among {n} web decks yet") } else { "No web decks yet".into() };
                y += text_wrap(p, pos2(x0, y), x1 - x0, &msg, body(13.5), TXT, 0.0, pos2(x0, y)) + 8.0;
            }
            for pk in &v.picks {
                let r = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 64.0));
                y += 70.0;
                row_box(p, r, false, false);
                let e = &pk.entry;
                text_rot(p, pos2(r.left() + 26.0, r.top() + 20.0), Align2::RIGHT_CENTER, &e.rank.to_string(), figure(15.0), GOLD2, 0.0);
                let doms = rb_engine::decks::import(&e.code).map(|im| im.deck.identity()).unwrap_or_default();
                let old = meta::entries().iter().find(|x| x.legend == e.legend);
                let (ch, cc) = match (pk.was, old) {
                    (None, _) => ("NEW".to_string(), OK),
                    (Some(w), Some(o)) if o.code != e.code && w == e.rank => ("NEW LIST".into(), ME),
                    (Some(w), _) if w > e.rank => (format!("UP {}", w - e.rank), OK),
                    (Some(w), _) if w < e.rank => (format!("DOWN {}", e.rank - w), WARN),
                    _ => ("SAME".into(), DIM),
                };
                let cw = p.layout_no_wrap(ch.clone(), bold(9.5), TXT).size().x + 12.0;
                chip(p, pos2(r.right() - 10.0 - cw, r.top() + 20.0), &ch, cc);
                text_rot(p, pos2(r.left() + 36.0, r.top() + 20.0), Align2::LEFT_CENTER, &clip_text(p, &e.legend, bold(14.5), r.width() - 60.0 - cw), bold(14.5), TXT, 0.0);
                dots(p, pos2(r.left() + 42.0, r.top() + 42.0), &doms, 4.0);
                let place = if e.kind == "event" { e.event.split(',').next().unwrap_or("").to_string() } else { "no placing".into() };
                let (st, sc_) = if pk.unscripted == 0 { ("playable".to_string(), OK) } else { (format!("{} to script", pk.unscripted), WARN) };
                let sw = text_rot(p, pos2(r.right() - 10.0, r.top() + 46.0), Align2::RIGHT_CENTER, &st, body(11.5), sc_, 0.0);
                let tx = r.left() + 42.0 + doms.len().max(1) as f32 * 12.0 + 6.0;
                text_rot(p, pos2(tx, r.top() + 46.0), Align2::LEFT_CENTER, &clip_text(p, &format!("{} · {place} · tier {}", e.title, e.tier), body(11.5), sw.left() - tx - 8.0), body(11.5), DIM, 0.0);
            }
            y + 8.0
        });
    }

    pub(super) fn draw_meta_update(&self, p: &Painter, full: Rect, fr: &mut Frame) {
        let Some(v) = &self.meta_view else { return };
        if self.form.phone() {
            return self.draw_meta_update_phone(p, full, fr);
        }
        let hov = |h: Hit| self.cur_hover == Some(h);
        use super::shell::{GUTTER, MARGIN};
        let (x0, x1) = (full.left() + MARGIN, full.right() - MARGIN);
        let (n, fetched, running, (done, of), err) = crate::webdecks::status();
        let now_line = match self.meta_updated {
            Some(t) => format!("In use: an update from {}", super::replay_ui::date(t)),
            None => "In use: the meta bundled with the app".into(),
        };
        let (bar, _) =
            self.page_head(p, x0, x1, full.top(), Some(("Deck Library", Btn::MetaBack)), "Meta Update", &now_line, fr);
        let side_w = 330.0;
        let body_r = Rect::from_min_max(pos2(x0, bar.bottom()), pos2(x1, full.bottom() - MARGIN));
        let list = Rect::from_min_max(body_r.min, pos2(body_r.right() - side_w - GUTTER, body_r.bottom()));
        let side = Rect::from_min_max(pos2(list.right() + GUTTER, body_r.top()), body_r.max);
        // ---- the proposal
        panel(p, list, 14.0, LINE);
        let inner = list.shrink(14.0);
        label(
            p,
            pos2(inner.left(), inner.top() + 10.0),
            Align2::LEFT_CENTER,
            &format!("Proposed · top {} legends by tournament placings", v.picks.len()),
            10.5,
            DIM,
        );
        let rows = Rect::from_min_max(pos2(inner.left(), inner.top() + 28.0), inner.max);
        if v.picks.is_empty() {
            let msg = if running {
                format!("Reading {} · {done}/{of}", crate::webdecks::reading())
            } else if err.is_some() {
                "Couldn't reach the deck sites".to_string()
            } else if n > 0 {
                format!("No placed tournament lists among {n} web decks yet")
            } else {
                "No web decks yet".into()
            };
            text_wrap(
                p,
                rows.min + vec2(4.0, 10.0),
                rows.width() - 8.0,
                &msg,
                body(14.0),
                if err.is_some() && !running { OPP } else { TXT },
                0.0,
                rows.center(),
            );
        } else {
            let rp = p.with_clip_rect(rows.intersect(p.clip_rect()));
            let rh = 46.0;
            let max = (v.picks.len() as f32 * rh - rows.height()).max(0.0);
            let sc = v.scroll.min(max);
            let wide = rows.width() > 700.0;
            for (j, pk) in v.picks.iter().enumerate() {
                let r = Rect::from_min_size(
                    pos2(rows.left(), rows.top() + j as f32 * rh - sc),
                    vec2(rows.width(), rh - 4.0),
                );
                if r.bottom() < rows.top() || r.top() > rows.bottom() {
                    continue;
                }
                row_box(&rp, r, false, false);
                let e = &pk.entry;
                text_rot(
                    &rp,
                    pos2(r.left() + 30.0, r.center().y),
                    Align2::RIGHT_CENTER,
                    &e.rank.to_string(),
                    figure(15.0),
                    GOLD2,
                    0.0,
                );
                let doms = rb_engine::decks::import(&e.code).map(|im| im.deck.identity()).unwrap_or_default();
                text_rot(
                    &rp,
                    pos2(r.left() + 44.0, r.center().y - 8.0),
                    Align2::LEFT_CENTER,
                    &e.legend,
                    bold(15.0),
                    TXT,
                    0.0,
                );
                dots(&rp, pos2(r.left() + 50.0, r.center().y + 11.0), &doms, 4.0);
                // the list: title and placing
                let lx = r.left() + 170.0;
                let rx = r.right() - if wide { 300.0 } else { 190.0 };
                let place = if e.kind == "event" {
                    e.event.split(',').next().unwrap_or("").to_string()
                } else {
                    "no placing".into()
                };
                text_rot(
                    &rp,
                    pos2(lx, r.center().y - 8.0),
                    Align2::LEFT_CENTER,
                    &clip_text(&rp, &e.title, body(13.0), rx - lx - 10.0),
                    body(13.0),
                    TXT,
                    0.0,
                );
                text_rot(
                    &rp,
                    pos2(lx, r.center().y + 10.0),
                    Align2::LEFT_CENTER,
                    &clip_text(
                        &rp,
                        &format!(
                            "{place} · {} list{} for this legend · tier {}",
                            pk.lists,
                            if pk.lists == 1 { "" } else { "s" },
                            e.tier
                        ),
                        body(11.5),
                        rx - lx - 10.0,
                    ),
                    body(11.5),
                    DIM,
                    0.0,
                );
                // against the meta in use
                let old = meta::entries().iter().find(|x| x.legend == e.legend);
                let (ch, cc) = match (pk.was, old) {
                    (None, _) => ("NEW".to_string(), OK),
                    (Some(w), Some(o)) if o.code != e.code && w == e.rank => ("NEW LIST".into(), ME),
                    (Some(w), _) if w > e.rank => (format!("UP {}", w - e.rank), OK),
                    (Some(w), _) if w < e.rank => (format!("DOWN {}", e.rank - w), WARN),
                    _ => ("SAME".into(), DIM),
                };
                let mut cx = rx;
                cx += 6.0 + chip(&rp, pos2(cx, r.center().y), &ch, cc);
                if wide && pk.was.is_some() && old.is_some_and(|o| o.code != e.code) && ch != "NEW LIST" {
                    chip(&rp, pos2(cx, r.center().y), "NEW LIST", ME);
                }
                let (st, sc_) = if pk.unscripted == 0 {
                    ("PLAYABLE".to_string(), OK)
                } else {
                    (format!("{} TO SCRIPT", pk.unscripted), WARN)
                };
                label(&rp, pos2(r.right() - 12.0, r.center().y), Align2::RIGHT_CENTER, &st, 10.0, sc_);
            }
            fr.bscroll.push((rows, 0, max));
        }
        // ---- summary and actions
        panel(p, side, 14.0, LINE);
        let si = side.shrink(18.0);
        let mut y = si.top();
        heading(p, pos2(si.left(), y + 10.0), "From the web", 17.0, None);
        y += 34.0;
        let src = if fetched == 0 {
            "Not read yet".to_string()
        } else {
            format!("{} placed lists · {n} decks · {}", v.from, super::replay_ui::date(fetched))
        };
        y += text_wrap(p, pos2(si.left(), y), si.width(), &src, body(13.0), TXT, 0.0, side.center()) + 8.0;
        if running {
            y += text_wrap(
                p,
                pos2(si.left(), y),
                si.width(),
                &format!("Reading · {done}/{of}"),
                body(13.0),
                ME,
                0.0,
                side.center(),
            ) + 6.0;
        } else {
            let rep = crate::webdecks::report();
            y = self.source_chips(p, si.left(), y, si.right(), &rep, None, fr);
        }
        if let (Some(e), false) = (&err, running) {
            let er =
                text_rot(p, pos2(si.left(), y + 8.0), Align2::LEFT_CENTER, "Last read failed", body(12.5), OPP, 0.0);
            fr.tip(er, e.clone());
            y += 24.0;
        }
        if !v.picks.is_empty() {
            let new = v.picks.iter().filter(|x| x.was.is_none()).count();
            let lists = v
                .picks
                .iter()
                .filter(|x| {
                    meta::entries().iter().find(|o| o.legend == x.entry.legend).is_none_or(|o| o.code != x.entry.code)
                })
                .count();
            let unplayable = v.picks.iter().filter(|x| x.unscripted > 0).count();
            y += 8.0;
            y += text_wrap(
                p,
                pos2(si.left(), y),
                si.width(),
                &format!(
                    "{new} new legend{}, {lists} new list{}.",
                    if new == 1 { "" } else { "s" },
                    if lists == 1 { "" } else { "s" }
                ),
                bold(13.5),
                TXT,
                0.0,
                side.center(),
            ) + 6.0;
            if !v.out.is_empty() {
                y += text_wrap(
                    p,
                    pos2(si.left(), y),
                    si.width(),
                    &format!("Out: {}.", v.out.join(", ")),
                    body(13.0),
                    DIM,
                    0.0,
                    side.center(),
                ) + 6.0;
            }
            if unplayable > 0 {
                y += text_wrap(
                    p,
                    pos2(si.left(), y),
                    si.width(),
                    &format!("{unplayable} list{} with unscripted cards", if unplayable == 1 { "" } else { "s" }),
                    body(12.5),
                    WARN,
                    0.0,
                    side.center(),
                ) + 6.0;
            }
            if v.picks.len() < MIN_LEGENDS {
                y += text_wrap(
                    p,
                    pos2(si.left(), y),
                    si.width(),
                    &format!("Only {} legends: too few for a meta", v.picks.len()),
                    body(12.5),
                    OPP,
                    0.0,
                    side.center(),
                ) + 6.0;
            }
        }
        y += 10.0;
        let hr = text_rot(p, pos2(si.left(), y + 8.0), Align2::LEFT_CENTER, "How it ranks", body(11.5), DIM, 0.0);
        fr.tip(hr, "Legends are ranked by placings: 1st counts 8, 2nd 6, top 4 5, top 8 3, top 16 2, top 32 or \"best of\" 1.5, anything else 1. Each gets its best-placed legal list, a fully scripted one when there is one.");
        let mut by = si.bottom() - 48.0;
        let ok = v.picks.len() >= MIN_LEGENDS && !running;
        let ar = Rect::from_min_size(pos2(si.left(), by), vec2(si.width(), 48.0));
        button_look(
            p,
            ar,
            "APPROVE & USE IT",
            accent(),
            Color32::from_rgb(42, 29, 5),
            hov(Hit::Btn(Btn::MetaApprove)),
            ok,
            0.0,
        );
        if ok {
            fr.hits.push((ar, Hit::Btn(Btn::MetaApprove), false));
        }
        by -= 46.0;
        let rr = Rect::from_min_size(pos2(si.left(), by), vec2(si.width(), 38.0));
        button_look(
            p,
            rr,
            if running { "READING…" } else { "READ THE DECK SITES AGAIN" },
            slate(),
            TXT,
            hov(Hit::Btn(Btn::MetaRefresh)),
            !running,
            0.0,
        );
        if !running {
            fr.hits.push((rr, Hit::Btn(Btn::MetaRefresh), false));
        }
        if meta::is_updated() {
            by -= 46.0;
            let vr = Rect::from_min_size(pos2(si.left(), by), vec2(si.width(), 38.0));
            button_look(p, vr, "GO BACK TO THE BUNDLED META", slate(), TXT, hov(Hit::Btn(Btn::MetaRevert)), true, 0.0);
            fr.hits.push((vr, Hit::Btn(Btn::MetaRevert), false));
        }
    }
}
