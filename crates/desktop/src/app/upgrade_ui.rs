//! The upgrade advisor: which cards to get next, for one deck or for your whole collection, within
//! a number of new cards. The search is `rb_engine::upgrade`, on its own thread; you can leave the
//! page while it runs. Opened from the deck library.

use super::decks_ui::clip_text;
use super::phone::{pg, PAD};
use super::*;
use rb_engine::ai::Level;
use rb_engine::catalog::catalog;
use rb_engine::upgrade::{self as up, Ask, Pick, Report, Settings, Shared};
use std::sync::atomic::Ordering;
use std::sync::Arc;

const LIMITS: [u32; 4] = [3, 5, 10, 15];
const TIMES: [(&str, u32); 4] = [("1 min", 60), ("5 min", 300), ("20 min", 1200), ("1 h", 3600)];

pub(super) struct UpView {
    /// the deck being upgraded: its name and list
    deck: Option<(String, rb_engine::decks::Deck)>,
    /// 0 this deck, 1 the whole collection
    mode: u8,
    limit: u8,
    time: u8,
    job: Option<Arc<Shared>>,
    started: f64,
    pub report: Option<Report>,
    error: Option<String>,
    saved: Option<usize>,
    scroll: f32,
}
impl UpView {
    pub fn running(&self) -> bool {
        self.job.is_some()
    }
}

fn cd(i: usize) -> &'static rb_engine::catalog::CardData {
    catalog().get(i)
}
fn signed(v: f32) -> String {
    format!("{}{:.1}", if v < 0.0 { "−" } else { "+" }, v.abs() * 100.0)
}

impl App {
    /// Open the advisor on a library deck (or on what it was showing, while a search runs).
    pub(super) fn open_upgrade(&mut self, lib: usize, now: f64) {
        if self.coll.is_none() {
            self.toast("Add your collection first, so it knows what you own.".into(), WARN, now);
            self.open_collection();
            return;
        }
        crate::prices::ensure();
        let deck = self.library.get(lib).filter(|d| d.deck.legend.is_some()).map(|d| (d.name.clone(), d.deck.clone()));
        let v = self.upgrade.get_or_insert(UpView {
            deck: None,
            mode: 0,
            limit: 1,
            time: 1,
            job: None,
            started: 0.0,
            report: None,
            error: None,
            saved: None,
            scroll: 0.0,
        });
        if !v.running() && deck.as_ref().map(|d| &d.0) != v.deck.as_ref().map(|d| &d.0) {
            v.deck = deck;
            if v.mode == 0 {
                v.report = None;
                v.error = None;
            }
        }
        if v.deck.is_none() {
            v.mode = 1;
        }
        self.screen = Screen::Upgrade;
        self.overlay = None;
    }

