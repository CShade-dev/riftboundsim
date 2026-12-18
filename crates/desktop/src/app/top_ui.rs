//! Re-pulling the top decks: read Riot's latest Top Decks articles (and the Piltover Archive
//! decks the deck builder reads), see what would change for each legend, and approve it (or go
//! back to the bundled pull). Nothing changes until you approve. An approved re-pull is kept in
//! `top_update.json` and loaded at start.

use super::decks_ui::{chip, clip_text, dots};
use super::*;
use rb_engine::top::{self, Community, Found, Source, TopDeck, TopPick};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(super) struct Saved {
    pub when: u64,
    pub decks: Vec<TopDeck>,
}

pub(super) fn path() -> std::path::PathBuf {
    std::env::var("RB_TOP_UPDATE_FILE").map(Into::into).unwrap_or_else(|_| library::data_dir().join("top_update.json"))
}

/// Install the saved re-pull, if there is one. Called before the library loads.
pub(super) fn load_and_install() -> Result<Option<u64>, String> {
    let Ok(t) = std::fs::read_to_string(path()) else { return Ok(None) };
    let r = serde_json::from_str::<Saved>(&t).map_err(|e| format!("couldn't be read ({e})")).and_then(|s| {
        top::install(s.decks).map(|_| s.when).map_err(|e| format!("has a deck that doesn't import ({e})"))
    });
    match r {
        Ok(when) => Ok(Some(when)),
        Err(e) => {
            let bad = path().with_extension("bad.json");
            let _ = std::fs::rename(path(), &bad);
            Err(format!("The saved top decks {e}, so the bundled ones are in use. It was moved to {}.", bad.display()))
        }
    }
}

pub(super) struct TopView {
    pub picks: Vec<TopPick>,
    /// when the articles were read, and how many community lists there were (rebuilt when either changes)
    pub built_at: u64,
    pub community_n: usize,
    pub scroll: f32,
    /// built from given lists (scenes and tests): don't rebuild from the web
    pub pinned: bool,
}

impl TopView {
    pub fn build(found: &[Found], community: &[Community], fetched: u64) -> TopView {
        TopView {
            picks: top::choose(found, community, top::entries()),
            built_at: fetched,
            community_n: community.len(),
            scroll: 0.0,
            pinned: false,
        }
    }
    pub fn changed(&self) -> usize {
        self.picks.iter().filter(|p| p.changed).count()
    }
}

/// Scenes and tests: a re-pull where a few legends get new lists.
pub(super) fn sample() -> TopView {
    let b = top::bundled();
    let deck = |name: &str| {
        b.iter().find(|e| e.legend.starts_with(name)).map(|e| rb_engine::decks::import(&e.code).unwrap().deck).unwrap()
    };
    // a newer Best-of for Jinx (its bundled list is a community one), and Azir's list with a card swapped
    let mut azir = deck("Azir");
    let less = azir.main.iter().position(|x| x.1 >= 2 && Some(x.0) != azir.champion).unwrap();
    let more = azir.main.iter().position(|x| x.1 < 3 && Some(x.0) != azir.champion).filter(|&k| k != less).unwrap();
    azir.main[less].1 -= 1;
    azir.main[more].1 += 1;
    let found = vec![
        Found {
            event: "RQ Demo City".into(),
            date: "2026-12-14".into(),
            url: "https://playriftbound.com/en-us/news/organizedplay/demo-city-top-decks/".into(),
            player: "Sample Player".into(),
            detail: "Legend rank 1 of 61 · #4 overall".into(),
            deck: deck("Jinx"),
        },
        Found {
            event: "RQ Demo City".into(),
            date: "2026-12-14".into(),
            url: "https://playriftbound.com/en-us/news/organizedplay/demo-city-top-decks/".into(),
            player: "Another Player".into(),
            detail: "Legend rank 1 of 80 · #2 overall".into(),
            deck: azir,
        },
    ];
    let community = vec![Community {
        title: "Sample Teemo".into(),
        author: String::new(),
        url: "https://piltoverarchive.com/decks/view/00000000-0000-0000-0000-000000000000".into(),
        detail: "trending on Piltover Archive".into(),
        date: "2026-12-14".into(),
        deck: deck("Teemo"),
    }];
    TopView { pinned: true, ..TopView::build(&found, &community, 1) }
}

