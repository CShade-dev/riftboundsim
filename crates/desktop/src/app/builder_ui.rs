//! Deck builder: browse and filter every card, build a list with live CR 103 checks,
//! see TCGplayer prices (via TCGCSV) and tournament decks from riftdecks.com that share
//! the cards you're adding.

use super::decks_ui::{chip, clip_text, dots};
use super::*;
use crate::{prices, webdecks};
use rb_engine::catalog::{catalog, CardData};
use rb_engine::decks::{Deck, Issue};

fn cd(i: usize) -> &'static CardData {
    catalog().get(i)
}

pub(super) const TYPES: [&str; 7] = ["All", "Units", "Spells", "Gear", "Legends", "Fields", "Runes"];
const COSTS: [&str; 9] = ["All", "0", "1", "2", "3", "4", "5", "6", "7+"];
/// Deck-list sections, for the +/- buttons.
pub(super) const Z_MAIN: u8 = 0;
pub(super) const Z_SIDE: u8 = 1;

pub(super) struct Builder {
    pub deck: Deck,
    pub name: String,
    /// library index being edited (saved in place), if it's one of your decks
    pub editing: Option<usize>,
    pub search: String,
    pub ty: u8,
    pub doms: u8,
    pub fits: bool,
    pub cost: u8,
    pub to_side: bool,
    pub results: Vec<usize>,
    results_key: String,
    pub scroll: [f32; 3],
    pub issues: Vec<Issue>,
    pub dirty: bool,
}

impl Builder {
    pub fn new(deck: Deck, name: String, editing: Option<usize>) -> Builder {
        crate::prices::ensure();
        crate::webdecks::ensure();
        let mut b = Builder {
            issues: deck.validate(),
            deck,
            name,
            editing,
            search: String::new(),
            ty: 0,
            doms: 0,
            fits: true,
            cost: 0,
            to_side: false,
            results: vec![],
            results_key: String::new(),
            scroll: [0.0; 3],
            dirty: false,
        };
        b.refilter();
        b
    }
    fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{:?}",
            self.search.to_lowercase(),
            self.ty,
            self.doms,
            self.fits,
            self.cost,
            self.deck.legend
        )
    }
    pub fn refilter(&mut self) {
        let k = self.key();
        if k == self.results_key {
            return;
        }
        self.results_key = k;
        let q = self.search.trim().to_lowercase();
        let ident = self.deck.identity();
        let mut v: Vec<usize> = catalog()
            .deckable()
            .filter(|(_, c)| {
                let ok_type = match self.ty {
                    1 => c.is_unit(),
                    2 => c.ctype == "Spell",
                    3 => c.ctype == "Gear",
                    4 => c.is_legend(),
                    5 => c.is_battlefield(),
                    6 => c.is_rune(),
                    _ => true,
                };
                if !ok_type {
                    return false;
                }
                let ds = c.doms();
                if self.doms != 0 && !ds.iter().any(|d| self.doms & (1 << dom_ix(*d)) != 0) {
                    return false;
                }
                // with a legend chosen: only cards inside its Domain Identity (legends are always shown)
                if self.fits && !ident.is_empty() && !c.is_legend() && !ds.iter().all(|d| ident.contains(d)) {
                    return false;
                }
                if self.cost > 0 {
                    let e = c.energy.unwrap_or(-1);
                    if self.cost == 8 {
                        if e < 7 {
                            return false;
                        }
                    } else if e != self.cost as i32 - 1 {
                        return false;
                    }
                }
                if q.is_empty() {
                    return true;
                }
                c.full.to_lowercase().contains(&q)
                    || c.tags.iter().any(|t| t.to_lowercase() == q)
                    || c.text.to_lowercase().contains(&q)
            })
            .map(|(i, _)| i)
            .collect();
        // names first, then rules-text matches; within each by type, cost and name
        let order = |c: &CardData| match c.ctype.as_str() {
            "Legend" => 0,
            "Unit" => 1,
            "Spell" => 2,
            "Gear" => 3,
            "Battlefield" => 4,
            _ => 5,
        };
        v.sort_by_key(|&i| {
            let c = cd(i);
            (!q.is_empty() && !c.full.to_lowercase().contains(&q), order(c), c.energy.unwrap_or(0), c.full.clone())
        });
        self.results = v;
        self.scroll[0] = 0.0;
    }
    fn changed(&mut self) {
        self.issues = self.deck.validate();
        self.dirty = true;
        self.results_key.clear();
        self.refilter();
    }
    /// Copies of a card anywhere in the list (main + champion, battlefields, runes, legend, side).
    pub fn count(&self, i: usize) -> u32 {
        let d = &self.deck;
        d.main_with_champion().iter().filter(|x| x.0 == i).map(|x| x.1).sum::<u32>()
            + d.bfs.iter().filter(|&&b| b == i).count() as u32
            + d.runes.iter().filter(|x| x.0 == i).map(|x| x.1).sum::<u32>()
            + (d.legend == Some(i)) as u32
            + d.side.iter().filter(|x| x.0 == i).map(|x| x.1).sum::<u32>()
    }
    /// Add a card where it belongs. Returns a message when it can't go in.
    pub fn add(&mut self, i: usize) -> Result<(), String> {
        let c = cd(i);
        let d = &mut self.deck;
        if c.is_legend() {
            d.legend = Some(i);
            // a champion that no longer matches goes back into the main deck
            if let Some(ch) = d.champion {
                if !champ_ok(i, ch) {
                    d.champion = None;
                    bump(&mut d.main, ch, 1);
                }
            }
            if d.champion.is_none() {
                if let Some(ch) = d.main.iter().map(|x| x.0).find(|&m| champ_ok(i, m)) {
                    bump(&mut d.main, ch, -1);
                    d.champion = Some(ch);
                }
            }
        } else if self.to_side {
            if c.is_legend() || c.is_rune() || c.is_battlefield() {
                return Err(format!("Only Main Deck cards go in the sideboard; {} can't.", c.full));
            }
            if d.side.iter().map(|x| x.1).sum::<u32>() >= 10 {
                return Err("The sideboard is full (10 cards).".into());
            }
            let have =
                d.main_with_champion().iter().chain(d.side.iter()).filter(|x| x.0 == i).map(|x| x.1).sum::<u32>();
            if have >= c.copy_limit() {
                return Err(format!("Already {have} of {} between the deck and the sideboard.", c.full));
            }
            bump(&mut d.side, i, 1);
        } else if c.is_battlefield() {
            if d.bfs.contains(&i) {
                return Err(format!("{} is already in the deck (one copy of each battlefield).", c.full));
            }
            if d.bfs.len() >= 3 {
                return Err("The deck already has 3 battlefields.".into());
            }
            d.bfs.push(i);
        } else if c.is_rune() {
            if d.rune_count() >= 12 {
                return Err("The rune deck is full (12 runes).".into());
            }
            bump(&mut d.runes, i, 1);
        } else {
            let have =
                d.main_with_champion().iter().chain(d.side.iter()).filter(|x| x.0 == i).map(|x| x.1).sum::<u32>();
            if have >= c.copy_limit() {
                return Err(if c.unique() {
                    format!("{} is Unique: one copy per deck.", c.full)
                } else {
                    format!("Already 3 copies of {}.", c.full)
                });
            }
            if d.champion.is_none() && d.legend.is_some_and(|l| champ_ok(l, i)) {
                d.champion = Some(i);
            } else {
                bump(&mut d.main, i, 1);
            }
        }
        self.changed();
        Ok(())
    }
    /// Take one copy out: from the sideboard when that's where cards are going, else from the deck.
    pub fn remove(&mut self, i: usize, zone: u8) {
        let d = &mut self.deck;
        if zone == Z_SIDE || (self.to_side && d.side.iter().any(|x| x.0 == i)) {
            bump(&mut d.side, i, -1);
        } else if d.legend == Some(i) {
            d.legend = None;
        } else if let Some(p) = d.bfs.iter().position(|&b| b == i) {
            d.bfs.remove(p);
        } else if d.runes.iter().any(|x| x.0 == i) {
            bump(&mut d.runes, i, -1);
        } else if d.main.iter().any(|x| x.0 == i) {
            bump(&mut d.main, i, -1);
        } else if d.champion == Some(i) {
            d.champion = None;
            if let Some(l) = d.legend {
                if let Some(ch) = d.main.iter().map(|x| x.0).find(|&m| champ_ok(l, m)) {
                    bump(&mut d.main, ch, -1);
                    d.champion = Some(ch);
                }
            }
        } else if d.side.iter().any(|x| x.0 == i) {
            bump(&mut d.side, i, -1);
        }
        self.changed();
    }
    /// Deck price: (total of priced cards, number of copies with no price). Sideboard excluded.
    pub fn price(&self) -> (f64, u32) {
        deck_price(&self.deck)
    }
}

