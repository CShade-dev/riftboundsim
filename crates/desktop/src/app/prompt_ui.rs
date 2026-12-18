//! Choices the game asks you to make (targets, units, cards, yes/no, modes, locations, discards,
//! combat damage) as one pop-up: the card that's asking (or the one you're pointing at) on the left,
//! readable, and the options as real cards to click.

use super::*;
use rb_engine::catalog::catalog;

/// One clickable option card in a prompt.
struct Opt {
    id: Cid,
    hit: Hit,
    on: bool,
    tag: Option<(String, Color32)>,
    live: Option<Live>,
}

fn clip_name(s: &str) -> String {
    if s.chars().count() > 26 {
        s.chars().take(25).collect::<String>() + "…"
    } else {
        s.to_string()
    }
}

/// The card behind a prompt: the yes/no's own card, else what the engine was working out, else a
/// card named before the prompt's colon.
pub(super) fn prompt_src(g: &Game, req: &Req) -> Option<Cid> {
    if let Req::YesNo { card: Some(c), .. } = req {
        return Some(*c);
    }
    if let Some(c) = g.ask_src {
        return Some(c);
    }
    let head = req.prompt().split(':').next()?.trim();
    let cat = catalog();
    cat.by_name(head).and_then(|i| cat.cid(i))
}

/// "Lightning Rush: choose a card" → ("Lightning Rush", "Choose a card") when the part before the
/// colon names the asking card (its full or short name, or the champion's name).
pub(super) fn split_prompt(prompt: &str, src: Option<Cid>) -> (Option<String>, String) {
    let cap = |s: &str| {
        let s = s.trim();
        let mut c = s.chars();
        match c.next() {
            Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
            None => String::new(),
        }
    };
    if let (Some(id), Some((head, rest))) = (src, prompt.split_once(':')) {
        let d = def(id);
        let h = head.trim();
        let first = d.name.split(',').next().unwrap_or(d.name);
        if h == d.name || h == d.short || h == first || d.name.starts_with(h) {
            return (Some(d.name.to_string()), cap(rest));
        }
    }
    (src.map(|id| def(id).name.to_string()), cap(prompt))
}

/// A prompt box tall enough for `n` option cards (about 150 wide) beside a reader column.
fn grid_h(n: usize, box_w: f32, full: Rect, tags: bool) -> f32 {
    let area_w = box_w - 48.0 - (box_w * 0.27).clamp(220.0, 290.0) - 24.0;
    let w = 150.0f32;
    let cols = (((area_w + 14.0) / (w + 14.0)).floor() as usize).max(1);
    let rows = n.max(1).div_ceil(cols);
    let h = 64.0 + 26.0 + rows as f32 * (w * 1.4 + if tags { 24.0 } else { 0.0 } + 14.0) + 78.0;
    let hi = full.height() - 32.0;
    h.clamp(460.0f32.min(hi), hi.max(0.0))
}