impl App {
    pub(super) fn open_top_update(&mut self) {
        crate::topdecks::ensure();
        crate::webdecks::ensure();
        let (_, fetched, ..) = crate::topdecks::status();
        self.top_view = Some(TopView::build(&crate::topdecks::found(), &crate::topdecks::community(), fetched));
        self.screen = Screen::TopUpdate;
        self.overlay = None;
    }

    /// Rebuild when the articles or the Piltover Archive decks finish reading.
    pub(super) fn poll_top_view(&mut self, ctx: &egui::Context) {
        if self.screen != Screen::TopUpdate {
            return;
        }
        let (_, fetched, running, ..) = crate::topdecks::status();
        let web_running = crate::webdecks::status().2;
        if running || web_running {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        let cn = crate::topdecks::community().len();
        if let Some(v) = self.top_view.as_ref().filter(|v| !v.pinned) {
            if v.built_at != fetched || (v.community_n != cn && !web_running) {
                self.top_view = Some(TopView::build(&crate::topdecks::found(), &crate::topdecks::community(), fetched));
            }
        }
    }

    pub(super) fn on_top_btn(&mut self, b: Btn, now: f64) {
        match b {
            Btn::TopUpd => self.open_top_update(),
            Btn::TopBack => {
                self.screen = Screen::Decks;
                self.top_view = None;
            }
            Btn::TopRefresh => {
                crate::topdecks::refresh();
                crate::webdecks::refresh();
            }
            Btn::TopApprove => {
                let Some(v) = &self.top_view else { return };
                let n = v.changed();
                if n == 0 {
                    return;
                }
                let decks: Vec<TopDeck> = v.picks.iter().map(|p| p.entry.clone()).collect();
                let (old_m, old_t) = (rb_engine::meta::entries(), top::entries());
                if let Err(e) = top::install(decks.clone()) {
                    self.toast(format!("Couldn't install it: {e}"), OPP, now);
                    return;
                }
                let s = Saved { when: crate::replays::now_secs(), decks };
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
                self.top_updated = Some(s.when);
                self.reload_library(old_m, old_t, false, now);
                self.toast(format!("Top decks updated: {n} new list{}.", if n == 1 { "" } else { "s" }), OK, now);
                self.screen = Screen::Decks;
                self.top_view = None;
            }
            Btn::TopRevert => {
                if !top::is_updated() {
                    return;
                }
                let _ = std::fs::remove_file(path());
                let (old_m, old_t) = (rb_engine::meta::entries(), top::entries());
                top::uninstall();
                self.top_updated = None;
                self.reload_library(old_m, old_t, false, now);
                self.toast("Back to the bundled top decks.".into(), DIM, now);
                if let Some(v) = self.top_view.as_mut().filter(|v| !v.pinned) {
                    let (_, f, ..) = crate::topdecks::status();
                    *v = TopView::build(&crate::topdecks::found(), &crate::topdecks::community(), f);
                }
            }
            _ => {}
        }
    }

    pub(super) fn top_input(
        &mut self,
        ctx: &egui::Context,
        resp: &egui::Response,
        pointer: Option<Pos2>,
        fr: &Frame,
        now: f64,
    ) {
        if let (Some(pos), Some(v)) = (pointer, self.top_view.as_mut()) {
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
            self.on_top_btn(Btn::TopBack, now);
            return;
        }
        if resp.clicked() {
            if let Some(pos) = pointer {
                if let Some((_, Hit::Btn(b), _)) = fr.hits.iter().rev().find(|(r, _, _)| r.contains(pos)) {
                    self.on_top_btn(*b, now);
                }
            }
        }
    }

    /// The top decks update on a phone: the summary and actions first, then a row per legend.
    fn draw_top_update_phone(&self, p: &Painter, full: Rect, fr: &mut Frame) {
        use super::phone::{pg, PAD};
        let Some(v) = &self.top_view else { return };
        let (found_n, fetched, running, (done, of), err) = crate::topdecks::status();
        let web_running = crate::webdecks::status().2;
        let (_row, bd) = self.ph_head(p, full, Some(Btn::TopBack), "Top Decks Update", fr);
        let changed = v.changed();
        let ok = changed > 0 && !running;
        let page = self.ph_footer(p, bd, "Approve & Use It", Btn::TopApprove, accent(), ok, fr);
        let x0 = bd.left() + PAD;
        let x1 = bd.right() - PAD;
        self.ph_scroll(p, page, pg::TOP, fr, |p, mut y, fr| {
            y += 6.0;
            let now_line = match self.top_updated { Some(t) => format!("In use: a re-pull from {}", super::replay_ui::date(t)), None => "In use: the top decks bundled with the app".into() };
            y += text_wrap(p, pos2(x0, y), x1 - x0, &now_line, body(12.5), DIM, 0.0, pos2(x0, y)) + 8.0;
            let arts = crate::topdecks::articles();
            let src = if fetched == 0 && !running { "Not read yet".to_string() } else if running { format!("Reading articles · {done}/{of}") } else { format!("{found_n} Best-ofs · {} articles · {}", arts.len(), super::replay_ui::date(fetched)) };
            y += text_wrap(p, pos2(x0, y), x1 - x0, &src, body(13.0), if running { ME } else { TXT }, 0.0, pos2(x0, y)) + 4.0;
            y += text_wrap(p, pos2(x0, y), x1 - x0, &if web_running { "Reading Piltover Archive…".to_string() } else { format!("{} community lists", v.community_n) }, body(12.5), DIM, 0.0, pos2(x0, y)) + 6.0;
            if !running { let mut rep = crate::topdecks::report(); rep.extend(crate::webdecks::report().into_iter().filter(|r| r.name == crate::webdecks::PA_NAME)); y = self.source_chips(p, x0, y, x1, &rep, None, fr); }
            if let (Some(e), false) = (&err, running) { y += text_wrap(p, pos2(x0, y), x1 - x0, &format!("Last read failed: {e}"), body(12.5), OPP, 0.0, pos2(x0, y)) + 6.0; }
            let nb = v.picks.iter().filter(|x| x.changed && x.source == Source::BestOf).count();
            let stale = v.picks.iter().filter(|x| x.stale).count();
            y += text_wrap(p, pos2(x0, y), x1 - x0, &if changed == 0 { "Nothing new".to_string() } else { format!("{changed} new · {nb} best-of · {} community", changed - nb) }, bold(14.0), TXT, 0.0, pos2(x0, y)) + 4.0;
            if stale > 0 { y += text_wrap(p, pos2(x0, y), x1 - x0, &format!("{stale} kept list{} now illegal", if stale == 1 { "" } else { "s" }), body(12.5), OPP, 0.0, pos2(x0, y)) + 4.0; }
            y += 6.0;
            let busy = running || web_running;
            let mut acts: Vec<(&str, Btn, (Color32, Color32), bool)> = vec![(if busy { "Reading…" } else { "Read Again" }, Btn::TopRefresh, slate(), !busy)];
            if top::is_updated() { acts.push(("Use Bundled", Btn::TopRevert, slate(), true)); }
            y = self.ph_button_row(p, x0, x1, y, &acts, fr);
            y += text_wrap(p, pos2(x0, y), x1 - x0, "Each legend gets its newest legal Best-of, else the first legal trending Piltover Archive list, else keeps its list.", body(11.5), DIM, 0.0, pos2(x0, y)) + 12.0;
            let best = v.picks.iter().filter(|x| x.entry.best_of()).count();
            label(p, pos2(x0, y + 6.0), Align2::LEFT_CENTER, &format!("Proposed · {} legends · {best} best-of", v.picks.len()), 10.5, DIM);
            y += 20.0;
            for pk in &v.picks {
                let r = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 64.0));
                y += 70.0;
                row_box(p, r, false, false);
                let e = &pk.entry;
                let doms = rb_engine::decks::import(&e.code).map(|im| im.deck.identity()).unwrap_or_default();
                let (src, scol) = match pk.source { Source::BestOf => ("BEST-OF", GOLD), Source::Community => ("COMMUNITY", ME), Source::Kept => ("KEPT", DIM) };
                let tag = if pk.stale { Some(("NOW ILLEGAL", OPP)) } else if pk.new_cards { Some(("NEW LIST", OK)) } else if pk.changed { Some(("NEWER EVENT", OK)) } else { None };
                let mut cx = r.right() - 10.0;
                for (t, c) in tag.into_iter().chain(std::iter::once((src, scol))) { let w = p.layout_no_wrap(t.to_string(), bold(9.5), TXT).size().x + 12.0; cx -= w; chip(p, pos2(cx, r.top() + 20.0), t, c); cx -= 6.0; }
                text_rot(p, pos2(r.left() + 12.0, r.top() + 20.0), Align2::LEFT_CENTER, &clip_text(p, &e.short(), bold(14.5), cx - r.left() - 20.0), bold(14.5), TXT, 0.0);
                dots(p, pos2(r.left() + 18.0, r.top() + 44.0), &doms, 4.0);
                let head = if e.best_of() { format!("Best-of at {}{}", e.event, if e.month().is_empty() { String::new() } else { format!(" ({})", e.month()) }) } else { format!("{} · community", e.title) };
                let tx = r.left() + 18.0 + doms.len().max(1) as f32 * 12.0 + 6.0;
                text_rot(p, pos2(tx, r.top() + 44.0), Align2::LEFT_CENTER, &clip_text(p, &head, body(12.0), r.right() - tx - 10.0), body(12.0), if e.best_of() { GOLD2 } else { DIM }, 0.0);
            }
            y + 8.0
        });
    }

    pub(super) fn draw_top_update(&self, p: &Painter, full: Rect, fr: &mut Frame) {
        let Some(v) = &self.top_view else { return };
        if self.form.phone() {
            return self.draw_top_update_phone(p, full, fr);
        }
        let hov = |h: Hit| self.cur_hover == Some(h);
        use super::shell::{GUTTER, MARGIN};
        let (x0, x1) = (full.left() + MARGIN, full.right() - MARGIN);
        let now_line = match self.top_updated {
            Some(t) => format!("In use: a re-pull from {}", super::replay_ui::date(t)),
            None => "In use: the top decks bundled with the app".into(),
        };
        let (bar, _) = self.page_head(
            p,
            x0,
            x1,
            full.top(),
            Some(("Deck Library", Btn::TopBack)),
            "Top Decks Update",
            &now_line,
            fr,
        );
        let side_w = 330.0;
        let body_r = Rect::from_min_max(pos2(x0, bar.bottom()), pos2(x1, full.bottom() - MARGIN));
        let list = Rect::from_min_max(body_r.min, pos2(body_r.right() - side_w - GUTTER, body_r.bottom()));
        let side = Rect::from_min_max(pos2(list.right() + GUTTER, body_r.top()), body_r.max);
        let (found_n, fetched, running, (done, of), err) = crate::topdecks::status();
        let web_running = crate::webdecks::status().2;
        // ---- one row per legend
        panel(p, list, 14.0, LINE);
        let inner = list.shrink(14.0);
        let best = v.picks.iter().filter(|x| x.entry.best_of()).count();
        label(
            p,
            pos2(inner.left(), inner.top() + 10.0),
            Align2::LEFT_CENTER,
            &format!("Proposed · {} legends · {best} best-of, {} community", v.picks.len(), v.picks.len() - best),
            10.5,
            DIM,
        );
        let rows = Rect::from_min_max(pos2(inner.left(), inner.top() + 28.0), inner.max);
        let rp = p.with_clip_rect(rows.intersect(p.clip_rect()));
        let rh = 46.0;
        let max = (v.picks.len() as f32 * rh - rows.height()).max(0.0);
        let sc = v.scroll.min(max);
        let wide = rows.width() > 700.0;
        for (j, pk) in v.picks.iter().enumerate() {
            let r =
                Rect::from_min_size(pos2(rows.left(), rows.top() + j as f32 * rh - sc), vec2(rows.width(), rh - 4.0));
            if r.bottom() < rows.top() || r.top() > rows.bottom() {
                continue;
            }
            row_box(&rp, r, false, false);
            let e = &pk.entry;
            let doms = rb_engine::decks::import(&e.code).map(|im| im.deck.identity()).unwrap_or_default();
            let name_w = if wide { 190.0 } else { 150.0 };
            text_rot(
                &rp,
                pos2(r.left() + 14.0, r.center().y - 8.0),
                Align2::LEFT_CENTER,
                &clip_text(&rp, &e.short(), bold(14.5), name_w - 20.0),
                bold(14.5),
                TXT,
                0.0,
            );
            dots(&rp, pos2(r.left() + 20.0, r.center().y + 11.0), &doms, 4.0);
            let lx = r.left() + name_w;
            let rx = r.right() - if wide { 250.0 } else { 170.0 };
            let (head, sub) = if e.best_of() {
                (
                    format!(
                        "Best-of at {}{}",
                        e.event,
                        if e.month().is_empty() { String::new() } else { format!(" ({})", e.month()) }
                    ),
                    [e.player.as_str(), e.detail.as_str()]
                        .iter()
                        .filter(|s| !s.is_empty())
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" · "),
                )
            } else {
                (
                    e.title.clone(),
                    format!(
                        "Community list · {}{}",
                        e.event,
                        if e.detail.is_empty() { String::new() } else { format!(" · {}", e.detail) }
                    ),
                )
            };
            text_rot(
                &rp,
                pos2(lx, r.center().y - 8.0),
                Align2::LEFT_CENTER,
                &clip_text(&rp, &head, body(13.0), rx - lx - 10.0),
                body(13.0),
                if e.best_of() { GOLD2 } else { TXT },
                0.0,
            );
            text_rot(
                &rp,
                pos2(lx, r.center().y + 10.0),
                Align2::LEFT_CENTER,
                &clip_text(&rp, &sub, body(11.5), rx - lx - 10.0),
                body(11.5),
                DIM,
                0.0,
            );
            let mut cx = rx;
            let (src, scol) = match pk.source {
                Source::BestOf => ("BEST-OF", GOLD),
                Source::Community => ("COMMUNITY", ME),
                Source::Kept => ("KEPT", DIM),
            };
            cx += 6.0 + chip(&rp, pos2(cx, r.center().y), src, scol);
            if pk.stale {
                chip(&rp, pos2(cx, r.center().y), "NOW ILLEGAL", OPP);
            } else if pk.new_cards {
                chip(&rp, pos2(cx, r.center().y), "NEW LIST", OK);
            } else if pk.changed {
                chip(&rp, pos2(cx, r.center().y), "NEWER EVENT", OK);
            } else if wide && pk.source != Source::Kept {
                chip(&rp, pos2(cx, r.center().y), "SAME", DIM);
            }
        }
        fr.bscroll.push((rows, 0, max));
        // ---- summary and actions
        panel(p, side, 14.0, LINE);
        let si = side.shrink(18.0);
        let mut y = si.top();
        heading(p, pos2(si.left(), y + 10.0), "From the web", 17.0, None);
        y += 34.0;
        let arts = crate::topdecks::articles();
        let src = if fetched == 0 && !running {
            "Not read yet".to_string()
        } else if running {
            format!("Reading articles · {done}/{of}")
        } else {
            format!("{found_n} Best-ofs · {} articles · {}", arts.len(), super::replay_ui::date(fetched))
        };
        let sr = text_rot(
            p,
            pos2(si.left(), y + 8.0),
            Align2::LEFT_CENTER,
            &src,
            body(13.0),
            if running { ME } else { TXT },
            0.0,
        );
        if let Some(a) = arts.first() {
            fr.tip(sr, format!("Newest: {} ({})", a.event, a.date));
        }
        y += 22.0;
        let cn = v.community_n;
        let cr = text_rot(
            p,
            pos2(si.left(), y + 8.0),
            Align2::LEFT_CENTER,
            &if web_running { "Reading Piltover Archive…".to_string() } else { format!("{cn} community lists") },
            body(12.5),
            DIM,
            0.0,
        );
        fr.tip(cr, "Piltover Archive lists, in the site's trending order");
        y += 26.0;
        if !running {
            let mut rep = crate::topdecks::report();
            rep.extend(crate::webdecks::report().into_iter().filter(|r| r.name == crate::webdecks::PA_NAME));
            y = self.source_chips(p, si.left(), y, si.right(), &rep, None, fr);
        }
        if let (Some(e), false) = (&err, running) {
            let er =
                text_rot(p, pos2(si.left(), y + 8.0), Align2::LEFT_CENTER, "Last read failed", body(12.5), OPP, 0.0);
            fr.tip(er, e.clone());
            y += 24.0;
        }
        let changed = v.changed();
        let nb = v.picks.iter().filter(|x| x.changed && x.source == Source::BestOf).count();
        let stale = v.picks.iter().filter(|x| x.stale).count();
        y += 8.0;
        let hr = text_rot(
            p,
            pos2(si.left(), y + 9.0),
            Align2::LEFT_CENTER,
            &if changed == 0 {
                "Nothing new".to_string()
            } else {
                format!("{changed} new · {nb} best-of · {} community", changed - nb)
            },
            bold(13.5),
            TXT,
            0.0,
        );
        fr.tip(hr, "Each legend gets its newest legal Best-of, else the first legal trending Piltover Archive list, else keeps its list.");
        y += 24.0;
        if stale > 0 {
            let sr = text_rot(
                p,
                pos2(si.left(), y + 8.0),
                Align2::LEFT_CENTER,
                &format!("{stale} kept list{} now illegal", if stale == 1 { "" } else { "s" }),
                body(12.5),
                OPP,
                0.0,
            );
            fr.tip(sr, "These break a rule or use a banned card, and nothing newer was found.");
        }
        let mut by = si.bottom() - 48.0;
        let ok = changed > 0 && !running;
        let ar = Rect::from_min_size(pos2(si.left(), by), vec2(si.width(), 48.0));
        button_look(
            p,
            ar,
            "APPROVE & USE IT",
            accent(),
            Color32::from_rgb(42, 29, 5),
            hov(Hit::Btn(Btn::TopApprove)),
            ok,
            0.0,
        );
        if ok {
            fr.hits.push((ar, Hit::Btn(Btn::TopApprove), false));
        }
        by -= 46.0;
        let busy = running || web_running;
        let rr = Rect::from_min_size(pos2(si.left(), by), vec2(si.width(), 38.0));
        button_look(
            p,
            rr,
            if busy { "READING…" } else { "READ AGAIN" },
            slate(),
            TXT,
            hov(Hit::Btn(Btn::TopRefresh)),
            !busy,
            0.0,
        );
        if !busy {
            fr.hits.push((rr, Hit::Btn(Btn::TopRefresh), false));
        }
        if top::is_updated() {
            by -= 46.0;
            let vr = Rect::from_min_size(pos2(si.left(), by), vec2(si.width(), 38.0));
            button_look(p, vr, "USE BUNDLED DECKS", slate(), TXT, hov(Hit::Btn(Btn::TopRevert)), true, 0.0);
            fr.hits.push((vr, Hit::Btn(Btn::TopRevert), false));
        }
    }
}