pub(super) fn deck_price(d: &Deck) -> (f64, u32) {
    let mut all: Vec<(usize, u32)> = d.main_with_champion();
    all.extend(d.legend.map(|l| (l, 1)));
    all.extend(d.bfs.iter().map(|&b| (b, 1)));
    all.extend(d.runes.iter().copied());
    let (mut t, mut miss) = (0.0, 0);
    for (i, n) in all {
        match prices::price(i) {
            Some(v) => t += v * n as f64,
            None => miss += n,
        }
    }
    (t, miss)
}
fn champ_ok(legend: usize, ch: usize) -> bool {
    let tag = cd(legend).champion_tag().unwrap_or("").to_string();
    cd(ch).is_champion_unit() && !tag.is_empty() && cd(ch).tags.contains(&tag)
}
fn bump(v: &mut Vec<(usize, u32)>, i: usize, by: i32) {
    match v.iter_mut().find(|x| x.0 == i) {
        Some(x) => x.1 = (x.1 as i32 + by).max(0) as u32,
        None => {
            if by > 0 {
                v.push((i, by as u32))
            }
        }
    }
    v.retain(|x| x.1 > 0);
}
fn dom_ix(d: Dom) -> usize {
    Dom::ALL.iter().position(|x| *x == d).unwrap_or(0)
}

impl App {
    pub(super) fn open_builder(&mut self, from: Option<usize>) {
        let b = match from {
            Some(i) => {
                let d = &self.library[i];
                let own = !d.builtin;
                Builder::new(
                    d.deck.clone(),
                    if own { d.name.clone() } else { format!("{} (copy)", d.name) },
                    own.then_some(i),
                )
            }
            None => Builder::new(Deck::default(), "New deck".into(), None),
        };
        self.builder = Some(b);
        self.screen = Screen::Builder;
        self.ph.sub = 0;
        self.ph.scroll.remove(&super::phone::pg::BUILD_CARDS);
        self.ph.scroll.remove(&super::phone::pg::BUILD_DECK);
    }

    pub(super) fn builder_save(&mut self, now: f64) {
        let Some(b) = self.builder.as_mut() else { return };
        let name = if b.name.trim().is_empty() { b.deck.title() } else { b.name.trim().to_string() };
        let ld = LibDeck::new(name.clone(), b.deck.clone(), false);
        let i = match b.editing {
            Some(i) if i < self.library.len() && !self.library[i].builtin => {
                self.library[i] = ld;
                i
            }
            _ => {
                self.library.push(ld);
                self.library.len() - 1
            }
        };
        b.editing = Some(i);
        b.dirty = false;
        self.deck_sel = i;
        match library::save(&self.library) {
            Ok(()) => self.toast(format!("Saved {name}."), OK, now),
            Err(e) => self.toast(format!("Couldn't save to disk: {e}"), OPP, now),
        }
    }

    pub(super) fn on_builder_btn(&mut self, b: Btn, now: f64, ctx: &egui::Context) {
        let Some(bd) = self.builder.as_mut() else { return };
        match b {
            Btn::BType(t) => bd.ty = t,
            Btn::BDom(k) => bd.doms ^= 1 << k,
            Btn::BFits => bd.fits = !bd.fits,
            Btn::BCost(k) => bd.cost = k,
            Btn::BSide => bd.to_side = !bd.to_side,
            Btn::BAdd(i) => {
                if let Err(e) = bd.add(i) {
                    self.toast(e, WARN, now);
                }
            }
            Btn::BRem(i, z) => bd.remove(i, z),
            Btn::BInc(i, z) => {
                let s = bd.to_side;
                bd.to_side = z == Z_SIDE;
                let r = bd.add(i);
                bd.to_side = s;
                if let Err(e) = r {
                    self.toast(e, WARN, now);
                }
            }
            Btn::BClear => {
                bd.deck = Deck::default();
                bd.changed();
            }
            Btn::BSave => self.builder_save(now),
            Btn::BClose => {
                self.screen = Screen::Decks;
                self.builder = None;
            }
            Btn::BRefresh => {
                prices::refresh();
                webdecks::refresh();
                self.toast("Refreshing prices and web decks…".into(), ME, now);
            }
            Btn::BProbe => {
                webdecks::probe();
                self.toast("Testing each deck source…".into(), ME, now);
            }
            Btn::BProbeCopy => {
                if let (_, Some((t, rep))) = webdecks::probe_status() {
                    ctx.copy_text(webdecks::report_text(t, &rep));
                    self.toast("Source test copied. Paste it to share what happened.".into(), ME, now);
                }
            }
            Btn::BWebImport(k) => {
                if let Some((w, d)) = webdecks::deck(k) {
                    let name = w.title.clone();
                    self.library.push(LibDeck::new(name.clone(), d, false));
                    let _ = library::save(&self.library);
                    self.toast(format!("Added {name} to your decks."), OK, now);
                }
            }
            Btn::BWebCopy(k) => {
                if let Some((w, _)) = webdecks::deck(k) {
                    ctx.copy_text(w.url.clone());
                    self.toast("Link copied to the clipboard.".into(), ME, now);
                }
            }
            Btn::BWebLoad(k) => {
                if let Some((w, d)) = webdecks::deck(k) {
                    bd.deck = d;
                    bd.name = w.title;
                    bd.editing = None;
                    bd.changed();
                }
            }
            _ => {}
        }
        if let Some(bd) = self.builder.as_mut() {
            bd.refilter();
        }
    }

    pub(super) fn draw_builder(&self, p: &Painter, full: Rect, now: f64, fr: &mut Frame) {
        let Some(b) = &self.builder else { return };
        if self.form.phone() {
            return self.draw_builder_phone(p, full, b, now, fr);
        }
        let hov = |h: Hit| self.cur_hover == Some(h);
        // ---------------- header: the way back, title, the deck's name, its status and price, save
        use super::shell::{GUTTER, MARGIN};
        let (x0, x1) = (full.left() + MARGIN, full.right() - MARGIN);
        let title_s = if b.editing.is_some() { "Edit Deck" } else { "New Deck" };
        let (bar, tend) = self.page_head(p, x0, x1, full.top(), Some(("Deck Library", Btn::BClose)), title_s, "", fr);
        let name_r = Rect::from_min_size(
            pos2(tend + 20.0, bar.center().y - 18.0),
            vec2(300.0f32.min(full.width() * 0.22), 36.0),
        );
        field(p, name_r);
        let save = Rect::from_min_size(pos2(x1 - 140.0, bar.center().y - 20.0), vec2(140.0, 40.0));
        button_look(
            p,
            save,
            if b.dirty || b.editing.is_none() { "Save Deck" } else { "Saved" },
            accent(),
            ON_ACCENT,
            hov(Hit::Btn(Btn::BSave)),
            true,
            0.0,
        );
        fr.hits.push((save, Hit::Btn(Btn::BSave), false));
        let errs = b.issues.iter().filter(|i| i.error).count();
        let (st, stc) = if b.deck.legend.is_none() && b.deck.main_count() == 0 {
            ("EMPTY".to_string(), DIM)
        } else if errs > 0 {
            (format!("{errs} PROBLEM{}", if errs == 1 { "" } else { "S" }), OPP)
        } else if !b.deck.unscripted().is_empty() {
            ("LEGAL · NOT ALL SCRIPTED".into(), WARN)
        } else {
            ("LEGAL · PLAYABLE".into(), OK)
        };
        let (tot, miss) = b.price();
        let price_s = if prices::status().0 == 0 {
            if prices::status().3.is_some() {
                "Prices unavailable".to_string()
            } else {
                "Prices: loading…".to_string()
            }
        } else {
            format!("{}{}", prices::fmt(tot), if miss > 0 { format!(" + {miss} unpriced") } else { String::new() })
        };
        let pr = text_rot(
            p,
            pos2(save.left() - 20.0, bar.center().y - 9.0),
            Align2::RIGHT_CENTER,
            &price_s,
            bold(18.0),
            GOLD2,
            0.0,
        );
        label(
            p,
            pos2(pr.right(), bar.center().y + 13.0),
            Align2::RIGHT_CENTER,
            "TCGplayer market · base printings",
            9.5,
            DIM,
        );
        label(p, pos2(name_r.right() + 18.0, bar.center().y), Align2::LEFT_CENTER, &st, 11.0, stc);
        // ---------------- columns
        let body_r = Rect::from_min_max(pos2(x0, bar.bottom()), pos2(x1, full.bottom() - MARGIN));
        let w = body_r.width();
        let right_w = (w * 0.24).clamp(260.0, 360.0);
        let deck_w = (w * 0.27).clamp(300.0, 400.0);
        let browse = Rect::from_min_size(body_r.min, vec2(w - right_w - deck_w - GUTTER * 2.0, body_r.height()));
        let deckr = Rect::from_min_size(pos2(browse.right() + GUTTER, body_r.top()), vec2(deck_w, body_r.height()));
        let right = Rect::from_min_max(pos2(deckr.right() + GUTTER, body_r.top()), body_r.max);
        let preview = self.draw_browser(p, browse, b, fr);
        self.draw_deck_list(p, deckr, b, fr);
        self.draw_right(p, right, b, preview, fr);
        if let Some(sr) = fr.bsearch {
            fr.bedits = Some((sr, name_r));
        }
        self.draw_notices(p, full, now);
    }