impl App {
    /// The prompt's frame: title, one line of instruction, a reader column on the left when `reader`.
    /// Returns (whole box, reader column, option area).
    fn prompt_frame(
        &self,
        p: &Painter,
        full: Rect,
        w: f32,
        h: f32,
        title: &str,
        sub: &str,
        reader: bool,
        fr: &mut Frame,
    ) -> (Rect, Option<Rect>, Rect) {
        p.rect_filled(full, 0.0, alpha(Color32::BLACK, 0.62));
        fr.hits.push((Rect::NOTHING, Hit::Btn(Btn::Cancel), true)); // marks a modal: only modal hits count
        if self.form.phone() {
            // a phone: the whole screen, no reader column (press and hold a card to read it)
            let r = full.shrink(4.0);
            panel(p, r, 6.0, GOLD_DK);
            let mut fs = 19.0;
            while fs > 14.0 && p.layout_no_wrap(title.to_string(), display(fs), GOLD2).size().x > r.width() - 28.0 {
                fs -= 1.0;
            }
            text_rot(
                p,
                pos2(r.left() + 14.0, r.top() + 20.0),
                Align2::LEFT_CENTER,
                &clip_text(p, title, display(fs), r.width() - 28.0),
                display(fs),
                GOLD2,
                0.0,
            );
            let sh = if sub.is_empty() {
                0.0
            } else {
                text_wrap(
                    p,
                    pos2(r.left() + 14.0, r.top() + 36.0),
                    r.width() - 28.0,
                    sub,
                    body(13.0),
                    TXT,
                    0.0,
                    r.center(),
                )
            };
            let _ = (w, h, reader);
            return (
                r,
                None,
                Rect::from_min_max(
                    pos2(r.left() + 12.0, r.top() + 44.0 + sh),
                    pos2(r.right() - 12.0, r.bottom() - 60.0),
                ),
            );
        }
        let r = Rect::from_center_size(full.center(), vec2(w.min(full.width() - 32.0), h.min(full.height() - 32.0)));
        frame(p, r, true);
        let rw = if reader { (r.width() * 0.27).clamp(220.0, 290.0) } else { 0.0 };
        let left = r.left() + 24.0 + if reader { rw + 24.0 } else { 0.0 };
        let mut fs = 22.0;
        while fs > 15.0 && p.layout_no_wrap(title.to_string(), display(fs), GOLD2).size().x > r.right() - left - 24.0 {
            fs -= 1.0;
        }
        text_rot(p, pos2(left, r.top() + 32.0), Align2::LEFT_CENTER, title, display(fs), GOLD2, 0.0);
        let sh = if sub.is_empty() {
            0.0
        } else {
            text_wrap(p, pos2(left, r.top() + 52.0), r.right() - left - 24.0, sub, body(15.0), TXT, 0.0, r.center())
        };
        let col = reader.then(|| {
            Rect::from_min_max(pos2(r.left() + 20.0, r.top() + 20.0), pos2(r.left() + 20.0 + rw, r.bottom() - 20.0))
        });
        let area = Rect::from_min_max(pos2(left, r.top() + 64.0 + sh), pos2(r.right() - 24.0, r.bottom() - 78.0));
        (r, col, area)
    }
    /// Bottom-right buttons, right to left: (label, button, look, enabled).
    fn prompt_buttons(&self, p: &Painter, r: Rect, btns: &[(&str, Btn, (Color32, Color32), bool)], fr: &mut Frame) {
        if self.form.phone() {
            // a phone: the buttons share the bottom row
            let n = btns.len().max(1) as f32;
            let w = (r.width() - 24.0 - 8.0 * (n - 1.0)) / n;
            for (j, (lab, b, look, en)) in btns.iter().enumerate() {
                self.modal_btn(
                    p,
                    Rect::from_min_size(pos2(r.left() + 12.0 + j as f32 * (w + 8.0), r.bottom() - 52.0), vec2(w, 42.0)),
                    lab,
                    *b,
                    *look,
                    *en,
                    fr,
                );
            }
            return;
        }
        let mut x = r.right() - 24.0;
        for (lab, b, look, en) in btns.iter().rev() {
            let w = (p.layout_no_wrap(lab.to_string(), bold(15.0), TXT).size().x + 56.0).max(140.0);
            let br = Rect::from_min_size(pos2(x - w, r.bottom() - 62.0), vec2(w, 42.0));
            self.modal_btn(p, br, lab, *b, *look, *en, fr);
            x -= w + 12.0;
        }
    }
    /// The reader column: the option you're pointing at, else the asking card.
    fn prompt_reader(&self, p: &Painter, col: Rect, opts: &[Opt], src: Option<Cid>) {
        let hov = self.cur_hover.and_then(|h| opts.iter().find(|o| o.hit == h));
        match (hov, src) {
            (Some(o), _) => {
                card_reader(p, col, o.id, o.live.as_ref());
            }
            (None, Some(id)) => {
                card_reader(p, col, id, None);
            }
            (None, None) if !opts.is_empty() => {
                card_reader(p, col, opts[0].id, opts[0].live.as_ref());
            }
            _ => {
                let er = Rect::from_min_size(col.min, vec2(col.width(), 110.0));
                p.rect_stroke(er, 6.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
                p.text(er.center(), Align2::CENTER_CENTER, "Point at a card", body(14.0), DIM);
            }
        }
    }
    /// Option cards laid out as large as the area allows. When even small cards don't fit (Neeko's
    /// sixty legends, a search through a deck), the grid scrolls instead of running off the screen.
    fn opt_grid(&self, p: &Painter, area: Rect, opts: &[Opt], fr: &mut Frame) {
        let n = opts.len().max(1);
        let gap = 14.0;
        let tag_h = if opts.iter().any(|o| o.tag.is_some()) { 24.0 } else { 0.0 };
        // (the smallest a card gets before the grid scrolls: still a card you can tell apart)
        let min_w = if self.form.phone() { 78.0 } else { 96.0 };
        let mut w = 176.0;
        let (mut cols, mut rows);
        loop {
            cols = (((area.width() + gap) / (w + gap)).floor() as usize).clamp(1, n);
            rows = n.div_ceil(cols);
            let need = rows as f32 * (w * 1.4 + tag_h + gap) - gap;
            if need <= area.height() || w <= min_w {
                break;
            }
            w -= 4.0;
        }
        let h = w * 1.4;
        let total_h = rows as f32 * (h + tag_h + gap) - gap;
        if total_h > area.height() + 0.5 {
            // room for a lifted (picked) card at the top; the page ends below the last row
            self.ph_scroll(p, area, super::phone::pg::PROMPT, fr, |cp, top, fr| {
                self.opt_cards(cp, area, top + 12.0, w, cols, rows, tag_h, opts, fr);
                top + 12.0 + total_h + 8.0
            });
            return;
        }
        let y0 = area.top() + ((area.height() - total_h) / 2.0).clamp(0.0, 24.0);
        self.opt_cards(p, area, y0, w, cols, rows, tag_h, opts, fr);
    }
    /// The option cards themselves, rows from `y0`.
    fn opt_cards(
        &self,
        p: &Painter,
        area: Rect,
        y0: f32,
        w: f32,
        cols: usize,
        rows: usize,
        tag_h: f32,
        opts: &[Opt],
        fr: &mut Frame,
    ) {
        let (n, gap, h) = (opts.len().max(1), 14.0, w * 1.4);
        for (k, o) in opts.iter().enumerate() {
            let (rr, cc) = (k / cols, k % cols);
            let in_row = if rr + 1 == rows { n - rr * cols } else { cols };
            let row_w = in_row as f32 * (w + gap) - gap;
            let x = area.center().x - row_w / 2.0 + cc as f32 * (w + gap);
            let hov = self.cur_hover == Some(o.hit);
            let lift = if o.on {
                10.0
            } else if hov {
                4.0
            } else {
                0.0
            };
            let cr = Rect::from_min_size(pos2(x, y0 + rr as f32 * (h + tag_h + gap) - lift), vec2(w, h));
            card_face(
                p,
                cr,
                o.id,
                CardLook {
                    glow: if o.on {
                        Some(GOLD2)
                    } else if hov {
                        Some(OK)
                    } else {
                        None
                    },
                    ..Default::default()
                },
            );
            if let Some(l) = &o.live {
                if let Some((m, base)) = l.might {
                    let s = w / 150.0;
                    let gc = pos2(cr.right() - 6.0 * s, cr.top() + 6.0 * s);
                    gem(
                        p,
                        gc,
                        15.0 * s.max(0.7),
                        Color32::from_rgb(60, 36, 14),
                        if m > base {
                            OK
                        } else if m < base {
                            OPP
                        } else {
                            GOLD
                        },
                    );
                    text_rot(
                        p,
                        gc,
                        Align2::CENTER_CENTER,
                        &m.to_string(),
                        figure(18.0 * s.max(0.7)),
                        Color32::WHITE,
                        0.0,
                    );
                }
                if l.damage > 0 {
                    let s = (w / 150.0).max(0.7);
                    let dc = pos2(cr.right() - 6.0 * s, cr.top() + 36.0 * s);
                    p.circle_filled(dc, 12.0 * s, Color32::from_rgb(150, 34, 40));
                    text_rot(
                        p,
                        dc,
                        Align2::CENTER_CENTER,
                        &format!("-{}", l.damage),
                        figure(13.0 * s),
                        Color32::WHITE,
                        0.0,
                    );
                }
            }
            if let Some((t, c)) = &o.tag {
                let tr = Rect::from_min_size(pos2(cr.left(), cr.bottom() + lift + 5.0), vec2(w, tag_h - 6.0));
                let t = clip_text(p, t, body(12.5), w);
                p.text(tr.center(), Align2::CENTER_CENTER, t, bold(12.5), *c);
            }
            fr.hits.push((cr.union(Rect::from_min_size(cr.left_bottom(), vec2(w, tag_h + lift))), o.hit, true));
        }
    }
    /// A unit, gear or spell on the chain as an option.
    fn unit_opt(&self, g: &Game, uid: u32, on: bool) -> Opt {
        let (you, _) = self.seats();
        let mine = g.obj(uid).is_some_and(|o| o.1 == you);
        let col = if mine { ME } else { OPP };
        let place = |g: &Game| match g.loc_of(uid) {
            Some(Loc::Bf(b)) => def(g.bfs[b].id).short.to_string(),
            Some(_) => "Base".into(),
            None => String::new(),
        };
        if let Some(u) = g.unit(uid) {
            return Opt { id: u.id, hit: Hit::Pick(uid), on, tag: Some((place(g), col)), live: live_of(g, uid) };
        }
        if let Some(e) = g.gear(uid) {
            return Opt {
                id: e.id,
                hit: Hit::Pick(uid),
                on,
                tag: Some((
                    match e.attached {
                        Some(a) => format!("On {}", g.name_of(a)),
                        None => place(g),
                    },
                    col,
                )),
                live: live_of(g, uid),
            };
        }
        // something on the chain: its card (a spell, or the source of an ability or trigger)
        let item = g.chain.iter().find(|c| c.id == uid);
        let id = item
            .and_then(|c| match &c.kind {
                ChainKind::Spell { card, .. } => Some(card.id),
                ChainKind::Ability { ab_src, .. } => Some(*ab_src),
                ChainKind::Trigger(Trig::Ab { id, .. }) => Some(*id),
                _ => None,
            })
            .or_else(|| Cid::find(g.name_of(uid)))
            .unwrap_or_else(|| g.players[item.map_or(you, |c| c.pi)].legend.id);
        Opt {
            id,
            hit: Hit::Pick(uid),
            on,
            tag: Some((item.map_or("On the chain".to_string(), |c| clip_name(&c.name)), col)),
            live: None,
        }
    }

    pub(super) fn draw_mulligan(&self, p: &Painter, full: Rect, g: &Game, _now: f64, fr: &mut Frame) {
        let (you, _) = self.seats();
        let sub = format!(
            "{} · pick up to 2 to redraw",
            if g.first == you { "You go first" } else { "You go second (+1 rune)" }
        );
        let opts: Vec<Opt> = g.players[you]
            .hand
            .iter()
            .map(|c| Opt { id: c.id, hit: Hit::Pick(c.uid), on: self.pick.contains(&c.uid), tag: None, live: None })
            .collect();
        let (r, col, area) =
            self.prompt_frame(p, full, 1080.0, grid_h(opts.len(), 1080.0, full, false), "Opening hand", &sub, true, fr);
        let champ = g.players[you].champion.as_ref().map(|c| c.id);
        if let Some(c) = col {
            self.prompt_reader(p, c, &opts, champ);
        }
        self.opt_grid(p, area, &opts, fr);
        let lab = if self.pick.is_empty() { "Keep".to_string() } else { format!("Redraw {}", self.pick.len()) };
        self.prompt_buttons(p, r, &[(lab.as_str(), Btn::MullConfirm, accent(), true)], fr);
    }

    pub(super) fn draw_prompt(&self, p: &Painter, full: Rect, g: &Game, req: &Req, _now: f64, fr: &mut Frame) {
        let (you, _) = self.seats();
        let src = prompt_src(g, req);
        let (head, sub) = split_prompt(req.prompt(), src);
        let big = (1120.0f32).min(full.width() - 32.0);
        match req {
            Req::Discard { n, .. } => {
                let opts: Vec<Opt> = g.players[you]
                    .hand
                    .iter()
                    .map(|c| Opt {
                        id: c.id,
                        hit: Hit::Pick(c.uid),
                        on: self.pick.contains(&c.uid),
                        tag: None,
                        live: None,
                    })
                    .collect();
                let title = head.unwrap_or_else(|| format!("Discard {n}"));
                let (r, col, area) =
                    self.prompt_frame(p, full, big, grid_h(opts.len(), big, full, false), &title, &sub, true, fr);
                if let Some(c) = col {
                    self.prompt_reader(p, c, &opts, src);
                }
                self.opt_grid(p, area, &opts, fr);
                let lab = format!("Discard {}/{n}", self.pick.len());
                self.prompt_buttons(p, r, &[(lab.as_str(), Btn::PDone, red(), self.pick.len() == *n)], fr);
            }
            Req::YesNo { .. } => {
                let has = src.is_some();
                let (r, col, area) = self.prompt_frame(
                    p,
                    full,
                    if has { 720.0 } else { 560.0 },
                    if has { 440.0 } else { 200.0 },
                    &head.unwrap_or_else(|| "Choose".into()),
                    &sub,
                    has,
                    fr,
                );
                if let Some(c) = col {
                    self.prompt_reader(p, c, &[], src);
                }
                let _ = area;
                self.prompt_buttons(p, r, &[("No", Btn::PNo, slate(), true), ("Yes", Btn::PYes, accent(), true)], fr);
            }
            Req::PickUnit { options, optional, .. } => {
                let opts: Vec<Opt> =
                    options.iter().map(|&u| self.unit_opt(g, u, self.pick.first() == Some(&u))).collect();
                let (r, col, area) = self.prompt_frame(
                    p,
                    full,
                    big,
                    grid_h(opts.len(), big, full, true),
                    &head.unwrap_or_else(|| "Choose a unit".into()),
                    &sub,
                    true,
                    fr,
                );
                if let Some(c) = col {
                    self.prompt_reader(p, c, &opts, src);
                }
                self.opt_grid(p, area, &opts, fr);
                let mut b: Vec<(&str, Btn, (Color32, Color32), bool)> = vec![];
                if *optional {
                    b.push(("Skip", Btn::PSkip, slate(), true));
                }
                b.push(("Confirm", Btn::PConfirm, accent(), !self.pick.is_empty()));
                self.prompt_buttons(p, r, &b, fr);
            }
            Req::PickCard { options, cards, optional, .. } => {
                let opts: Vec<Opt> = options
                    .iter()
                    .zip(cards.iter())
                    .map(|(&uid, &id)| Opt {
                        id,
                        hit: Hit::Pick(uid),
                        on: self.pick.contains(&uid),
                        tag: None,
                        live: None,
                    })
                    .collect();
                let (r, col, area) = self.prompt_frame(
                    p,
                    full,
                    big,
                    grid_h(opts.len(), big, full, false),
                    &head.unwrap_or_else(|| "Choose a card".into()),
                    &sub,
                    true,
                    fr,
                );
                if let Some(c) = col {
                    self.prompt_reader(p, c, &opts, src);
                }
                self.opt_grid(p, area, &opts, fr);
                let mut b: Vec<(&str, Btn, (Color32, Color32), bool)> = vec![];
                if *optional {
                    b.push(("Skip", Btn::PSkip, slate(), true));
                }
                b.push(("Confirm", Btn::PConfirm, accent(), !self.pick.is_empty()));
                self.prompt_buttons(p, r, &b, fr);
            }
            Req::Mode { options, .. } => {
                // options that name cards (Neeko's legends, Fallen Feline's spells) show as the cards
                let cat = catalog();
                let ids: Vec<Option<Cid>> = options.iter().map(|o| cat.by_name(o).and_then(|i| cat.cid(i))).collect();
                if !options.is_empty() && ids.iter().all(|x| x.is_some()) {
                    let opts: Vec<Opt> = ids
                        .iter()
                        .enumerate()
                        .map(|(i, id)| Opt {
                            id: id.unwrap(),
                            hit: Hit::Btn(Btn::PMode(i.min(255) as u8)),
                            on: false,
                            tag: None,
                            live: None,
                        })
                        .collect();
                    let (_r, col, area) = self.prompt_frame(
                        p,
                        full,
                        full.width() - 40.0,
                        full.height() - 40.0,
                        &head.unwrap_or_else(|| "Choose one".into()),
                        &sub,
                        true,
                        fr,
                    );
                    if let Some(c) = col {
                        self.prompt_reader(p, c, &opts, src);
                    }
                    self.opt_grid(p, area, &opts, fr);
                } else {
                    let has = src.is_some();
                    let rows = options.len().min(8);
                    let cols = options.len().div_ceil(8);
                    let w = if has { 860.0 } else { 640.0 } + (cols.saturating_sub(1)) as f32 * 300.0;
                    let h = (150.0 + rows as f32 * 54.0).max(if has { 400.0 } else { 0.0 });
                    let (_r, col, area) = self.prompt_frame(
                        p,
                        full,
                        w,
                        h + 40.0,
                        &head.unwrap_or_else(|| "Choose one".into()),
                        &sub,
                        has,
                        fr,
                    );
                    if let Some(c) = col {
                        self.prompt_reader(p, c, &[], src);
                    }
                    let bw = (area.width() - (cols as f32 - 1.0) * 12.0) / cols as f32;
                    for (i, o) in options.iter().enumerate() {
                        let (c, k) = (i / 8, i % 8);
                        let rr = Rect::from_min_size(
                            pos2(area.left() + c as f32 * (bw + 12.0), area.top() + 6.0 + k as f32 * 54.0),
                            vec2(bw, 44.0),
                        );
                        self.modal_btn(p, rr, o, Btn::PMode(i.min(255) as u8), slate(), true, fr);
                    }
                }
            }
            Req::PickLoc { options, .. } => {
                let opts: Vec<Opt> = options
                    .iter()
                    .filter_map(|d| match d {
                        Dest::Bf(b) => g.bfs.get(*b).map(|bf| Opt {
                            id: bf.id,
                            hit: Hit::PickLoc(*d),
                            on: self.pick_loc == Some(*d),
                            tag: Some((
                                bf.ctrl
                                    .map(|c| if c == you { "Yours" } else { "Theirs" })
                                    .unwrap_or("Open")
                                    .to_string(),
                                if bf.ctrl == Some(you) {
                                    ME
                                } else if bf.ctrl.is_some() {
                                    OPP
                                } else {
                                    DIM
                                },
                            )),
                            live: None,
                        }),
                        Dest::Base => None,
                    })
                    .collect();
                let base = options.contains(&Dest::Base);
                let (r, col, area) = self.prompt_frame(
                    p,
                    full,
                    big.min(980.0),
                    grid_h(opts.len() + 1, big.min(980.0), full, true),
                    &head.unwrap_or_else(|| "Choose where".into()),
                    &sub,
                    true,
                    fr,
                );
                if let Some(c) = col {
                    self.prompt_reader(p, c, &opts, src);
                }
                // your base as a tile in front of the battlefields
                let grid = if base {
                    let w = 150.0f32.min(area.width() / (opts.len() + 1) as f32 - 14.0);
                    let br = Rect::from_min_size(pos2(area.left(), area.top() + 4.0), vec2(w, w * 1.4));
                    let on = self.pick_loc == Some(Dest::Base);
                    let hov = self.cur_hover == Some(Hit::PickLoc(Dest::Base));
                    panel(
                        p,
                        br,
                        8.0,
                        if on {
                            GOLD2
                        } else if hov {
                            OK
                        } else {
                            LINE
                        },
                    );
                    emblem_t(
                        p,
                        br.center() - vec2(0.0, 14.0),
                        w * 0.36,
                        CType::Unit,
                        false,
                        false,
                        alpha(ME, 0.5),
                        0.0,
                    );
                    p.text(
                        br.center() + vec2(0.0, w * 0.32),
                        Align2::CENTER_CENTER,
                        "Your base",
                        bold(15.0),
                        if on { GOLD2 } else { TXT },
                    );
                    fr.hits.push((br, Hit::PickLoc(Dest::Base), true));
                    Rect::from_min_max(pos2(br.right() + 16.0, area.top()), area.max)
                } else {
                    area
                };
                self.opt_grid(p, grid, &opts, fr);
                self.prompt_buttons(p, r, &[("Confirm", Btn::PConfirm, accent(), self.pick_loc.is_some())], fr);
            }
            Req::Assign { total, list, attacker, bf, .. } => {
                let amt = |id: u32| self.amap.iter().filter(|e| e.0 == id).map(|e| e.1).sum::<i32>();
                let used: i32 = self.amap.iter().map(|e| e.1).sum();
                let left = total - used;
                let all_full = list.iter().all(|x| amt(x.uid) >= x.lethal);
                let sub = format!(
                    "{} · you {} · {} a unit to give it lethal",
                    g.bf_name(*bf),
                    if *attacker { "attack" } else { "defend" },
                    if phone::touch() { "tap" } else { "click" }
                );
                let opts: Vec<Opt> = list
                    .iter()
                    .filter_map(|x| {
                        g.unit(x.uid).map(|u| Opt {
                            id: u.id,
                            hit: Hit::Pick(x.uid),
                            on: false,
                            tag: None,
                            live: live_of(g, x.uid),
                        })
                    })
                    .collect();
                let (r, col, area) = self.prompt_frame(
                    p,
                    full,
                    big.min(1040.0),
                    540.0,
                    &format!("Assign {total} damage"),
                    &sub,
                    true,
                    fr,
                );
                if let Some(c) = col {
                    self.prompt_reader(p, c, &opts, None);
                }
                let st = if left > 0 {
                    format!("{left} left{}", if all_full { " · all lethal, click any unit for the rest" } else { "" })
                } else {
                    "All assigned".to_string()
                };
                text_rot(
                    p,
                    pos2(area.left(), area.top() + 8.0),
                    Align2::LEFT_CENTER,
                    &st,
                    bold(16.0),
                    if left > 0 { WARN } else { OK },
                    0.0,
                );
                let n = list.len() as f32;
                let gap = if self.form.phone() { 12.0 } else { 26.0 };
                let w = 118.0f32.min((area.width() - gap * n) / n.max(1.0));
                let x0 = area.center().x - (n * (w + gap) - gap) / 2.0;
                for (i, x) in list.iter().enumerate() {
                    let Some(u) = g.unit(x.uid) else { continue };
                    let ur = Rect::from_min_size(pos2(x0 + i as f32 * (w + gap), area.top() + 40.0), vec2(w, w * 1.22));
                    let a = amt(x.uid);
                    let dead = a >= x.lethal;
                    let hov = self.cur_hover == Some(Hit::Pick(x.uid));
                    unit_token(
                        p,
                        ur,
                        u.id,
                        &UnitStats {
                            might: x.might,
                            base: def(u.id).might,
                            damage: x.damage + a,
                            exhausted: false,
                            kws: if x.tank { vec!["TANK"] } else { vec![] },
                        },
                        UnitLook {
                            glow: Some(if dead {
                                OPP
                            } else if a > 0 {
                                WARN
                            } else if hov {
                                OK
                            } else {
                                LINE
                            }),
                            hover: hov,
                            mine: u.ctrl == you,
                            ..Default::default()
                        },
                    );
                    text_rot(
                        p,
                        pos2(ur.center().x, ur.bottom() + 18.0),
                        Align2::CENTER_CENTER,
                        &format!("{a} / {}", x.lethal),
                        bold(15.0),
                        if dead {
                            OPP
                        } else if a > 0 {
                            WARN
                        } else {
                            DIM
                        },
                        0.0,
                    );
                    fr.hits.push((ur, Hit::Pick(x.uid), true));
                }
                if self.form.phone() {
                    self.prompt_buttons(
                        p,
                        r,
                        &[
                            ("Reset", Btn::AReset, slate(), !self.amap.is_empty()),
                            ("Kill Most", Btn::AAuto, slate(), true),
                            ("Confirm", Btn::ADone, accent(), left == 0),
                        ],
                        fr,
                    );
                } else {
                    let by = r.bottom() - 62.0;
                    self.modal_btn(
                        p,
                        Rect::from_min_size(
                            pos2(r.left() + 24.0 + col.map_or(0.0, |c| c.width() + 24.0), by),
                            vec2(120.0, 42.0),
                        ),
                        "Reset",
                        Btn::AReset,
                        slate(),
                        !self.amap.is_empty(),
                        fr,
                    );
                    self.modal_btn(
                        p,
                        Rect::from_min_size(
                            pos2(r.left() + 156.0 + col.map_or(0.0, |c| c.width() + 24.0), by),
                            vec2(160.0, 42.0),
                        ),
                        "Kill the most",
                        Btn::AAuto,
                        slate(),
                        true,
                        fr,
                    );
                    self.prompt_buttons(p, r, &[("Confirm", Btn::ADone, accent(), left == 0)], fr);
                }
            }
        }
    }
}

impl App {
    /// Debug scenes for screenshots: one prompt of each kind over a small board (RB_SCENE=prompt_*).
    pub(super) fn scene_prompt(&mut self, kind: &str) {
        self.goldfish = None;
        let (you, foe) = self.seats();
        let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 5, Some(you));
        if kind == "prompt_mulligan" {
            self.last_log_n = g.log_n;
            self.last_fx = g.fx_n;
            self.g = Some(g);
            self.thinking = None;
            self.screen = Screen::Game;
            return;
        }
        g.dispatch(you, Action::Mulligan(vec![])).unwrap();
        g.dispatch(foe, Action::Mulligan(vec![])).unwrap();
        let mk = |g: &mut Game, pi: usize, id: &str, d: Dest| {
            let uid = g.uid();
            let mut u = Unit::new(uid, Cid::named(id), pi);
            u.exhausted = false;
            match d {
                Dest::Base => g.players[pi].base.push(u),
                Dest::Bf(i) => g.bfs[i].units.push(u),
            }
            uid
        };
        g.bfs[0].ctrl = Some(foe);
        g.bfs[1].ctrl = Some(you);
        let a = mk(&mut g, foe, "Jeweled Colossus", Dest::Bf(0));
        let b = mk(&mut g, foe, "Soaring Scout", Dest::Bf(0));
        let c = mk(&mut g, you, "Teemo, Scout", Dest::Bf(1));
        let d = mk(&mut g, you, "Ember Monk", Dest::Base);
        if let Some(u) = g.unit_mut(b) {
            u.damage = 1;
        }
        if let Some(u) = g.unit_mut(c) {
            u.temp = 3;
        }
        if kind == "prompt_board" {
            self.last_log_n = g.log_n;
            self.last_fx = g.fx_n;
            self.g = Some(g);
            self.thinking = None;
            self.screen = Screen::Game;
            return;
        }
        let (req, src) = match kind {
            "prompt_unit" => (
                Req::PickUnit {
                    p: you,
                    options: vec![a, b, c, d],
                    optional: true,
                    prompt: "Void Seeker: deal 4 to a unit at a battlefield".into(),
                    ai: PickAi::Theirs,
                },
                Some("Void Seeker"),
            ),
            "prompt_yes" => (
                Req::YesNo {
                    p: you,
                    prompt: "Teemo: pay 1 Energy to hide instead of 1 Power?".into(),
                    card: None,
                    ai: true,
                },
                Some("Teemo, Swift Scout"),
            ),
            "prompt_mode" => (
                Req::Mode {
                    p: you,
                    options: vec!["Deal 4 to a unit in a base".into(), "Kill a gear".into()],
                    prompt: "Rocket Barrage: choose one".into(),
                },
                Some("Rocket Barrage"),
            ),
            "prompt_loc" => (
                Req::PickLoc {
                    p: you,
                    options: vec![Dest::Base, Dest::Bf(1)],
                    prompt: "Play Sneaky Deckhand where?".into(),
                },
                Some("Sneaky Deckhand"),
            ),
            "prompt_discard" => (Req::Discard { p: you, n: 1, prompt: "Raging Firebrand: discard 1".into() }, None),
            _ => (Req::YesNo { p: you, prompt: "Keep going?".into(), card: None, ai: true }, None),
        };
        g.ask_src = src.map(Cid::named);
        let snap = Box::new(g.clone());
        g.pending = Some(Box::new(rb_engine::game::Pending {
            snapshot: snap,
            player: you,
            action: Action::Pass,
            answers: vec![],
            req,
        }));
        self.last_log_n = g.log_n;
        self.last_fx = g.fx_n;
        self.g = Some(g);
        self.thinking = None;
        self.screen = Screen::Game;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prompts_name_the_card_asking() {
        let lr = Cid::named("Lightning Rush");
        assert_eq!(
            split_prompt("Lightning Rush: choose a card to draw", Some(lr)),
            (Some("Lightning Rush".into()), "Choose a card to draw".into())
        );
        let t = Cid::named("Teemo, Swift Scout");
        assert_eq!(
            split_prompt("Teemo: put a Teemo unit into your hand", Some(t)).1,
            "Put a Teemo unit into your hand"
        );
        assert_eq!(split_prompt("Choose an opponent", None), (None, "Choose an opponent".into()));
    }
}