    pub(super) fn on_upgrade_btn(&mut self, b: Btn, ctx: &egui::Context, now: f64) {
        if b == Btn::UpOpen {
            return self.open_upgrade(self.deck_sel, now);
        }
        let owned = self.coll.as_ref().map(|c| c.owned.clone());
        let Some(v) = self.upgrade.as_mut() else { return };
        match b {
            Btn::UpBack => self.screen = Screen::Decks,
            Btn::UpMode(m) if !v.running() && m != v.mode && (m == 1 || v.deck.is_some()) => {
                v.mode = m;
                v.report = None;
                v.error = None;
            }
            Btn::UpLimit(k) if !v.running() => v.limit = k.min(3),
            Btn::UpTime(k) if !v.running() => v.time = k.min(3),
            Btn::UpRun if !v.running() => {
                let Some(owned) = owned else { return };
                let ask = match (&v.deck, v.mode) {
                    (Some((n, d)), 0) => Ask::Deck(n.clone(), Box::new(d.clone())),
                    _ => Ask::Collection,
                };
                let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
                let st = Settings {
                    budget: LIMITS[v.limit as usize],
                    secs: if cfg!(test) { 1 } else { TIMES[v.time as usize].1 },
                    final_games: if cfg!(test) { 1 } else { [5, 10, 20, 20][v.time as usize] },
                    final_level: if cfg!(test) { Level::Normal } else { Level::Hard },
                    threads: cores.saturating_sub(1).max(1),
                    // a fresh seed each run: running again is a second opinion
                    seed: crate::replays::now_secs() ^ (now * 1000.0) as u64,
                };
                let sh = Arc::new(Shared::default());
                let s2 = sh.clone();
                std::thread::spawn(move || {
                    let _awake = crate::awake::KeepAwake::new();
                    up::run(ask, &owned, st, &s2)
                });
                v.job = Some(sh);
                v.started = now;
                v.report = None;
                v.error = None;
                v.saved = None;
                v.scroll = 0.0;
            }
            Btn::UpStop => {
                if let Some(j) = &v.job {
                    j.stop.store(true, Ordering::Relaxed);
                }
            }
            Btn::UpCancel => {
                if let Some(j) = &v.job {
                    j.cancel.store(true, Ordering::Relaxed);
                }
            }
            Btn::UpCopy => {
                if let Some(r) = v.report.as_ref().filter(|r| !r.picks.is_empty()) {
                    let n: u32 = r.picks.iter().map(|p| p.copies).sum();
                    ctx.copy_text(up::shopping_list(&r.picks));
                    self.toast(format!("Shopping list copied: {n} card{}.", if n == 1 { "" } else { "s" }), ME, now);
                }
            }
            Btn::UpSave => {
                if v.saved.is_some() {
                    return;
                }
                let Some((name, deck)) =
                    v.report.as_ref().and_then(|r| Some((format!("{} upgraded", r.name), r.after.clone()?)))
                else {
                    return;
                };
                self.library.push(LibDeck::new(name.clone(), deck, false));
                v.saved = Some(self.library.len() - 1);
                match library::save(&self.library) {
                    Ok(()) => self.toast(format!("Saved {name} to your decks."), OK, now),
                    Err(e) => self.toast(format!("Couldn't save to disk: {e}"), OPP, now),
                }
            }
            _ => {}
        }
    }

    /// Pick up a finished search.
    pub(super) fn poll_upgrade(&mut self, now: f64) {
        let Some(v) = self.upgrade.as_mut() else { return };
        let Some(sh) = v.job.clone() else { return };
        let Some(r) = sh.result.lock().unwrap().take() else { return };
        v.job = None;
        let msg = match r {
            Ok(r) => {
                let n: u32 = r.picks.iter().map(|p| p.copies).sum();
                v.report = Some(r);
                (format!("Upgrade search done: {n} card{} to get.", if n == 1 { "" } else { "s" }), OK)
            }
            Err(_) if sh.cancel.load(Ordering::Relaxed) => ("Upgrade search cancelled.".into(), DIM),
            Err(e) => {
                v.error = Some(e.clone());
                (e, WARN)
            }
        };
        self.toast(msg.0, msg.1, now);
    }

    pub(super) fn upgrade_input(
        &mut self,
        ctx: &egui::Context,
        resp: &egui::Response,
        pointer: Option<Pos2>,
        fr: &Frame,
        now: f64,
    ) {
        if let (Some(pos), Some(v)) = (pointer, self.upgrade.as_mut()) {
            let dy = ctx.input(|i| i.smooth_scroll_delta.y);
            for (r, _, mx) in &fr.bscroll {
                if r.contains(pos) {
                    v.scroll = (v.scroll - dy).clamp(0.0, *mx);
                }
            }
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.screen = Screen::Decks;
            return;
        }
        if resp.clicked() {
            if let Some(Hit::Btn(b)) = pointer.and_then(|pos| phone::pick(pos, &fr.hits)) {
                self.on_upgrade_btn(b, ctx, now);
            }
        }
    }