    /// Card browser: search, filters and the result grid. Returns the hovered card.
    fn draw_browser(&self, p: &Painter, r: Rect, b: &Builder, fr: &mut Frame) -> Option<usize> {
        let hov = |h: Hit| self.cur_hover == Some(h);
        panel(p, r, 14.0, LINE);
        let inner = r.shrink(14.0);
        // row 1: search, main/side toggle
        let side_w = 150.0;
        let sr = Rect::from_min_size(inner.min, vec2(inner.width() - side_w - 10.0, 34.0));
        field(p, sr);
        fr.bsearch = Some(sr);
        let sb = Rect::from_min_size(pos2(inner.right() - side_w, sr.top()), vec2(side_w, 34.0));
        button_look(
            p,
            sb,
            if b.to_side { "ADDING: SIDEBOARD" } else { "ADDING: MAIN" },
            if b.to_side { selected() } else { slate() },
            if b.to_side { WARN } else { TXT },
            hov(Hit::Btn(Btn::BSide)),
            true,
            0.0,
        );
        fr.hits.push((sb, Hit::Btn(Btn::BSide), false));
        // row 2: card type
        let y1 = sr.bottom() + 8.0;
        let tw = (inner.width() - 6.0 * 6.0) / 7.0;
        for (k, t) in TYPES.iter().enumerate() {
            let br = Rect::from_min_size(pos2(inner.left() + k as f32 * (tw + 6.0), y1), vec2(tw, 30.0));
            let lab = clip_text(p, t, bold(12.0), tw - 8.0);
            button_look(
                p,
                br,
                &lab,
                if b.ty == k as u8 { selected() } else { option() },
                if b.ty == k as u8 { GOLD2 } else { TXT },
                hov(Hit::Btn(Btn::BType(k as u8))),
                true,
                0.0,
            );
            fr.hits.push((br, Hit::Btn(Btn::BType(k as u8)), false));
        }
        // row 3: domains, identity, cost
        let y2 = y1 + 38.0;
        let mut x = inner.left();
        for (k, d) in Dom::ALL.iter().enumerate() {
            let br = Rect::from_min_size(pos2(x, y2), vec2(30.0, 30.0));
            let on = b.doms & (1 << k) != 0;
            button_look(
                p,
                br,
                "",
                if on { selected() } else { option() },
                TXT,
                hov(Hit::Btn(Btn::BDom(k as u8))),
                true,
                0.0,
            );
            p.circle_filled(
                br.center(),
                if on { 8.0 } else { 6.0 },
                if on { dom_color(Some(*d)) } else { alpha(dom_color(Some(*d)), 0.55) },
            );
            if on {
                p.circle_stroke(br.center(), 10.0, Stroke::new(1.2, GOLD2));
            }
            fr.hits.push((br, Hit::Btn(Btn::BDom(k as u8)), false));
            x += 34.0;
        }
        x += 4.0;
        let fb = Rect::from_min_size(pos2(x, y2), vec2(118.0, 30.0));
        button_look(
            p,
            fb,
            if b.fits { "✓ FITS LEGEND" } else { "ANY DOMAIN" },
            if b.fits { selected() } else { slate() },
            if b.fits { GOLD2 } else { TXT },
            hov(Hit::Btn(Btn::BFits)),
            true,
            0.0,
        );
        fr.hits.push((fb, Hit::Btn(Btn::BFits), false));
        x = fb.right() + 12.0;
        // the cost filter wraps under the domains when the column is narrow
        let y2 = if (inner.right() - x - 40.0) / 9.0 < 28.0 {
            x = inner.left();
            y2 + 38.0
        } else {
            y2
        };
        let lr = text_rot(p, pos2(x, y2 + 15.0), Align2::LEFT_CENTER, "COST", bold(10.0), DIM, 0.0);
        x = lr.right() + 6.0;
        let cw = ((inner.right() - x) / 9.0 - 3.0).max(18.0);
        for (k, c) in COSTS.iter().enumerate() {
            let br = Rect::from_min_size(pos2(x, y2), vec2(cw, 30.0));
            button_look(
                p,
                br,
                &clip_text(p, c, bold(11.5), cw - 2.0),
                if b.cost == k as u8 { selected() } else { option() },
                if b.cost == k as u8 { GOLD2 } else { TXT },
                hov(Hit::Btn(Btn::BCost(k as u8))),
                true,
                0.0,
            );
            fr.hits.push((br, Hit::Btn(Btn::BCost(k as u8)), false));
            x += cw + 3.0;
        }
        let y3 = y2 + 40.0;
        let cr = text_rot(
            p,
            pos2(inner.left(), y3 + 6.0),
            Align2::LEFT_CENTER,
            &format!("{} cards", b.results.len()),
            body(12.0),
            DIM,
            0.0,
        );
        fr.tip(cr, "Click to add, right-click to remove");
        // grid
        let grid = Rect::from_min_max(pos2(inner.left(), y3 + 20.0), inner.max);
        let gp = p.with_clip_rect(grid.intersect(p.clip_rect()));
        let cw = 104.0;
        let gap = 10.0;
        let cols = (((grid.width() + gap) / (cw + gap)).floor() as usize).max(1);
        let cw = (grid.width() - gap * (cols as f32 - 1.0)) / cols as f32;
        let ch = cw * 1.4;
        let rowh = ch + 30.0;
        let total = b.results.len().div_ceil(cols) as f32 * rowh;
        let mx = (total - grid.height()).max(0.0);
        let sc = b.scroll[0].min(mx);
        let mut hovered = None;
        for (k, &i) in b.results.iter().enumerate() {
            let cr = Rect::from_min_size(
                pos2(grid.left() + (k % cols) as f32 * (cw + gap), grid.top() - sc + (k / cols) as f32 * rowh + 4.0),
                vec2(cw, ch),
            );
            if cr.bottom() < grid.top() - 30.0 || cr.top() > grid.bottom() {
                continue;
            }
            let c = cd(i);
            let h = hov(Hit::Btn(Btn::BAdd(i)));
            if h {
                hovered = Some(i);
            }
            let n = b.count(i);
            let r2 = if c.is_battlefield() { Rect::from_center_size(cr.center(), vec2(cw, cw / 1.4)) } else { cr };
            cat_face_code(
                &gp,
                r2,
                c,
                &c.key,
                CardLook {
                    glow: if h {
                        Some(GOLD2)
                    } else if n > 0 {
                        Some(alpha(ME, 0.7))
                    } else {
                        None
                    },
                    dim: catalog().cid(i).is_none() && !c.is_rune(),
                    ..Default::default()
                },
            );
            if n > 0 {
                let bc = pos2(cr.right() - 14.0, cr.top() + 14.0);
                badge(&gp, bc, &format!("x{n}"), ME);
            }
            let price = prices::price(i).map(prices::fmt).unwrap_or_else(|| "—".into());
            gp.text(
                pos2(cr.center().x, cr.bottom() + 12.0),
                Align2::CENTER_CENTER,
                price,
                bold(12.0),
                if prices::price(i).is_some_and(|v| v >= 10.0) { GOLD2 } else { DIM },
            );
            let vis = cr.intersect(grid);
            if vis.height() > 4.0 {
                fr.hits.push((vis, Hit::Btn(Btn::BAdd(i)), false));
            }
        }
        fr.bscroll.push((grid, 0, mx));
        hovered
    }

    fn draw_deck_list(&self, p: &Painter, r: Rect, b: &Builder, fr: &mut Frame) {
        let hov = |h: Hit| self.cur_hover == Some(h);
        panel(p, r, 14.0, LINE);
        let inner = r.shrink(14.0);
        let d = &b.deck;
        // legend + champion
        let fw = 70.0;
        let fh = fw * 1.4;
        let mut x = inner.left();
        for (lab, slot) in [("LEGEND", d.legend), ("CHAMPION", d.champion)] {
            let cr = Rect::from_min_size(pos2(x, inner.top()), vec2(fw, fh));
            match slot {
                Some(i) => {
                    cat_face_code(
                        p,
                        cr,
                        cd(i),
                        &cd(i).key,
                        CardLook {
                            ribbon: Some(lab),
                            glow: if hov(Hit::Btn(Btn::BRem(i, Z_MAIN))) { Some(OPP) } else { None },
                            ..Default::default()
                        },
                    );
                    fr.hits.push((cr, Hit::Btn(Btn::BRem(i, Z_MAIN)), false));
                }
                None => {
                    card_slot(p, cr);
                    text_wrap(
                        p,
                        pos2(cr.left() + 6.0, cr.center().y - 14.0),
                        fw - 12.0,
                        if lab == "LEGEND" { "Add a legend" } else { "Add a champion" },
                        body(11.0),
                        DIM,
                        0.0,
                        cr.center(),
                    );
                }
            }
            x += fw + 10.0;
        }
        // counters beside them
        let tx = x + 4.0;
        let stats = [
            ("MAIN", format!("{}/40", d.main_count()), d.main_count() >= 40),
            ("RUNES", format!("{}/12", d.rune_count()), d.rune_count() == 12),
            ("BFS", format!("{}/3", d.bfs.len()), d.bfs.len() == 3),
            ("SIDE", format!("{}", d.side.iter().map(|x| x.1).sum::<u32>()), true),
        ];
        let sw = ((inner.right() - tx) / 2.0 - 4.0).max(40.0);
        for (k, (lab, val, good)) in stats.iter().enumerate() {
            let sr = Rect::from_min_size(
                pos2(tx + (k % 2) as f32 * (sw + 8.0), inner.top() + (k / 2) as f32 * 50.0),
                vec2(sw, 44.0),
            );
            tile(p, sr);
            label(p, sr.center_top() + vec2(0.0, 12.0), Align2::CENTER_CENTER, lab, 9.0, DIM);
            text_rot(
                p,
                sr.center_top() + vec2(0.0, 30.0),
                Align2::CENTER_CENTER,
                val,
                bold(15.0),
                if *good { TXT } else { OPP },
                0.0,
            );
        }
        dots(p, pos2(inner.left() + 6.0, inner.top() + fh + 14.0), &d.identity(), 5.0);
        let mut y = inner.top() + fh + 26.0;
        // problems
        for is in b.issues.iter().filter(|i| i.error).take(2) {
            y += 2.0
                + text_wrap(
                    p,
                    pos2(inner.left(), y),
                    inner.width(),
                    &format!("• {}", is.msg),
                    body(11.5),
                    mix(OPP, TXT, 0.3),
                    0.0,
                    r.center(),
                );
        }
        let more = b.issues.iter().filter(|i| i.error).count().saturating_sub(2);
        if more > 0 {
            y += 2.0
                + text_wrap(
                    p,
                    pos2(inner.left(), y),
                    inner.width(),
                    &format!("+{more} more"),
                    body(11.5),
                    DIM,
                    0.0,
                    r.center(),
                );
        }
        y += 6.0;
        // rows
        let list = Rect::from_min_max(pos2(inner.left(), y), pos2(inner.right(), inner.bottom() - 40.0));
        let lp = p.with_clip_rect(list.intersect(p.clip_rect()));
        let mut main = d.main_with_champion();
        main.sort_by_key(|&(i, _)| {
            let c = cd(i);
            (
                match c.ctype.as_str() {
                    "Unit" => 0,
                    "Spell" => 1,
                    _ => 2,
                },
                c.energy.unwrap_or(0),
                c.full.clone(),
            )
        });
        let bfs: Vec<(usize, u32)> = d.bfs.iter().map(|&b| (b, 1)).collect();
        let secs: [(&str, Vec<(usize, u32)>, u8); 4] = [
            ("Main deck", main, Z_MAIN),
            ("Battlefields", bfs, Z_MAIN),
            ("Runes", d.runes.clone(), Z_MAIN),
            ("Sideboard", d.side.clone(), Z_SIDE),
        ];
        let rh = 26.0;
        let total: f32 = secs.iter().filter(|s| !s.1.is_empty()).map(|s| 28.0 + s.1.len() as f32 * rh).sum();
        let mx = (total - list.height()).max(0.0);
        let sc = b.scroll[1].min(mx);
        let mut ry = list.top() - sc;
        for (name, v, z) in &secs {
            if v.is_empty() {
                continue;
            }
            let n: u32 = v.iter().map(|x| x.1).sum();
            let pr: f64 =
                v.iter().filter_map(|(i, c)| prices::price(*i).map(|x| x * *c as f64)).fold(0.0, |a, b| a + b);
            text_rot(
                &lp,
                pos2(list.left(), ry + 12.0),
                Align2::LEFT_CENTER,
                &format!("{name} · {n}"),
                bold(12.5),
                GOLD2,
                0.0,
            );
            if prices::status().0 > 0 {
                text_rot(
                    &lp,
                    pos2(list.right(), ry + 12.0),
                    Align2::RIGHT_CENTER,
                    &prices::fmt(pr),
                    bold(12.0),
                    DIM,
                    0.0,
                );
            }
            lp.line_segment(
                [pos2(list.left(), ry + 24.0), pos2(list.right(), ry + 24.0)],
                Stroke::new(1.0, alpha(GOLD, 0.3)),
            );
            ry += 28.0;
            for &(i, cnt) in v {
                let row = Rect::from_min_size(pos2(list.left(), ry), vec2(list.width(), rh - 2.0));
                ry += rh;
                if row.bottom() < list.top() || row.top() > list.bottom() {
                    continue;
                }
                let c = cd(i);
                let h = hov(Hit::Cat(i));
                if h {
                    lp.rect_filled(row, 2.0, Color32::from_rgb(30, 32, 38));
                }
                let champ = d.champion == Some(i) && *name == "Main deck";
                text_rot(
                    &lp,
                    pos2(row.left() + 4.0, row.center().y),
                    Align2::LEFT_CENTER,
                    &format!("{cnt}"),
                    bold(13.0),
                    TXT,
                    0.0,
                );
                let col = c.doms().first().copied().map(|x| dom_color(Some(x))).unwrap_or(DIM);
                lp.circle_filled(pos2(row.left() + 28.0, row.center().y), 9.0, alpha(col, 0.85));
                if let Some(e) = c.energy {
                    lp.text(
                        pos2(row.left() + 28.0, row.center().y),
                        Align2::CENTER_CENTER,
                        e.to_string(),
                        bold(11.0),
                        BG0,
                    );
                }
                let btn_w = 22.0;
                let nm_w = row.width() - 44.0 - 60.0 - btn_w * 2.0 - 8.0;
                let nm = clip_text(&lp, &format!("{}{}", c.full, if champ { " ★" } else { "" }), body(12.5), nm_w);
                text_rot(
                    &lp,
                    pos2(row.left() + 44.0, row.center().y),
                    Align2::LEFT_CENTER,
                    &nm,
                    body(12.5),
                    if champ { GOLD2 } else { TXT },
                    0.0,
                );
                let pv = prices::price(i).map(|x| prices::fmt(x * cnt as f64)).unwrap_or_else(|| "—".into());
                text_rot(
                    &lp,
                    pos2(row.right() - btn_w * 2.0 - 12.0, row.center().y),
                    Align2::RIGHT_CENTER,
                    &pv,
                    body(12.0),
                    DIM,
                    0.0,
                );
                let minus =
                    Rect::from_min_size(pos2(row.right() - btn_w * 2.0 - 4.0, row.top() + 1.0), vec2(btn_w, rh - 4.0));
                let plus = Rect::from_min_size(pos2(row.right() - btn_w, row.top() + 1.0), vec2(btn_w, rh - 4.0));
                button_look(&lp, minus, "−", slate(), TXT, hov(Hit::Btn(Btn::BRem(i, *z))), true, 0.0);
                button_look(&lp, plus, "+", slate(), TXT, hov(Hit::Btn(Btn::BInc(i, *z))), true, 0.0);
                let vis = row.intersect(list);
                if vis.height() > 3.0 {
                    fr.hits.push((vis, Hit::Cat(i), false));
                    fr.hits.push((minus.intersect(list), Hit::Btn(Btn::BRem(i, *z)), false));
                    fr.hits.push((plus.intersect(list), Hit::Btn(Btn::BInc(i, *z)), false));
                }
            }
        }
        if total == 0.0 {
            text_wrap(p, pos2(list.left(), list.top() + 10.0), list.width(), "Pick a legend first (Legends filter), then click cards on the left to add them. The builder places each card in the right zone and checks the construction rules as you go.", body(12.5), DIM, 0.0, list.center());
        }
        fr.bscroll.push((list, 1, mx));
        let clear = Rect::from_min_size(pos2(inner.left(), inner.bottom() - 32.0), vec2(110.0, 32.0));
        button_look(p, clear, "CLEAR ALL", slate(), TXT, hov(Hit::Btn(Btn::BClear)), true, 0.0);
        fr.hits.push((clear, Hit::Btn(Btn::BClear), false));
    }