    pub(super) fn draw_upgrade(&self, p: &Painter, full: Rect, now: f64, fr: &mut Frame) {
        let Some(v) = &self.upgrade else { return };
        let limits = LIMITS.map(|n| format!("{n} cards"));
        let limit_btns = [0, 1, 2, 3].map(Btn::UpLimit);
        let times = TIMES.map(|t| t.0.to_string());
        let time_btns = [0, 1, 2, 3].map(Btn::UpTime);
        let modes = ["This Deck".to_string(), "All My Cards".to_string()];
        let mode_btns = [Btn::UpMode(0), Btn::UpMode(1)];
        let what = match (&v.deck, v.mode) {
            (Some((n, _)), 0) => format!("{n}: the cards you don't own that would raise its win rate most."),
            (None, _) => {
                "Which cards help the most decks you could build. (Pick a deck in the library for its own upgrades.)"
                    .into()
            }
            _ => "Which cards help the most decks you could build.".into(),
        };
        let time_note = if v.mode == 0 {
            "How long to search. A Hard AI test of the deck before and after comes on top."
        } else {
            "How long to search. More time tells close cards apart."
        };
        if self.form.phone() {
            let (_row, bd) = self.ph_head(p, full, Some(Btn::UpBack), "Upgrades", fr);
            let bd = match v.running() {
                true => bd,
                false => {
                    let lab = if v.report.is_some() { "Search Again" } else { "Find Upgrades" };
                    self.ph_footer(p, bd, lab, Btn::UpRun, accent(), true, fr)
                }
            };
            let (x0, x1) = (bd.left() + PAD, bd.right() - PAD);
            self.ph_scroll(p, bd, pg::UPGRADE, fr, |p, mut y, fr| {
                y += 6.0;
                if v.running() {
                    y = self.draw_up_progress(p, x0, x1, y, now, fr);
                } else {
                    let locked = v.deck.is_none().then_some(0);
                    y = self.ph_options(p, x0, x1, y, "For", &modes, v.mode as usize, &mode_btns, &what, locked, fr);
                    y = self.ph_options(
                        p,
                        x0,
                        x1,
                        y,
                        "New cards at most",
                        &limits,
                        v.limit as usize,
                        &limit_btns,
                        "",
                        None,
                        fr,
                    );
                    y = self.ph_options(
                        p,
                        x0,
                        x1,
                        y,
                        "Search time",
                        &times,
                        v.time as usize,
                        &time_btns,
                        time_note,
                        None,
                        fr,
                    );
                }
                self.draw_up_results(p, x0, x1, y, fr)
            });
            return;
        }
        use super::shell::{GUTTER, MARGIN};
        let w = (full.width() - MARGIN * 2.0).min(1240.0);
        let x = full.center().x - w / 2.0;
        let (row, _) =
            self.page_head(p, x, x + w, full.top(), Some(("Deck Library", Btn::UpBack)), "Upgrade Advisor", "", fr);
        let area = Rect::from_min_max(pos2(x, row.bottom()), pos2(x + w, full.bottom() - MARGIN));
        let left = Rect::from_min_size(area.min, vec2(380.0, area.height()));
        panel(p, left, 3.0, LINE);
        let (x0, x1) = (left.left() + 20.0, left.right() - 20.0);
        let mut y = left.top() + 18.0;
        let locked = v.deck.is_none().then_some(0);
        // (the settings stay in view while it runs, but don't answer)
        let n0 = fr.hits.len();
        y = self.ph_options(p, x0, x1, y, "For", &modes, v.mode as usize, &mode_btns, &what, locked, fr) + 6.0;
        y = self.ph_options(p, x0, x1, y, "New cards at most", &limits, v.limit as usize, &limit_btns, "", None, fr)
            + 6.0;
        y = self.ph_options(p, x0, x1, y, "Search time", &times, v.time as usize, &time_btns, time_note, None, fr)
            + 6.0;
        if v.running() {
            fr.hits.truncate(n0);
            self.draw_up_progress(p, x0, x1, y, now, fr);
        } else {
            let lab = if v.report.is_some() { "SEARCH AGAIN" } else { "FIND UPGRADES" };
            self.ph_button(p, x0, x1, y, lab, Btn::UpRun, accent(), true, fr);
        }
        let right = Rect::from_min_max(pos2(left.right() + GUTTER, area.top()), area.max);
        panel(p, right, 3.0, LINE);
        let inner = right.shrink2(vec2(20.0, 14.0));
        let cp = p.with_clip_rect(inner.intersect(p.clip_rect()));
        let h0 = fr.hits.len();
        let end = self.draw_up_results(&cp, inner.left(), inner.right() - 6.0, inner.top() - v.scroll, fr);
        for h in &mut fr.hits[h0..] {
            h.0 = if h.0.intersects(inner) { h.0.intersect(inner) } else { Rect::NOTHING };
        }
        let max = (end + v.scroll - inner.bottom()).max(0.0);
        fr.bscroll.push((right, 0, max));
        if max > 1.0 {
            let bh = (inner.height() * inner.height() / (inner.height() + max)).max(30.0);
            let by = inner.top() + (inner.height() - bh) * (v.scroll / max).clamp(0.0, 1.0);
            p.rect_filled(Rect::from_min_size(pos2(right.right() - 8.0, by), vec2(3.0, bh)), 1.5, alpha(GOLD, 0.4));
        }
    }