    fn draw_right(&self, p: &Painter, r: Rect, b: &Builder, browsing: Option<usize>, fr: &mut Frame) {
        let hov = |h: Hit| self.cur_hover == Some(h);
        panel(p, r, 14.0, LINE);
        let inner = r.shrink(14.0);
        // preview of the hovered card
        let show = browsing
            .or(match self.cur_hover {
                Some(Hit::Cat(i)) | Some(Hit::Btn(Btn::BRem(i, _))) | Some(Hit::Btn(Btn::BInc(i, _))) => Some(i),
                _ => None,
            })
            .or(b.deck.champion)
            .or(b.deck.legend);
        let mut y = inner.top();
        if let Some(i) = show {
            let used = card_reader_cat(
                p,
                Rect::from_min_size(inner.min, vec2(inner.width(), (inner.height() * 0.5).clamp(240.0, 420.0))),
                i,
                None,
                catalog().cid(i),
                None,
            );
            y = inner.top() + used + 8.0;
            let pr = prices::price(i).map(prices::fmt).unwrap_or_else(|| "—".into());
            text_rot(p, pos2(inner.left(), y + 9.0), Align2::LEFT_CENTER, &pr, bold(16.0), GOLD2, 0.0);
            let (with, n, avg) = webdecks::usage(i);
            if n > 0 {
                text_rot(
                    p,
                    pos2(inner.right(), y + 9.0),
                    Align2::RIGHT_CENTER,
                    &format!("{with}/{n} decks · {avg:.1}×"),
                    body(12.0),
                    DIM,
                    0.0,
                );
            }
            y += 28.0;
        }
        // decks like this
        p.line_segment([pos2(inner.left(), y), pos2(inner.right(), y)], Stroke::new(1.0, alpha(GOLD, 0.35)));
        y += 8.0;
        let hr = heading(p, pos2(inner.left(), y + 10.0), "Decks Like This", 16.0, None);
        // the buttons share the heading's row when there's room, else go on the next one
        if hr.right() + 12.0 > inner.right() - 84.0 - 6.0 - 76.0 {
            y += 26.0;
        }
        let rb = Rect::from_min_size(pos2(inner.right() - 84.0, y), vec2(84.0, 24.0));
        button_look(p, rb, "REFRESH", slate(), TXT, hov(Hit::Btn(Btn::BRefresh)), true, 0.0);
        fr.hits.push((rb, Hit::Btn(Btn::BRefresh), false));
        let (probing, probe) = webdecks::probe_status();
        let tb = Rect::from_min_size(pos2(rb.left() - 6.0 - 76.0, y), vec2(76.0, 24.0));
        button_look(
            p,
            tb,
            if probing { "TESTING" } else { "TEST" },
            slate(),
            TXT,
            hov(Hit::Btn(Btn::BProbe)),
            !probing,
            0.0,
        );
        if !probing {
            fr.hits.push((tb, Hit::Btn(Btn::BProbe), false));
            fr.tip(tb, "Check each deck site: one list page and one deck page");
        }
        fr.tip(rb, "Read the deck sites and prices again");
        y += 30.0;
        let (n, when, running, (done, of), err) = webdecks::status();
        let src = webdecks::reading();
        let (line, col) = if running {
            (
                if of > 0 {
                    format!("Reading {src} · {done}/{of}")
                } else {
                    format!("Contacting {}…", if src.is_empty() { "deck sites" } else { src.as_str() })
                },
                ME,
            )
        } else if err.is_some() {
            (if n > 0 { format!("Offline · {n} saved decks") } else { "Couldn't reach the deck sites".into() }, WARN)
        } else if n == 0 {
            ("No web decks yet".into(), DIM)
        } else {
            (format!("{n} decks · {}", crate::net::ago(when)), DIM)
        };
        let lr = text_rot(p, pos2(inner.left(), y + 8.0), Align2::LEFT_CENTER, &line, body(12.0), col, 0.0);
        if let Some(e) = &err {
            fr.tip(lr, e.clone());
        }
        y += 22.0;
        // each source as a chip: the source test's results when there are some, else the last read's
        let (rep, tested) = match &probe {
            Some((t, rp)) => (rp.clone(), Some(*t)),
            None => (webdecks::report(), None),
        };
        if probing {
            text_rot(p, pos2(inner.left(), y + 9.0), Align2::LEFT_CENTER, "Testing sources…", body(12.0), ME, 0.0);
            y += 24.0;
        } else if !rep.is_empty() && !running {
            y = self.source_chips(p, inner.left(), y, inner.right(), &rep, tested.map(|_| Btn::BProbeCopy), fr) - 28.0;
            y += 28.0;
        }
        let (pn, pwhen, prun, perr) = prices::status();
        let pline = if prun {
            "Updating prices…".to_string()
        } else if perr.is_some() {
            "Prices offline".into()
        } else if pn > 0 {
            format!("Prices · {}", crate::net::ago(pwhen))
        } else {
            "No prices yet".into()
        };
        let pr = text_rot(p, pos2(inner.left(), y + 8.0), Align2::LEFT_CENTER, &pline, body(11.5), DIM, 0.0);
        if let Some(e) = perr {
            fr.tip(pr, e);
        }
        y += 24.0;
        let list = Rect::from_min_max(pos2(inner.left(), y), inner.max);
        let lp = p.with_clip_rect(list.intersect(p.clip_rect()));
        let sims = webdecks::similar(&b.deck, 25);
        if sims.is_empty() && n > 0 {
            text_wrap(
                p,
                pos2(list.left(), list.top()),
                list.width(),
                if b.deck.legend.is_none() && b.deck.main_count() == 0 {
                    "Add cards to see similar decks"
                } else {
                    "No similar decks yet"
                },
                body(12.0),
                DIM,
                0.0,
                r.center(),
            );
        }
        let rh = 92.0;
        let mx = (sims.len() as f32 * rh - list.height()).max(0.0);
        let sc = b.scroll[2].min(mx);
        for (k, s) in sims.iter().enumerate() {
            let row =
                Rect::from_min_size(pos2(list.left(), list.top() - sc + k as f32 * rh), vec2(list.width(), rh - 6.0));
            if row.bottom() < list.top() || row.top() > list.bottom() {
                continue;
            }
            let Some((w, d)) = webdecks::deck(s.idx) else { continue };
            row_box(&lp, row, false, s.same_legend);
            let mut tx = row.left() + 10.0;
            if !w.place.is_empty() {
                tx += 6.0 + chip(&lp, pos2(tx, row.top() + 15.0), &w.place, GOLD);
            }
            text_rot(
                &lp,
                pos2(tx, row.top() + 15.0),
                Align2::LEFT_CENTER,
                &clip_text(&lp, &w.title, bold(12.5), row.right() - tx - 10.0),
                bold(12.5),
                TXT,
                0.0,
            );
            dots(&lp, pos2(row.left() + 16.0, row.top() + 36.0), &d.identity(), 4.0);
            let (tp, _) = deck_price(&d);
            let info = format!("shares {}/{} cards · {}", s.shared, s.of, prices::fmt(tp));
            text_rot(
                &lp,
                pos2(row.left() + 40.0, row.top() + 36.0),
                Align2::LEFT_CENTER,
                &clip_text(&lp, &info, body(11.5), row.width() - 50.0),
                body(11.5),
                DIM,
                0.0,
            );
            let bw = (row.width() - 20.0 - 12.0) / 3.0;
            for (j, (lab, bt)) in
                [("LOAD", Btn::BWebLoad(s.idx)), ("SAVE COPY", Btn::BWebImport(s.idx)), ("LINK", Btn::BWebCopy(s.idx))]
                    .into_iter()
                    .enumerate()
            {
                let br = Rect::from_min_size(
                    pos2(row.left() + 10.0 + j as f32 * (bw + 6.0), row.bottom() - 34.0),
                    vec2(bw, 26.0),
                );
                button_look(&lp, br, lab, slate(), TXT, hov(Hit::Btn(bt)), true, 0.0);
                let vis = br.intersect(list);
                if vis.height() > 4.0 {
                    fr.hits.push((vis, Hit::Btn(bt), false));
                }
            }
        }
        fr.bscroll.push((list, 2, mx));
    }
}

// ---------------------------------------------------------------------- the builder on a phone
impl App {
    /// The builder on a phone: three tabs (the cards to add, the deck, decks like it) under a header
    /// with Save. Tap a card to add it, hold it to read it, tap its minus to take one out.
    /// The builder's deck bar on a phone: a ring filling toward 40 cards, the energy curve, and a
    /// button over to the deck.
    fn deck_bar(&self, p: &Painter, r: Rect, b: &Builder, fr: &mut Frame) {
        use std::f32::consts::{PI, TAU};
        grad_rr(p, r, 0.0, 0.0, Color32::from_rgb(34, 36, 42), Color32::from_rgb(14, 16, 20));
        p.line_segment([r.left_top(), r.right_top()], Stroke::new(1.5, alpha(GOLD, 0.55)));
        let d = &b.deck;
        let n = d.main_count();
        let c = pos2(r.left() + 36.0, r.center().y);
        p.circle_filled(c, 23.0, Color32::from_rgb(9, 10, 12));
        let full_c = if n >= 40 { OK } else { GOLD2 };
        p.circle_stroke(c, 20.5, Stroke::new(3.0, Color32::from_rgb(45, 48, 56)));
        let t = (n as f32 / 40.0).min(1.0);
        if t > 0.0 {
            p.add(egui::Shape::line(
                (0..=40)
                    .map(|k| {
                        let a = -PI / 2.0 + TAU * t * k as f32 / 40.0;
                        c + vec2(a.cos(), a.sin()) * 20.5
                    })
                    .collect(),
                Stroke::new(3.0, full_c),
            ));
        }
        medallion(p, c, 16.0, false);
        text_rot(
            p,
            c + vec2(0.0, -2.0),
            Align2::CENTER_CENTER,
            &n.to_string(),
            figure(15.0),
            if n >= 40 { OK } else { TXT },
            0.0,
        );
        text_rot(p, c + vec2(0.0, 10.0), Align2::CENTER_CENTER, "/40", body(8.5), DIM, 0.0);
        // the curve: cards by energy, 0 to 7+
        let mut curve = [0u32; 8];
        for (i, k) in d.main_with_champion() {
            let c = cd(i);
            if c.is_rune() || c.is_battlefield() {
                continue;
            }
            curve[(c.energy.unwrap_or(0).max(0) as usize).min(7)] += k;
        }
        let peak = (*curve.iter().max().unwrap_or(&1)).max(4) as f32;
        let cx0 = c.x + 34.0;
        // (upright, keep clear of the Play medallion rising out of the tab bar below)
        let room = if self.form == super::phone::Form::Tall { r.center().x - 34.0 - cx0 } else { 8.0 * 17.0 };
        let gx = 3.0;
        let bw = (room / 8.0 - gx).clamp(7.0, 13.0);
        let base_y = r.bottom() - 15.0;
        let max_h = r.height() - 26.0;
        for (k, v) in curve.iter().enumerate() {
            let x = cx0 + k as f32 * (bw + gx);
            let h = (*v as f32 / peak * max_h).max(if *v > 0 { 3.0 } else { 1.5 });
            let br = Rect::from_min_max(pos2(x, base_y - h), pos2(x + bw, base_y));
            grad_rr(
                p,
                br,
                2.0,
                0.0,
                if *v > 0 { GOLD2 } else { alpha(GOLD_DK, 0.6) },
                if *v > 0 { GOLD } else { alpha(GOLD_DK, 0.6) },
            );
            p.text(
                pos2(x + bw / 2.0, base_y + 7.0),
                Align2::CENTER_CENTER,
                if k == 7 { "7+".to_string() } else { k.to_string() },
                body(8.5),
                DIM,
            );
        }
        let bx = cx0 + 8.0 * (bw + gx) + 6.0;
        let btn = Rect::from_min_max(
            pos2(bx.max(r.right() - 130.0), r.top() + 11.0),
            pos2(r.right() - 12.0, r.bottom() - 11.0),
        );
        if btn.width() > 60.0 {
            button_look(p, btn, "Deck ›", slate(), TXT, self.cur_hover == Some(Hit::Btn(Btn::PhSub(1))), true, 0.0);
            fr.hits.push((btn, Hit::Btn(Btn::PhSub(1)), false));
        }
    }