    fn draw_up_progress(&self, p: &Painter, x0: f32, x1: f32, mut y: f32, now: f64, fr: &mut Frame) -> f32 {
        let Some(v) = &self.upgrade else { return y };
        let Some(sh) = &v.job else { return y };
        let pr = sh.progress.lock().unwrap().clone();
        let games = sh.inner.games.load(Ordering::Relaxed);
        label(p, pos2(x0, y + 8.0), Align2::LEFT_CENTER, "Searching", 10.5, GOLD2);
        let el = (now - v.started).max(0.0) as u32;
        let right = format!("{}:{:02} · {} games", el / 60, el % 60, super::goldfish_ui::thou(games));
        text_rot(p, pos2(x1, y + 8.0), Align2::RIGHT_CENTER, &right, body(12.0), DIM, 0.0);
        y += 22.0;
        let bar = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 8.0));
        p.rect_filled(bar, 4.0, Color32::from_rgb(20, 22, 26));
        p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * pr.frac.clamp(0.01, 1.0), 8.0)), 4.0, GOLD);
        y += 16.0;
        let t = clip_text(p, &pr.phase, body(13.0), x1 - x0);
        text_rot(p, pos2(x0, y + 8.0), Align2::LEFT_CENTER, &t, body(13.0), TXT, 0.0);
        y += 26.0;
        let stopping = sh.stop.load(Ordering::Relaxed);
        let stop = if stopping { "Finishing…" } else { "Finish Now" };
        y = self.ph_button_row(
            p,
            x0,
            x1,
            y,
            &[(stop, Btn::UpStop, slate(), !stopping), ("Cancel", Btn::UpCancel, slate(), true)],
            fr,
        );
        y + 8.0
    }

    /// The picks (so far, or the finished report's) from `y` down. Returns where they end.
    fn draw_up_results(&self, p: &Painter, x0: f32, x1: f32, mut y: f32, fr: &mut Frame) -> f32 {
        let Some(v) = &self.upgrade else { return y };
        let w = x1 - x0;
        let wrap =
            |t: &str, f: egui::FontId, c: Color32, y: f32| text_wrap(p, pos2(x0, y), w, t, f, c, 0.0, pos2(x0, y));
        if let Some(e) = &v.error {
            return y + 8.0 + wrap(e, body(14.0), WARN, y + 8.0);
        }
        let Some(r) = &v.report else {
            let so_far = v.job.as_ref().map(|j| j.progress.lock().unwrap().picks.clone()).unwrap_or_default();
            if so_far.is_empty() {
                let t = if v.running() {
                    "Cards worth getting show up here as it finds them."
                } else {
                    "It starts from the version you can build today, tries each card you're missing in hundreds of quick games against the top 20 meta decks, and keeps the ones that win more."
                };
                return y + 10.0 + wrap(t, body(13.5), DIM, y + 10.0);
            }
            label(p, pos2(x0, y + 8.0), Align2::LEFT_CENTER, "Found so far", 10.5, GOLD2);
            y += 24.0;
            for k in &so_far {
                y = self.draw_pick(p, x0, x1, y, k, v.mode == 1, fr);
            }
            return y;
        };
        // ---- the verdict
        if let Some((a, b, e)) = &r.test {
            let d = b.rate() - a.rate();
            let sure = d > 2.0 * e;
            label(p, pos2(x0, y + 8.0), Align2::LEFT_CENTER, "Hard AI test vs the meta", 10.5, GOLD2);
            y += 20.0;
            let t = format!("{:.0}% → {:.0}%", a.rate() * 100.0, b.rate() * 100.0);
            let tr = text_rot(
                p,
                pos2(x0, y + 18.0),
                Align2::LEFT_CENTER,
                &t,
                bold(28.0),
                if d > 0.0 { OK } else { OPP },
                0.0,
            );
            let s = format!("{} points ± {:.1}", signed(d), e * 200.0);
            text_rot(p, pos2(tr.right() + 14.0, y + 20.0), Align2::LEFT_CENTER, &s, body(13.5), DIM, 0.0);
            y += 42.0;
            let note = if sure {
                format!("Same {} games before and after. The gain is bigger than luck explains.", a.games)
            } else if d > 0.0 {
                format!(
                    "Same {} games before and after. A gain this size could still be luck; a longer search tests more.",
                    a.games
                )
            } else {
                format!("Same {} games before and after. The Hard AI didn't win more with these cards, so don't rush to buy them.", a.games)
            };
            y += wrap(&note, body(13.0), if sure { TXT } else { WARN }, y) + 12.0;
        }
        if v.mode == 1 && !r.decks.is_empty() {
            let l: Vec<String> = r.decks.iter().map(|d| format!("{} ({} short)", cd(d.1).name, d.2)).collect();
            y += wrap(&format!("Decks you're closest to: {}.", l.join(", ")), body(13.0), DIM, y) + 10.0;
        }
        if r.picks.is_empty() {
            y += wrap("No cards to recommend.", bold(15.0), TXT, y) + 8.0;
        } else {
            let n: u32 = r.picks.iter().map(|k| k.copies).sum();
            let (mut cost, mut un) = (0.0, 0);
            for k in &r.picks {
                match crate::prices::price(k.card) {
                    Some(c) => cost += c * k.copies as f64,
                    None => un += k.copies,
                }
            }
            label(p, pos2(x0, y + 8.0), Align2::LEFT_CENTER, &format!("Get these · {n}"), 10.5, GOLD2);
            if un < n {
                let more = if un > 0 { format!(" + {un} unpriced") } else { String::new() };
                let t = format!("about {}{more}", crate::prices::fmt(cost));
                text_rot(p, pos2(x1, y + 8.0), Align2::RIGHT_CENTER, &t, body(12.5), DIM, 0.0);
            }
            y += 24.0;
            for k in &r.picks {
                y = self.draw_pick(p, x0, x1, y, k, v.mode == 1, fr);
            }
            y += 4.0;
            let mut b = vec![("Copy Shopping List", Btn::UpCopy, slate(), true)];
            if r.after.is_some() {
                let lab = if v.saved.is_some() { "Saved" } else { "Save Upgraded Deck" };
                b.push((lab, Btn::UpSave, slate(), v.saved.is_none()));
            }
            y = self.ph_button_row(p, x0, x1.min(x0 + 520.0), y, &b, fr) + 4.0;
        }
        for n in &r.notes {
            y += wrap(n, body(12.5), DIM, y) + 6.0;
        }
        let foot = if v.mode == 0 {
            "Each card's gain is an estimate from quick Normal AI games. Trust the Hard test above over the single cards. None of it is tournament odds."
        } else {
            "Gains are averages from quick Normal AI games in your version of each deck. Use them to rank cards, not as win rates."
        };
        y + wrap(foot, body(12.0), alpha(DIM, 0.85), y) + 12.0
    }

    fn draw_pick(&self, p: &Painter, x0: f32, x1: f32, y: f32, k: &Pick, coll: bool, fr: &mut Frame) -> f32 {
        let h = 92.0;
        let r = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, h - 8.0));
        tile(p, r);
        let c = cd(k.card);
        let ch = r.height() - 10.0;
        cat_face(p, Rect::from_min_size(r.min + vec2(6.0, 5.0), vec2(ch / 1.4, ch)), c, CardLook::default());
        let x = r.left() + ch / 1.4 + 18.0;
        let price = crate::prices::price(k.card).map(|v| crate::prices::fmt(v * k.copies as f64));
        let pw = price
            .map(|t| {
                text_rot(p, pos2(r.right() - 12.0, r.top() + 20.0), Align2::RIGHT_CENTER, &t, bold(13.5), TXT, 0.0)
            })
            .map_or(0.0, |t| t.width() + 12.0);
        let w = r.right() - 12.0 - x;
        let name = clip_text(p, &format!("{} × {}", k.copies, c.full), bold(16.0), w - pw);
        text_rot(p, pos2(x, r.top() + 20.0), Align2::LEFT_CENTER, &name, bold(16.0), GOLD2, 0.0);
        let (gt, gc) = match k.gain {
            None => ("Needed to build it at all".to_string(), WARN),
            Some((g, e)) => (
                format!("{} points ± {:.1}{}", signed(g), e * 200.0, if coll { " a deck" } else { "" }),
                if g > 2.0 * e { OK } else { TXT },
            ),
        };
        text_rot(
            p,
            pos2(x, r.top() + 43.0),
            Align2::LEFT_CENTER,
            &clip_text(p, &gt, bold(13.5), w),
            bold(13.5),
            gc,
            0.0,
        );
        let third = if coll {
            let l: Vec<&str> = k.helps.iter().map(|&l| cd(l).name.as_str()).collect();
            format!("Helps {}", l.join(", "))
        } else if k.out.is_empty() {
            String::new()
        } else {
            let l: Vec<String> = k.out.iter().map(|o| format!("{} {}", o.1, cd(o.0).full)).collect();
            format!("Replaces {}", l.join(", "))
        };
        text_rot(
            p,
            pos2(x, r.top() + 64.0),
            Align2::LEFT_CENTER,
            &clip_text(p, &third, body(12.5), w),
            body(12.5),
            DIM,
            0.0,
        );
        fr.tip(r, if c.text.is_empty() { c.full.clone() } else { rb_engine::catalog::pretty(&c.text, &c.doms()) });
        y + h
    }

    /// Screenshots: the page before a search, and a finished one (`upgrade`, `upgrade_done`,
    /// `upgrade_all`). Needs a collection; without one it makes one up.
    pub(super) fn scene_upgrade(&mut self, which: &str) {
        let meta = rb_engine::meta::entries();
        let deck = meta[0].deck();
        if self.coll.is_none() {
            let mut owned: rb_engine::collection::Owned = Default::default();
            for e in meta.iter().take(4) {
                for (c, n) in rb_engine::collection::needs(&e.deck(), true).into_iter().step_by(2) {
                    owned.insert(c, n);
                }
                owned.insert(e.deck().legend.unwrap(), 1);
            }
            self.coll = Some(collection_ui::Coll { owned, when: 0, runes: false });
        }
        let i = self.library.iter().position(|d| d.deck.legend == deck.legend).unwrap_or(0);
        self.deck_sel = i;
        self.open_upgrade(i, 0.0);
        let Some(v) = self.upgrade.as_mut() else { return };
        if which == "upgrade" {
            return;
        }
        let cards: Vec<usize> = deck.main.iter().map(|x| x.0).collect();
        let rec = |wins: f32| rb_engine::theory::Record { wins, games: 200, stalls: 0 };
        let all = which == "upgrade_all";
        v.mode = u8::from(all);
        let pick = |k: usize, copies: u32, g: f32| Pick {
            card: cards[k],
            copies,
            gain: Some((g, 0.012)),
            out: if all { vec![] } else { vec![(cards[k + 5], copies)] },
            helps: if all { meta.iter().take(4 - k).filter_map(|e| e.deck().legend).collect() } else { vec![] },
        };
        v.report = Some(Report {
            name: "Sample".into(),
            picks: vec![pick(0, 3, 0.041), pick(1, 1, 0.022), pick(2, 1, 0.009)],
            notes: vec![],
            before: (!all).then(|| deck.clone()),
            after: (!all).then(|| deck.clone()),
            test: (!all).then(|| (rec(92.0), rec(107.0), 0.031)),
            decks: if all {
                meta.iter().take(4).map(|e| (e.legend.clone(), e.deck().legend.unwrap(), 6)).collect()
            } else {
                vec![]
            },
            tested: 31,
            stopped: false,
        });
    }
}