    fn draw_builder_phone(&self, p: &Painter, full: Rect, b: &Builder, now: f64, fr: &mut Frame) {
        use super::phone::{pg, PAD};
        let hov = |h: Hit| self.cur_hover == Some(h);
        let title_s = if b.editing.is_some() { "Edit Deck" } else { "New Deck" };
        let (row, bd) = self.ph_head(p, full, Some(Btn::BClose), title_s, fr);
        self.ph_action(
            p,
            row,
            row.right() - PAD,
            if b.dirty || b.editing.is_none() { "Save" } else { "Saved" },
            Btn::BSave,
            accent(),
            fr,
        );
        let x0 = bd.left() + PAD;
        let x1 = bd.right() - PAD;
        // the tabs
        let n_main = b.deck.main_count();
        let sims = webdecks::similar(&b.deck, 25);
        let tabs = [("Cards".to_string(), 0u8), (format!("Deck · {n_main}"), 1), ("Similar".to_string(), 2)];
        let tw = (x1 - x0 - 12.0) / 3.0;
        for (j, (lab, k)) in tabs.iter().enumerate() {
            let r = Rect::from_min_size(pos2(x0 + j as f32 * (tw + 6.0), bd.top() + 8.0), vec2(tw, 34.0));
            button_look(
                p,
                r,
                lab,
                if self.ph.sub == *k { selected() } else { option() },
                if self.ph.sub == *k { GOLD2 } else { TXT },
                hov(Hit::Btn(Btn::PhSub(*k))),
                true,
                0.0,
            );
            fr.hits.push((r, Hit::Btn(Btn::PhSub(*k)), false));
        }
        let top = bd.top() + 50.0;
        let mut name_r = Rect::NOTHING;
        let mut search_r = Rect::NOTHING;
        match self.ph.sub {
            0 => {
                // search and where cards go, pinned; filters scroll away with the cards
                let side_w = 104.0;
                search_r = Rect::from_min_size(pos2(x0, top), vec2(x1 - x0 - side_w - 8.0, 38.0));
                field(p, search_r);
                let sb = Rect::from_min_size(pos2(x1 - side_w, top), vec2(side_w, 38.0));
                button_look(
                    p,
                    sb,
                    if b.to_side { "To Side" } else { "To Main" },
                    if b.to_side { selected() } else { slate() },
                    if b.to_side { WARN } else { TXT },
                    hov(Hit::Btn(Btn::BSide)),
                    true,
                    0.0,
                );
                fr.hits.push((sb, Hit::Btn(Btn::BSide), false));
                fr.tip(sb, "Where a tapped card goes: the main deck or the sideboard");
                // the deck bar along the foot, as in a card game's builder: the count, the curve, the deck
                let dbar = Rect::from_min_max(pos2(bd.left(), bd.bottom() - 60.0), bd.max);
                self.deck_bar(p, dbar, b, fr);
                let body_r = Rect::from_min_max(pos2(bd.left(), top + 46.0), pos2(bd.right(), dbar.top()));
                let wide = self.form == super::phone::Form::Wide;
                self.ph_scroll(p, body_r, pg::BUILD_CARDS, fr, |p, mut y, fr| {
                    y += 2.0;
                    // card type: one row sideways, two upright
                    let per = if wide { 7 } else { 4 };
                    let w = (x1 - x0 - 6.0 * (per as f32 - 1.0)) / per as f32;
                    for (k, t) in TYPES.iter().enumerate() {
                        let br = Rect::from_min_size(
                            pos2(x0 + (k % per) as f32 * (w + 6.0), y + (k / per) as f32 * 40.0),
                            vec2(w, 34.0),
                        );
                        button_look(
                            p,
                            br,
                            t,
                            if b.ty == k as u8 { selected() } else { option() },
                            if b.ty == k as u8 { GOLD2 } else { TXT },
                            hov(Hit::Btn(Btn::BType(k as u8))),
                            true,
                            0.0,
                        );
                        fr.hits.push((br, Hit::Btn(Btn::BType(k as u8)), false));
                    }
                    y += TYPES.len().div_ceil(per) as f32 * 40.0;
                    // domains and the legend filter
                    let dw = ((x1 - x0 - 128.0 - 6.0 * 6.0) / 6.0).min(46.0);
                    let mut x = x0;
                    for (k, d) in Dom::ALL.iter().enumerate() {
                        let br = Rect::from_min_size(pos2(x, y), vec2(dw, 36.0));
                        let on = b.doms & (1 << k) != 0;
                        button_look(
                            p,
                            br,
                            "",
                            if on { selected() } else { option() },
                            TXT,
                            hov(Hit::Btn(Btn::BDom(k as u8))),
                            true,
                            0.0,
                        );
                        p.circle_filled(
                            br.center(),
                            if on { 9.0 } else { 7.0 },
                            if on { dom_color(Some(*d)) } else { alpha(dom_color(Some(*d)), 0.55) },
                        );
                        if on {
                            p.circle_stroke(br.center(), 11.0, Stroke::new(1.2, GOLD2));
                        }
                        fr.hits.push((br, Hit::Btn(Btn::BDom(k as u8)), false));
                        x += dw + 6.0;
                    }
                    let fb = Rect::from_min_max(pos2(x, y), pos2(x1, y + 36.0));
                    button_look(
                        p,
                        fb,
                        if b.fits { "Fits Legend" } else { "Any Domain" },
                        if b.fits { selected() } else { slate() },
                        if b.fits { GOLD2 } else { TXT },
                        hov(Hit::Btn(Btn::BFits)),
                        true,
                        0.0,
                    );
                    fr.hits.push((fb, Hit::Btn(Btn::BFits), false));
                    y += 42.0;
                    // cost
                    let cw = (x1 - x0 - 4.0 * 8.0) / 9.0;
                    for (k, c) in COSTS.iter().enumerate() {
                        let br = Rect::from_min_size(pos2(x0 + k as f32 * (cw + 4.0), y), vec2(cw, 34.0));
                        button_look(
                            p,
                            br,
                            c,
                            if b.cost == k as u8 { selected() } else { option() },
                            if b.cost == k as u8 { GOLD2 } else { TXT },
                            hov(Hit::Btn(Btn::BCost(k as u8))),
                            true,
                            0.0,
                        );
                        fr.hits.push((br, Hit::Btn(Btn::BCost(k as u8)), false));
                    }
                    y += 42.0;
                    text_rot(
                        p,
                        pos2(x0, y + 8.0),
                        Align2::LEFT_CENTER,
                        &format!("{} cards · tap to add, hold to read", b.results.len()),
                        body(12.0),
                        DIM,
                        0.0,
                    );
                    y += 22.0;
                    // the cards
                    let cols = if wide { 5 } else { 3 };
                    let gap = 10.0;
                    let cw = (x1 - x0 - gap * (cols as f32 - 1.0)) / cols as f32;
                    let ch = cw * 1.4;
                    let rowh = ch + 26.0;
                    let clip = p.clip_rect();
                    for (k, &i) in b.results.iter().enumerate() {
                        let cr = Rect::from_min_size(
                            pos2(x0 + (k % cols) as f32 * (cw + gap), y + (k / cols) as f32 * rowh),
                            vec2(cw, ch),
                        );
                        if cr.bottom() < clip.top() - 30.0 || cr.top() > clip.bottom() + 30.0 {
                            continue;
                        }
                        let c = cd(i);
                        let n = b.count(i);
                        let r2 = if c.is_battlefield() {
                            Rect::from_center_size(cr.center(), vec2(cw, cw / 1.4))
                        } else {
                            cr
                        };
                        cat_face_code(
                            p,
                            r2,
                            c,
                            &c.key,
                            CardLook {
                                glow: if hov(Hit::Btn(Btn::BAdd(i))) {
                                    Some(GOLD2)
                                } else if n > 0 {
                                    Some(alpha(ME, 0.7))
                                } else {
                                    None
                                },
                                dim: catalog().cid(i).is_none() && !c.is_rune(),
                                ..Default::default()
                            },
                        );
                        fr.hits.push((cr, Hit::Btn(Btn::BAdd(i)), false));
                        if n > 0 {
                            badge(p, pos2(cr.right() - 14.0, cr.top() + 14.0), &format!("x{n}"), ME);
                            // take one out
                            let z = if b.to_side { Z_SIDE } else { Z_MAIN };
                            let mr =
                                Rect::from_center_size(pos2(cr.left() + 16.0, cr.bottom() - 16.0), vec2(30.0, 30.0));
                            p.circle_filled(
                                mr.center(),
                                12.0,
                                if hov(Hit::Btn(Btn::BRem(i, z))) { OPP } else { alpha(BG0, 0.9) },
                            );
                            p.circle_stroke(mr.center(), 12.0, Stroke::new(1.2, OPP));
                            p.text(mr.center(), Align2::CENTER_CENTER, "−", bold(16.0), TXT);
                            fr.hits.push((mr, Hit::Btn(Btn::BRem(i, z)), false));
                        }
                        let price = prices::price(i).map(prices::fmt).unwrap_or_else(|| "—".into());
                        p.text(
                            pos2(cr.center().x, cr.bottom() + 11.0),
                            Align2::CENTER_CENTER,
                            price,
                            bold(11.5),
                            if prices::price(i).is_some_and(|v| v >= 10.0) { GOLD2 } else { DIM },
                        );
                    }
                    y + b.results.len().div_ceil(cols) as f32 * rowh + 10.0
                });
            }
            1 => {
                // the name, pinned; the list scrolls
                name_r = Rect::from_min_size(pos2(x0, top), vec2(x1 - x0, 38.0));
                field(p, name_r);
                let body_r = Rect::from_min_max(pos2(bd.left(), top + 46.0), bd.max);
                let d = &b.deck;
                self.ph_scroll(p, body_r, pg::BUILD_DECK, fr, |p, mut y, fr| {
                    let errs = b.issues.iter().filter(|i| i.error).count();
                    let (st, stc) = if d.legend.is_none() && d.main_count() == 0 { ("Empty".to_string(), DIM) } else if errs > 0 { (format!("{errs} problem{}", if errs == 1 { "" } else { "s" }), OPP) } else if !d.unscripted().is_empty() { ("Legal · not all scripted".into(), WARN) } else { ("Legal · playable".into(), OK) };
                    let (tot, miss) = b.price();
                    text_rot(p, pos2(x0, y + 12.0), Align2::LEFT_CENTER, &st, bold(13.0), stc, 0.0);
                    if prices::status().0 > 0 { text_rot(p, pos2(x1, y + 12.0), Align2::RIGHT_CENTER, &format!("{}{}", prices::fmt(tot), if miss > 0 { format!(" + {miss} unpriced") } else { String::new() }), bold(14.0), GOLD2, 0.0); }
                    y += 28.0;
                    let fw = 76.0; let fh = fw * 1.4;
                    let mut x = x0;
                    for (lab, slot) in [("LEGEND", d.legend), ("CHAMPION", d.champion)] {
                        let cr = Rect::from_min_size(pos2(x, y), vec2(fw, fh));
                        match slot {
                            Some(i) => { cat_face_code(p, cr, cd(i), &cd(i).key, CardLook { ribbon: Some(lab), ..Default::default() }); fr.hits.push((cr, Hit::Cat(i), false)); }
                            None => { card_slot(p, cr); text_wrap(p, pos2(cr.left() + 6.0, cr.center().y - 14.0), fw - 12.0, if lab == "LEGEND" { "Add a legend" } else { "Add a champion" }, body(11.0), DIM, 0.0, cr.center()); }
                        }
                        x += fw + 10.0;
                    }
                    let tx = x + 2.0; let sw = (x1 - tx - 6.0) / 2.0;
                    let stats = [("Main", format!("{}/40", d.main_count()), d.main_count() >= 40), ("Runes", format!("{}/12", d.rune_count()), d.rune_count() == 12), ("Fields", format!("{}/3", d.bfs.len()), d.bfs.len() == 3), ("Side", format!("{}", d.side.iter().map(|x| x.1).sum::<u32>()), true)];
                    for (k, (lab, val, good)) in stats.iter().enumerate() {
                        let sr = Rect::from_min_size(pos2(tx + (k % 2) as f32 * (sw + 6.0), y + (k / 2) as f32 * 50.0), vec2(sw, 44.0));
                        tile(p, sr);
                        label(p, sr.center_top() + vec2(0.0, 12.0), Align2::CENTER_CENTER, lab, 9.0, DIM);
                        text_rot(p, sr.center_top() + vec2(0.0, 30.0), Align2::CENTER_CENTER, val, bold(15.0), if *good { TXT } else { OPP }, 0.0);
                    }
                    y += fh + 8.0;
                    dots(p, pos2(x0 + 6.0, y + 6.0), &d.identity(), 5.0);
                    y += 18.0;
                    for is in b.issues.iter().filter(|i| i.error).take(4) { y += 3.0 + text_wrap(p, pos2(x0, y), x1 - x0, &format!("• {}", is.msg), body(12.5), mix(OPP, TXT, 0.3), 0.0, pos2(x0, y)); }
                    y += 8.0;
                    if d.legend.is_none() && d.main_count() == 0 {
                        y += text_wrap(p, pos2(x0, y), x1 - x0, "Pick a legend first (Cards tab, Legends), then tap cards to add them. Each card goes to the right zone and the construction rules are checked as you go.", body(13.0), DIM, 0.0, pos2(x0, y)) + 10.0;
                    }
                    let mut main = d.main_with_champion();
                    main.sort_by_key(|&(i, _)| { let c = cd(i); (match c.ctype.as_str() { "Unit" => 0, "Spell" => 1, _ => 2 }, c.energy.unwrap_or(0), c.full.clone()) });
                    let bfs: Vec<(usize, u32)> = d.bfs.iter().map(|&b| (b, 1)).collect();
                    let secs: [(&str, Vec<(usize, u32)>, u8); 4] = [("Main deck", main, Z_MAIN), ("Battlefields", bfs, Z_MAIN), ("Runes", d.runes.clone(), Z_MAIN), ("Sideboard", d.side.clone(), Z_SIDE)];
                    let rh = 44.0;
                    for (name, v, z) in &secs {
                        if v.is_empty() { continue; }
                        let n: u32 = v.iter().map(|x| x.1).sum();
                        label(p, pos2(x0, y + 12.0), Align2::LEFT_CENTER, &format!("{name} · {n}"), 10.5, GOLD2);
                        if prices::status().0 > 0 { let pr: f64 = v.iter().filter_map(|(i, c)| prices::price(*i).map(|x| x * *c as f64)).sum(); text_rot(p, pos2(x1, y + 12.0), Align2::RIGHT_CENTER, &prices::fmt(pr), body(12.0), DIM, 0.0); }
                        y += 26.0;
                        for &(i, cnt) in v {
                            let row = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, rh - 4.0));
                            y += rh;
                            let c = cd(i);
                            row_box(p, row, false, hov(Hit::Cat(i)));
                            let champ = d.champion == Some(i) && *name == "Main deck";
                            text_rot(p, pos2(row.left() + 12.0, row.center().y), Align2::LEFT_CENTER, &format!("{cnt}"), bold(15.0), TXT, 0.0);
                            let col = c.doms().first().copied().map(|x| dom_color(Some(x))).unwrap_or(DIM);
                            p.circle_filled(pos2(row.left() + 40.0, row.center().y), 10.0, alpha(col, 0.85));
                            if let Some(e) = c.energy { p.text(pos2(row.left() + 40.0, row.center().y), Align2::CENTER_CENTER, e.to_string(), bold(12.0), BG0); }
                            let bw = 40.0;
                            let nm = clip_text(p, &format!("{}{}", c.full, if champ { " ★" } else { "" }), body(13.5), row.width() - 58.0 - bw * 2.0 - 14.0);
                            text_rot(p, pos2(row.left() + 58.0, row.center().y), Align2::LEFT_CENTER, &nm, body(13.5), if champ { GOLD2 } else { TXT }, 0.0);
                            let minus = Rect::from_min_size(pos2(row.right() - bw * 2.0 - 8.0, row.top() + 3.0), vec2(bw, rh - 10.0));
                            let plus = Rect::from_min_size(pos2(row.right() - bw - 4.0, row.top() + 3.0), vec2(bw, rh - 10.0));
                            button_look(p, minus, "−", slate(), TXT, hov(Hit::Btn(Btn::BRem(i, *z))), true, 0.0);
                            button_look(p, plus, "+", slate(), TXT, hov(Hit::Btn(Btn::BInc(i, *z))), true, 0.0);
                            fr.hits.push((row, Hit::Cat(i), false));
                            fr.hits.push((minus, Hit::Btn(Btn::BRem(i, *z)), false));
                            fr.hits.push((plus, Hit::Btn(Btn::BInc(i, *z)), false));
                        }
                        y += 6.0;
                    }
                    if d.legend.is_some() || d.main_count() > 0 { y = self.ph_button(p, x0, x1, y + 4.0, "Clear All", Btn::BClear, slate(), true, fr); }
                    y + 8.0
                });
            }
            _ => {
                let body_r = Rect::from_min_max(pos2(bd.left(), top), bd.max);
                self.ph_scroll(p, body_r, pg::BUILD_DECK + 100, fr, |p, mut y, fr| {
                    y += 4.0;
                    let (n, when, running, (done, of), err) = webdecks::status();
                    let src = webdecks::reading();
                    let (line, col) = if running {
                        (
                            if of > 0 {
                                format!("Reading {src} · {done}/{of}")
                            } else {
                                format!("Contacting {}…", if src.is_empty() { "deck sites" } else { src.as_str() })
                            },
                            ME,
                        )
                    } else if err.is_some() {
                        (
                            if n > 0 {
                                format!("Offline · {n} saved decks")
                            } else {
                                "Couldn't reach the deck sites".into()
                            },
                            WARN,
                        )
                    } else if n == 0 {
                        ("No web decks yet".into(), DIM)
                    } else {
                        (format!("{n} decks · {}", crate::net::ago(when)), DIM)
                    };
                    text_rot(p, pos2(x0, y + 10.0), Align2::LEFT_CENTER, &line, body(12.5), col, 0.0);
                    y += 26.0;
                    let (probing, probe) = webdecks::probe_status();
                    y = self.ph_button_row(
                        p,
                        x0,
                        x1,
                        y,
                        &[
                            ("Refresh", Btn::BRefresh, slate(), true),
                            (if probing { "Testing" } else { "Test Sources" }, Btn::BProbe, slate(), !probing),
                        ],
                        fr,
                    );
                    let (rep, tested) = match &probe {
                        Some((t, rp)) => (rp.clone(), Some(*t)),
                        None => (webdecks::report(), None),
                    };
                    if !rep.is_empty() && !running && !probing {
                        y = self.source_chips(p, x0, y, x1, &rep, tested.map(|_| Btn::BProbeCopy), fr) + 4.0;
                    }
                    if sims.is_empty() {
                        y += text_wrap(
                            p,
                            pos2(x0, y),
                            x1 - x0,
                            if b.deck.legend.is_none() && b.deck.main_count() == 0 {
                                "Add cards to see similar decks"
                            } else {
                                "No similar decks yet"
                            },
                            body(13.0),
                            DIM,
                            0.0,
                            pos2(x0, y),
                        ) + 8.0;
                    }
                    for s in &sims {
                        let Some((w, d)) = webdecks::deck(s.idx) else { continue };
                        let row = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 100.0));
                        y += 108.0;
                        row_box(p, row, false, s.same_legend);
                        let mut tx = row.left() + 10.0;
                        if !w.place.is_empty() {
                            tx += 6.0 + chip(p, pos2(tx, row.top() + 16.0), &w.place, GOLD);
                        }
                        text_rot(
                            p,
                            pos2(tx, row.top() + 16.0),
                            Align2::LEFT_CENTER,
                            &clip_text(p, &w.title, bold(13.5), row.right() - tx - 10.0),
                            bold(13.5),
                            TXT,
                            0.0,
                        );
                        dots(p, pos2(row.left() + 16.0, row.top() + 38.0), &d.identity(), 4.0);
                        let (tp, _) = deck_price(&d);
                        text_rot(
                            p,
                            pos2(row.left() + 40.0, row.top() + 38.0),
                            Align2::LEFT_CENTER,
                            &clip_text(
                                p,
                                &format!("shares {}/{} cards · {}", s.shared, s.of, prices::fmt(tp)),
                                body(12.0),
                                row.width() - 50.0,
                            ),
                            body(12.0),
                            DIM,
                            0.0,
                        );
                        let bw = (row.width() - 20.0 - 12.0) / 3.0;
                        for (j, (lab, bt)) in [
                            ("Load", Btn::BWebLoad(s.idx)),
                            ("Save Copy", Btn::BWebImport(s.idx)),
                            ("Link", Btn::BWebCopy(s.idx)),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let br = Rect::from_min_size(
                                pos2(row.left() + 10.0 + j as f32 * (bw + 6.0), row.bottom() - 46.0),
                                vec2(bw, 36.0),
                            );
                            button_look(p, br, lab, slate(), TXT, hov(Hit::Btn(bt)), true, 0.0);
                            fr.hits.push((br, Hit::Btn(bt), false));
                        }
                    }
                    y + 8.0
                });
            }
        }
        fr.bedits = Some((search_r, name_r));
        self.draw_notices(p, full, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ix(n: &str) -> usize {
        catalog().by_name(n).unwrap()
    }
    #[test]
    fn cards_go_to_the_right_zone() {
        let mut b = Builder::new(Deck::default(), "t".into(), None);
        b.add(ix("Jinx, Loose Cannon")).unwrap();
        b.add(ix("Jinx, Demolitionist")).unwrap();
        assert_eq!(
            b.deck.champion,
            Some(ix("Jinx, Demolitionist")),
            "first matching champion unit becomes the Chosen Champion"
        );
        b.add(ix("Jinx, Demolitionist")).unwrap();
        assert_eq!(b.deck.main_count(), 2);
        b.add(ix("Jinx, Demolitionist")).unwrap();
        assert!(b.add(ix("Jinx, Demolitionist")).is_err(), "3 copies max, champion included");
        let bf = ix("Trifarian War Camp");
        b.add(bf).unwrap();
        assert!(b.add(bf).is_err(), "one of each battlefield");
        b.to_side = true;
        b.add(ix("Gust")).unwrap();
        b.to_side = false;
        assert_eq!(b.deck.side.len(), 1);
        b.remove(b.deck.champion.unwrap(), Z_MAIN);
        assert_eq!(b.deck.main_count(), 2, "a removed champion is replaced from the main deck");
        assert!(b.deck.champion.is_some());
    }
    #[test]
    fn legend_swap_and_rune_cap() {
        let mut b = Builder::new(Deck::default(), "t".into(), None);
        b.add(ix("Jinx, Loose Cannon")).unwrap();
        b.add(ix("Jinx, Demolitionist")).unwrap();
        assert!(b.deck.champion.is_some());
        let viktor =
            (0..catalog().cards.len()).find(|&i| cd(i).is_legend() && cd(i).full.starts_with("Viktor")).unwrap();
        b.add(viktor).unwrap();
        assert_eq!(b.deck.champion, None, "a champion that no longer matches leaves the champion slot");
        assert_eq!(b.deck.main_count(), 1, "...and goes back into the main deck, not lost");
        assert!(b.issues.iter().any(|i| i.error), "the off-identity Jinx is flagged");
        let rune = (0..catalog().cards.len()).find(|&i| cd(i).is_rune()).unwrap();
        for _ in 0..12 {
            b.add(rune).unwrap();
        }
        assert!(b.add(rune).is_err(), "rune deck caps at 12");
        b.to_side = true;
        for n in ["Gust", "Gust", "Gust"] {
            b.add(ix(n)).unwrap();
        }
        assert!(b.add(ix("Gust")).is_err(), "3 copies across deck and sideboard (TR 403.3)");
        assert!(b.add(rune).is_err(), "runes can't be sideboarded (TR 601.1.c.2)");
    }
    #[test]
    fn filters_follow_the_legend() {
        let mut b = Builder::new(Deck::default(), "t".into(), None);
        b.add(ix("Jinx, Loose Cannon")).unwrap();
        b.ty = 2;
        b.refilter();
        let ident = b.deck.identity();
        assert!(!b.results.is_empty() && b.results.iter().all(|&i| cd(i).doms().iter().all(|d| ident.contains(d))));
        b.search = "gust".into();
        b.fits = false;
        b.refilter();
        assert_eq!(cd(b.results[0]).full, "Gust");
    }
}
