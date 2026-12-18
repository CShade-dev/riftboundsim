//! Opening a booster in the Sealed League: a sealed pack you tear open (drag across it, or
//! click), the cards rising out as a face-down stack, then thumbing through it one card at a
//! time like a paper pack: commons first, the rares and the foil at the back. A Rare's back glows
//! gold and an Epic's purple before you flip them. Each step has its sound (made in code like the
//! rest; files in the sounds folder replace them).

use super::league_ui::View;
use super::*;
use crate::sound::Sfx;
use rb_engine::catalog::{catalog, CardData};
use std::f32::consts::{PI, TAU};

fn cd(i: usize) -> &'static CardData {
    catalog().get(i)
}
pub(super) const TEAR_SECS: f64 = 1.0;
pub(super) const FLIP_SECS: f64 = 0.42;
/// How far a drag has to go (share of the pack's width) to rip it.
const TEAR_AT: f32 = 0.7;
const EPIC: Color32 = Color32::from_rgb(196, 110, 255);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Rip {
    #[default]
    Sealed,
    Tearing,
    Open,
}

/// Where the pack on screen is in its opening.
#[derive(Clone, Debug, Default)]
pub(super) struct PackAnim {
    pub rip: Rip,
    /// how far the top strip is torn (0..1) while you drag
    pub tear: f32,
    pub dragging: bool,
    pub drag_from: f32,
    pub drag_w: f32,
    /// when the rip finished (the opening animation runs from here)
    pub t_rip: f64,
    /// cards flipped so far, and when the last flip started
    pub shown: usize,
    pub t_flip: f64,
    /// Reveal all: flipping by itself
    pub auto: bool,
    /// sounds due later (a reveal chime lands as the face turns up)
    pub sounds: Vec<(f64, Sfx)>,
}

fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}
fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    Rect::from_center_size(a.center() + (b.center() - a.center()) * t, a.size() + (b.size() - a.size()) * t)
}
fn set_col(code: &str) -> Color32 {
    match code {
        "OGN" => Color32::from_rgb(214, 134, 40),
        "SFD" => Color32::from_rgb(34, 160, 150),
        "UNL" => Color32::from_rgb(190, 48, 62),
        "VEN" => Color32::from_rgb(120, 66, 190),
        "RAD" => Color32::from_rgb(70, 146, 222),
        _ => GOLD,
    }
}
/// The glow a face-down card gets before you flip it (and the light behind it after).
fn hint(c: &CardData, foil: bool, now: f64) -> Option<Color32> {
    match c.rarity.as_str() {
        "Epic" => Some(EPIC),
        "Rare" => Some(GOLD2),
        _ if foil => {
            let h = (now * 0.6).fract() as f32;
            Some(mix(
                mix(Color32::from_rgb(120, 220, 255), Color32::from_rgb(255, 150, 230), (h * TAU).sin() * 0.5 + 0.5),
                Color32::from_rgb(255, 240, 150),
                ((h * TAU).cos() * 0.5 + 0.5) * 0.5,
            ))
        }
        _ => None,
    }
}

/// The screen's pieces: the stage, where the pack and the stack and the big card go, the row of
/// slots the pack fills, and the button row.
struct Lay {
    stage: Rect,
    pack: Rect,
    stack: Rect,
    big: Rect,
    slots: Vec<Rect>,
    nb: Rect,
    sb: Rect,
    best_x: f32,
    best_w: f32,
}
fn lay(full: Rect, n: usize) -> Lay {
    let w = (full.width() - 96.0).min(1280.0);
    let x0 = full.center().x - w / 2.0;
    let btn_y = full.bottom() - 84.0;
    let gap = 10.0;
    let sw = ((w - gap * (n as f32 - 1.0)) / n.max(1) as f32).min(92.0);
    let sh = sw * 1.4;
    let sy = btn_y - 18.0 - sh;
    let sx = full.center().x - (sw * n as f32 + gap * (n as f32 - 1.0)) / 2.0;
    let slots = (0..n).map(|k| Rect::from_min_size(pos2(sx + k as f32 * (sw + gap), sy), vec2(sw, sh))).collect();
    let stage = Rect::from_min_max(pos2(x0, full.top() + 84.0), pos2(x0 + w, sy - 26.0));
    let ph = stage.height() * 0.92;
    let pw = ph * 0.62;
    let pack = Rect::from_center_size(stage.center(), vec2(pw, ph));
    let bh = (stage.height() * 0.96).min((w * 0.42) * 1.4);
    let bw = bh / 1.4;
    let big = Rect::from_center_size(stage.center() + vec2(w * 0.13, 0.0), vec2(bw, bh));
    let kh = bh * 0.64;
    let kw = kh / 1.4;
    let stack = Rect::from_center_size(stage.center() + vec2(-w * 0.24, 0.0), vec2(kw, kh));
    let nb = Rect::from_min_size(pos2(x0 + w - 260.0, btn_y), vec2(260.0, 56.0));
    let sb = Rect::from_min_size(pos2(nb.left() - 12.0 - 200.0, btn_y), vec2(200.0, 56.0));
    Lay { stage, pack, stack, big, slots, nb, sb, best_x: stack.left() - 40.0, best_w: stack.width() + 80.0 }
}

/// The same on a phone: upright, the row of cards in two lines over two buttons; sideways, the
/// buttons stacked at the right of the stage and the row in one line along the foot.
fn lay_phone(page: Rect, n: usize, wide: bool) -> Lay {
    use super::phone::PAD;
    let (x0, x1) = (page.left() + PAD, page.right() - PAD);
    let w = x1 - x0;
    let gap = 6.0;
    let (per, rows) = if wide { (n.max(1), 1) } else { (n.div_ceil(2), 2) };
    let sw = ((w - gap * (per as f32 - 1.0)) / per.max(1) as f32).min(60.0);
    let sh = sw * 1.4;
    let btn_h = 46.0;
    let foot = if wide { page.bottom() - 8.0 } else { page.bottom() - 10.0 - btn_h - 12.0 };
    let sy = foot - rows as f32 * sh - (rows as f32 - 1.0) * gap;
    let sx = page.center().x - (sw * per as f32 + gap * (per as f32 - 1.0)) / 2.0;
    let slots = (0..n)
        .map(|k| {
            Rect::from_min_size(
                pos2(sx + (k % per) as f32 * (sw + gap), sy + (k / per) as f32 * (sh + gap)),
                vec2(sw, sh),
            )
        })
        .collect();
    let col_w = if wide { 170.0 } else { 0.0 };
    let stage =
        Rect::from_min_max(pos2(x0, page.top() + 4.0), pos2(x1 - col_w - if wide { 10.0 } else { 0.0 }, sy - 24.0));
    let ph = stage.height() * 0.9;
    let pw = (ph * 0.62).min(stage.width() * 0.7);
    let pack = Rect::from_center_size(stage.center(), vec2(pw, pw / 0.62));
    let sw2 = stage.width();
    let bh = (stage.height() * 0.94).min(sw2 * 0.55 * 1.4);
    let bw = bh / 1.4;
    let big = Rect::from_center_size(pos2(stage.right() - bw / 2.0 - sw2 * 0.04, stage.center().y), vec2(bw, bh));
    let kh = bh * 0.6;
    let kw = kh / 1.4;
    let stack =
        Rect::from_center_size(pos2(stage.left() + (big.left() - stage.left()) / 2.0, stage.center().y), vec2(kw, kh));
    let (nb, sb) = if wide {
        let bx = x1 - col_w;
        (
            Rect::from_min_size(pos2(bx, stage.center().y + 4.0), vec2(col_w, btn_h)),
            Rect::from_min_size(pos2(bx, stage.center().y - btn_h - 4.0), vec2(col_w, btn_h)),
        )
    } else {
        let bw = (w - 8.0) / 2.0;
        (
            Rect::from_min_size(pos2(x0 + bw + 8.0, page.bottom() - 10.0 - btn_h), vec2(bw, btn_h)),
            Rect::from_min_size(pos2(x0, page.bottom() - 10.0 - btn_h), vec2(bw, btn_h)),
        )
    };
    Lay { stage, pack, stack, big, slots, nb, sb, best_x: stage.left(), best_w: big.left() - stage.left() - 10.0 }
}

impl App {
    /// The cards of the pack on show, in the order they come off the stack.
    pub(super) fn pack_cards(&self) -> Vec<usize> {
        let Some(l) = &self.lg.run else { return vec![] };
        self.lg.show.get(self.lg.at).and_then(|&k| l.opened.get(k)).map(|r| r.cards()).unwrap_or_default()
    }
    fn pack_done(&self, now: f64) -> bool {
        let n = self.pack_cards().len();
        let a = &self.lg.pk;
        a.rip == Rip::Open && a.shown >= n && now - a.t_flip >= FLIP_SECS
    }
    /// Rip the pack open (from a finished drag, a click or the keyboard).
    pub(super) fn pack_tear(&mut self, now: f64) {
        let a = &mut self.lg.pk;
        if a.rip != Rip::Sealed {
            return;
        }
        a.rip = Rip::Tearing;
        a.t_rip = now;
        a.tear = 1.0;
        a.dragging = false;
        self.sound.play(Sfx::PackTear);
    }
    /// Thumb the next card off the stack (or open the pack first).
    pub(super) fn pack_flip(&mut self, now: f64) {
        let n = self.pack_cards().len();
        match self.lg.pk.rip {
            Rip::Sealed => return self.pack_tear(now),
            // a click while it's still opening: straight to the stack
            Rip::Tearing => {
                self.lg.pk.rip = Rip::Open;
                return;
            }
            Rip::Open => {}
        }
        let a = &mut self.lg.pk;
        if a.shown >= n {
            return;
        }
        let k = a.shown;
        a.shown += 1;
        a.t_flip = now;
        let cards = self.pack_cards();
        let c = cd(cards[k]);
        let foil = k + 1 == n && n == 13;
        let chime = match c.rarity.as_str() {
            "Epic" => Some(Sfx::RevealEpic),
            "Rare" => Some(Sfx::RevealRare),
            _ if foil => Some(Sfx::RevealFoil),
            _ => None,
        };
        if let Some(s) = chime {
            self.lg.pk.sounds.push((now + FLIP_SECS * 0.5, s));
        }
        self.sound.play(Sfx::CardFlip);
    }
    pub(super) fn pack_reveal_all(&mut self, now: f64) {
        if self.lg.pk.rip == Rip::Sealed {
            self.pack_tear(now);
        }
        self.lg.pk.auto = true;
    }
    /// Space / Enter on the pack screen: tear, flip, then on to the next pack.
    pub(super) fn pack_key(&mut self, now: f64) {
        if self.pack_done(now) {
            self.on_league_btn(Btn::LgNext, now);
        } else {
            self.pack_flip(now);
        }
    }
    /// Every frame on the pack screen: finish the opening, run Reveal all, play sounds that are due.
    pub(super) fn pack_tick(&mut self, now: f64) {
        if self.lg.view != View::Packs {
            self.lg.pk.sounds.clear();
            return;
        }
        let n = self.pack_cards().len();
        // screenshots of the motion: RB_PACK_DEMO=t tears the pack at t seconds, then reveals it all
        if let Some(t0) = std::env::var("RB_PACK_DEMO").ok().and_then(|v| v.parse::<f64>().ok()) {
            if now >= t0 && self.lg.pk.rip == Rip::Sealed {
                self.pack_tear(now);
            }
            if now >= t0 + TEAR_SECS + 0.2 && !self.lg.pk.auto && self.lg.pk.shown == 0 {
                self.pack_reveal_all(now);
            }
        }
        if self.lg.pk.rip == Rip::Tearing && now - self.lg.pk.t_rip >= TEAR_SECS {
            self.lg.pk.rip = Rip::Open;
        }
        if self.lg.pk.rip == Rip::Open && self.lg.pk.auto {
            let a = &self.lg.pk;
            if a.shown >= n {
                self.lg.pk.auto = false;
            } else {
                // a beat longer after a Rare or an Epic, to see it land
                let cards = self.pack_cards();
                let wait = if a.shown == 0 {
                    0.0
                } else if matches!(cd(cards[a.shown - 1]).rarity.as_str(), "Rare" | "Epic") {
                    0.9
                } else {
                    0.24
                };
                if now - a.t_flip >= wait {
                    self.pack_flip(now);
                }
            }
        }
        let due: Vec<Sfx> = self.lg.pk.sounds.iter().filter(|x| x.0 <= now).map(|x| x.1).collect();
        self.lg.pk.sounds.retain(|x| x.0 > now);
        for s in due {
            self.sound.play(s);
        }
    }
    /// Dragging across the sealed pack tears it.
    pub(super) fn pack_drag(
        &mut self,
        ctx: &egui::Context,
        resp: &egui::Response,
        pointer: Option<Pos2>,
        fr: &Frame,
        now: f64,
    ) {
        if self.lg.view != View::Packs || self.lg.pk.rip != Rip::Sealed {
            return;
        }
        if resp.drag_started() {
            let origin = ctx.input(|i| i.pointer.press_origin());
            if let Some(o) = origin {
                if let Some(h) = fr.hits.iter().find(|h| h.1 == Hit::Btn(Btn::LgTear) && h.0.contains(o)) {
                    let a = &mut self.lg.pk;
                    a.dragging = true;
                    a.drag_from = o.x;
                    a.drag_w = h.0.width();
                }
            }
        }
        // (a scene's drag has no width: it stays where it was put)
        if self.lg.pk.dragging && self.lg.pk.drag_w > 0.0 {
            if let Some(pos) = pointer {
                let a = &mut self.lg.pk;
                a.tear = ((pos.x - a.drag_from) / (a.drag_w * 0.8)).clamp(0.0, 1.0);
            }
            if resp.drag_stopped() || !ctx.input(|i| i.pointer.primary_down()) {
                self.lg.pk.dragging = false;
                if self.lg.pk.tear >= TEAR_AT {
                    self.pack_tear(now);
                } else {
                    self.lg.pk.tear = 0.0;
                }
            }
        }
    }

    // ------------------------------------------------------------------ drawing
    pub(super) fn draw_pack_opening(&self, p: &Painter, full: Rect, now: f64, fr: &mut Frame) {
        let hov = |h: Hit| self.cur_hover == Some(h);
        let Some(l) = &self.lg.run else { return };
        let Some(&pk) = self.lg.show.get(self.lg.at) else { return };
        let Some(rec) = l.opened.get(pk) else { return };
        let cards = rec.cards();
        let n = cards.len();
        let count = self.lg.show.len();
        let start = rec.why != "Prize";
        let name = rb_engine::sealed::set_name(&rec.set);
        let sub = if count > 1 { format!("Pack {} of {count} · {name}", self.lg.at + 1) } else { name.to_string() };
        let phone = self.form.phone();
        let touch = super::phone::touch();
        let ly = if phone {
            let (_row, bd) =
                self.ph_head(p, full, Some(Btn::LgBack), if start { "Starting Pool" } else { "Prize Pack" }, fr);
            text_rot(
                p,
                pos2(bd.left() + super::phone::PAD, bd.top() + 14.0),
                Align2::LEFT_CENTER,
                &sub,
                body(12.5),
                DIM,
                0.0,
            );
            lay_phone(
                Rect::from_min_max(pos2(bd.left(), bd.top() + 26.0), bd.max),
                n,
                self.form == super::phone::Form::Wide,
            )
        } else {
            self.lg_bar(p, full, if start { "Your starting pool" } else { "Prize pack" }, &sub, fr);
            lay(full, n)
        };
        let a = &self.lg.pk;
        let done = self.pack_done(now);
        let foil_at = if n == 13 { Some(12) } else { None };
        // ---------------- the sealed pack, and the stack rising out of it
        match a.rip {
            Rip::Sealed => {
                let h = hov(Hit::Btn(Btn::LgTear)) && !a.dragging;
                let wob = if h { (now * 9.0).sin() as f32 * 0.012 } else { 0.0 };
                let lift = if h { -6.0 } else { 0.0 };
                draw_pack(p, ly.pack.translate(vec2(0.0, lift)), &rec.set, name, a.tear, None, 1.0, wob, now);
                fr.hits.push((ly.pack, Hit::Btn(Btn::LgTear), false));
                // the hint: chevrons running across the top
                if !a.dragging {
                    let y = ly.pack.top() + ly.pack.height() * 0.055 + lift;
                    for k in 0..3 {
                        let ph = ((now * 1.3) as f32 + k as f32 / 3.0).fract();
                        let x = ly.pack.left() + 20.0 + ph * (ly.pack.width() - 40.0);
                        let al = (ph * PI).sin();
                        text_rot(p, pos2(x, y), Align2::CENTER_CENTER, "›", display(30.0), alpha(TXT, 0.85 * al), 0.0);
                    }
                }
                label(
                    p,
                    pos2(ly.pack.center().x, ly.pack.bottom() + 22.0),
                    Align2::CENTER_CENTER,
                    if a.dragging {
                        "Keep going…"
                    } else if touch {
                        "Swipe across the top to tear it · or tap"
                    } else {
                        "Drag across the top to tear it open · or click"
                    },
                    11.0,
                    if a.dragging { GOLD2 } else { DIM },
                );
            }
            Rip::Tearing => {
                let t = ((now - a.t_rip) / TEAR_SECS).clamp(0.0, 1.0) as f32;
                // the stack comes up out of the pack, then slides over to its place
                let up = ease_out((t - 0.15) / 0.6);
                let rise = Rect::from_center_size(
                    ly.pack.center() + vec2(0.0, ly.pack.height() * (0.18 - 0.42 * up)),
                    ly.stack.size(),
                );
                let to = ease_out((t - 0.72) / 0.28);
                let r = lerp_rect(rise, ly.stack, to);
                for j in (0..4).rev() {
                    card_back(p, r.translate(vec2(j as f32 * 3.0, -(j as f32) * 3.0)), 0.0);
                }
                let body_t = ease_out((t - 0.18) / 0.55);
                draw_pack(
                    p,
                    ly.pack.translate(vec2(0.0, body_t * ly.pack.height() * 0.7)),
                    &rec.set,
                    name,
                    1.0,
                    Some(ease_out(t / 0.45)),
                    1.0 - body_t,
                    0.0,
                    now,
                );
            }
            Rip::Open => {}
        }
        // ---------------- open: the stack, the card in hand, the row filling up
        if a.rip == Rip::Open {
            let left = n - a.shown.min(n);
            let flipping = a.shown > 0 && now - a.t_flip < FLIP_SECS;
            let u = ((now - a.t_flip) / FLIP_SECS).clamp(0.0, 1.0) as f32;
            // the row: cards already seen; the one leaving the big spot slides down to its slot
            let moving_down = a.shown >= 2 && now - a.t_flip < 0.32;
            for (k, sr) in ly.slots.iter().enumerate() {
                let in_row = k + 1 < a.shown || (done && k < n);
                if !in_row || (moving_down && k + 2 == a.shown) {
                    p.rect_stroke(sr.shrink(1.0), 4.0, Stroke::new(1.0, alpha(LINE, 0.9)), egui::StrokeKind::Inside);
                    continue;
                }
                let c = cd(cards[k]);
                let h = hov(Hit::Cat(cards[k]));
                cat_face_code(
                    p,
                    *sr,
                    c,
                    &c.key,
                    CardLook {
                        glow: if h { Some(GOLD) } else { hint(c, Some(k) == foil_at, now).map(|x| alpha(x, 0.8)) },
                        ..Default::default()
                    },
                );
                fr.hits.push((*sr, Hit::Cat(cards[k]), false));
            }
            if moving_down {
                let k = a.shown - 2;
                let t = ease_out(((now - a.t_flip) / 0.32) as f32);
                let r = lerp_rect(ly.big, ly.slots[k], t);
                let c = cd(cards[k]);
                cat_face_code(p, r, c, &c.key, CardLook::default());
            }
            // the stack
            let vis = left.min(6);
            for j in (0..vis).rev() {
                let r = ly.stack.translate(vec2(j as f32 * 3.0, -(j as f32) * 3.0));
                if j == 0 {
                    let k = a.shown;
                    let c = cd(cards[k]);
                    if let Some(gc) = hint(c, Some(k) == foil_at, now) {
                        let pulse = 0.75 + 0.25 * (now * 3.0).sin() as f32;
                        glow(p, r, 9.0, 0.0, gc, 22.0, pulse);
                    }
                }
                card_back(p, r, 0.0);
            }
            if left > 0 {
                label(
                    p,
                    pos2(ly.stack.center().x, ly.stack.bottom() + 22.0),
                    Align2::CENTER_CENTER,
                    &if touch { format!("{left} left · tap") } else { format!("{left} left · click or press Space") },
                    10.5,
                    DIM,
                );
            }
            // the card in hand: flying from the stack and turning over, then big with its rarity's light
            let big_card = if done {
                match self.cur_hover {
                    Some(Hit::Cat(i)) => Some((i, cards.iter().position(|&x| x == i).unwrap_or(0))),
                    _ => cards.last().map(|&i| (i, n - 1)),
                }
            } else if a.shown > 0 {
                Some((cards[a.shown - 1], a.shown - 1))
            } else {
                None
            };
            if let Some((i, k)) = big_card {
                let c = cd(i);
                let foil = Some(k) == foil_at;
                if flipping && !done {
                    let r = lerp_rect(ly.stack, ly.big, ease_out(u));
                    let sx = (u * PI).cos().abs().max(0.03);
                    let r = Rect::from_center_size(r.center(), vec2(r.width() * sx, r.height()));
                    if u < 0.5 {
                        if let Some(gc) = hint(c, foil, now) {
                            glow(p, r, 9.0, 0.0, gc, 22.0, 1.0);
                        }
                        card_back(p, r, 0.0);
                    } else {
                        cat_face_code(p, r, c, &c.key, CardLook::default());
                    }
                } else {
                    let since = if done { 9.0 } else { (now - a.t_flip - FLIP_SECS * 0.5) as f32 };
                    light_behind(p, ly.big, c, foil, now, since);
                    cat_face_code(p, ly.big, c, &c.key, CardLook::default());
                    if foil {
                        shimmer(p, ly.big, now);
                    }
                    let tag = if foil { format!("{} · foil", c.rarity) } else { c.rarity.clone() };
                    let col = match c.rarity.as_str() {
                        "Epic" => EPIC,
                        "Rare" => GOLD2,
                        "Uncommon" => SILVER,
                        _ => BRONZE,
                    };
                    label(p, pos2(ly.big.center().x, ly.big.bottom() + 14.0), Align2::CENTER_CENTER, &tag, 11.0, col);
                    fr.hits.push((ly.big, Hit::Cat(i), false));
                }
            }
            // a click anywhere on the stage flips the next card
            if !done {
                fr.hits.insert(0, (ly.stage, Hit::Btn(Btn::LgFlip), false));
            }
            // what this pack had, once it's all out
            if done {
                let rares: Vec<String> = cards
                    .iter()
                    .enumerate()
                    .filter(|(k, &i)| Some(*k) != foil_at && matches!(cd(i).rarity.as_str(), "Rare" | "Epic"))
                    .map(|(_, &i)| format!("{} ({})", cd(i).full, cd(i).rarity))
                    .collect();
                let mut y = ly.stack.top();
                label(p, pos2(ly.best_x, y), Align2::LEFT_CENTER, "Best in this pack", 10.5, DIM);
                y += 22.0;
                for s in rares.iter().take(4) {
                    let h = text_wrap(
                        p,
                        pos2(ly.best_x, y),
                        ly.best_w,
                        s,
                        body(if phone { 12.5 } else { 14.0 }),
                        if s.ends_with("(Epic)") { EPIC } else { GOLD2 },
                        0.0,
                        ly.stack.center(),
                    );
                    y += h + 6.0;
                }
                if let Some(f) = foil_at {
                    let c = cd(cards[f]);
                    text_wrap(
                        p,
                        pos2(ly.best_x, y + 4.0),
                        ly.best_w,
                        &format!("Foil: {} ({})", c.full, c.rarity),
                        body(if phone { 12.5 } else { 14.0 }),
                        TXT,
                        0.0,
                        ly.stack.center(),
                    );
                }
            }
        }
        // ---------------- buttons
        let more = self.lg.at + 1 < count;
        let (nb, sb) = (ly.nb, ly.sb);
        let skip_lab = if start {
            if phone {
                "Open All"
            } else {
                "OPEN ALL PACKS"
            }
        } else {
            "SKIP"
        };
        if done {
            let next_lab = if more {
                "NEXT PACK"
            } else if self.lg.then == View::Build {
                if phone {
                    "Build Deck"
                } else {
                    "BUILD YOUR DECK"
                }
            } else if phone {
                "Next Prize"
            } else {
                "NEXT PRIZE PACK"
            };
            button_look(p, nb, next_lab, accent(), ON_ACCENT, hov(Hit::Btn(Btn::LgNext)), true, 0.0);
            fr.hits.push((nb, Hit::Btn(Btn::LgNext), false));
            if more {
                button_look(p, sb, skip_lab, slate(), TXT, hov(Hit::Btn(Btn::LgAll)), true, 0.0);
                fr.hits.push((sb, Hit::Btn(Btn::LgAll), false));
                fr.tip(sb, "Open the rest at once and go to your pool.");
            }
        } else {
            let auto = a.auto;
            button_look(
                p,
                nb,
                if auto { "REVEALING…" } else { "REVEAL ALL" },
                slate(),
                TXT,
                hov(Hit::Btn(Btn::LgRevealAll)),
                !auto,
                0.0,
            );
            if !auto {
                fr.hits.push((nb, Hit::Btn(Btn::LgRevealAll), false));
            }
            if more || start {
                button_look(p, sb, skip_lab, slate(), TXT, hov(Hit::Btn(Btn::LgAll)), true, 0.0);
                fr.hits.push((sb, Hit::Btn(Btn::LgAll), false));
                fr.tip(
                    sb,
                    if start { "Open the rest at once and go to your pool." } else { "Skip to the end of this pack." },
                );
            }
        }
    }
}

/// A booster: foil wrapper in the set's colour, crimped ends, the set's code and name. `tear` is how
/// far the top strip has come away; `fly` (0..1) sends it off once torn; `body_a` fades the rest.
fn draw_pack(
    p: &Painter,
    r: Rect,
    code: &str,
    name: &str,
    tear: f32,
    fly: Option<f32>,
    body_a: f32,
    wob: f32,
    now: f64,
) {
    let col = set_col(code);
    let s = r.width() / 320.0;
    let line_y = r.top() + r.height() * 0.11;
    let body = Rect::from_min_max(pos2(r.left(), line_y), r.max);
    let strip = Rect::from_min_max(r.min, pos2(r.right(), line_y));
    let c = r.center();
    let tp = |q: Pos2| rot(q, c, wob);
    if body_a > 0.01 {
        let ba = body_a;
        shadow(p, body, 6.0, wob, ba);
        grad_rr(p, body, 6.0 * s, wob, alpha(mix(col, Color32::WHITE, 0.18), ba), alpha(mix(col, BG0, 0.55), ba));
        // the foil's sheen sliding across
        let bp = p.with_clip_rect(body.intersect(p.clip_rect()));
        let x = body.left() + (((now * 0.32) % 1.7) as f32 - 0.35) * body.width();
        let band = [
            pos2(x, body.top()),
            pos2(x + 40.0 * s, body.top()),
            pos2(x - 60.0 * s, body.bottom()),
            pos2(x - 100.0 * s, body.bottom()),
        ]
        .map(tp)
        .to_vec();
        bp.add(egui::Shape::convex_polygon(band, alpha(Color32::WHITE, 0.10 * ba), Stroke::NONE));
        // emblem and type
        let ec = tp(pos2(c.x, body.top() + body.height() * 0.36));
        for k in 0..3 {
            p.circle_stroke(
                ec,
                r.width() * (0.16 + k as f32 * 0.07),
                Stroke::new(1.6 * s, alpha(GOLD2, (0.45 - k as f32 * 0.12) * ba)),
            );
        }
        let d = [vec2(0.0, -26.0), vec2(18.0, 0.0), vec2(0.0, 26.0), vec2(-18.0, 0.0)].map(|v| ec + v * s).to_vec();
        p.add(egui::Shape::convex_polygon(d, alpha(GOLD2, 0.6 * ba), Stroke::NONE));
        text_rot(
            p,
            tp(pos2(c.x, body.top() + body.height() * 0.62)),
            Align2::CENTER_CENTER,
            code,
            display(72.0 * s),
            alpha(Color32::WHITE, ba),
            wob,
        );
        text_rot(
            p,
            tp(pos2(c.x, body.top() + body.height() * 0.73)),
            Align2::CENTER_CENTER,
            name,
            bold(22.0 * s),
            alpha(TXT, ba),
            wob,
        );
        label(
            p,
            tp(pos2(c.x, body.top() + 26.0 * s)),
            Align2::CENTER_CENTER,
            "Riftbound",
            11.0 * s,
            alpha(GOLD2, 0.9 * ba),
        );
        label(
            p,
            tp(pos2(c.x, body.bottom() - 40.0 * s)),
            Align2::CENTER_CENTER,
            "Booster · 13 cards",
            9.5 * s,
            alpha(TXT, 0.75 * ba),
        );
        // crimped bottom edge
        for k in 0..((r.width() / (7.0 * s)) as usize) {
            let x = r.left() + 4.0 * s + k as f32 * 7.0 * s;
            p.line_segment(
                [tp(pos2(x, r.bottom() - 16.0 * s)), tp(pos2(x, r.bottom() - 3.0 * s))],
                Stroke::new(1.2 * s, alpha(Color32::BLACK, 0.3 * ba)),
            );
        }
        outline_rr(p, body, 6.0 * s, wob, Stroke::new(1.2, alpha(mix(col, Color32::WHITE, 0.4), 0.7 * ba)));
        // the rip running along the line so far
        if tear > 0.0 && fly.is_none() {
            let x1 = r.left() + tear * r.width();
            let mut pts = vec![];
            let mut x = r.left();
            let mut up = false;
            while x < x1 {
                pts.push(tp(pos2(x, line_y + if up { -3.0 } else { 3.0 } * s)));
                x += 6.0 * s;
                up = !up;
            }
            pts.push(tp(pos2(x1, line_y)));
            if pts.len() > 1 {
                p.add(egui::Shape::line(pts, Stroke::new(2.0 * s, alpha(Color32::WHITE, 0.85))));
            }
        }
    }
    // the top strip: lifts from the left as it tears (pivoting on its right end), then flies off
    let (ang, off, sa) = match fly {
        None => (tear * 0.22 + wob, vec2(0.0, -tear * 8.0), 1.0),
        Some(k) => (0.22 + k * 1.1, vec2(k * 180.0, -k * 300.0), 1.0 - k),
    };
    if sa > 0.01 {
        let pivot = strip.right_bottom();
        let sc = pivot + (rot(strip.center(), pivot, ang) - pivot) + off;
        let sr = Rect::from_center_size(sc, strip.size());
        grad_rr(
            p,
            sr,
            5.0 * s,
            ang,
            alpha(mix(col, Color32::WHITE, 0.3), sa),
            alpha(mix(col, Color32::WHITE, 0.1), sa),
        );
        for k in 0..((r.width() / (7.0 * s)) as usize) {
            let x = sr.left() + 4.0 * s + k as f32 * 7.0 * s;
            let (a1, a2) = (rot(pos2(x, sr.top() + 3.0 * s), sc, ang), rot(pos2(x, sr.top() + 14.0 * s), sc, ang));
            p.line_segment([a1, a2], Stroke::new(1.2 * s, alpha(Color32::BLACK, 0.3 * sa)));
        }
    }
}

/// The light behind a revealed card: rays and a glow for an Epic, a warm glow for a Rare,
/// a burst of sparks right after either turns up.
fn light_behind(p: &Painter, r: Rect, c: &CardData, foil: bool, now: f64, since: f32) {
    let (col, rays, strength) = match c.rarity.as_str() {
        "Epic" => (EPIC, 14, 1.0),
        "Rare" => (GOLD2, 10, 0.6),
        _ if foil => (Color32::from_rgb(170, 220, 255), 0, 0.5),
        _ => return,
    };
    let cen = r.center();
    if rays > 0 {
        let len = r.height() * 0.95;
        let spin = (now * if rays > 10 { 0.25 } else { 0.15 }) as f32;
        for k in 0..rays {
            let a0 = spin + k as f32 * TAU / rays as f32;
            let w = 0.09;
            let pts = vec![
                cen,
                cen + vec2((a0 - w).cos(), (a0 - w).sin()) * len,
                cen + vec2((a0 + w).cos(), (a0 + w).sin()) * len,
            ];
            p.add(egui::Shape::convex_polygon(pts, alpha(col, 0.10 * strength), Stroke::NONE));
        }
    }
    let pulse = 0.8 + 0.2 * (now * 2.5).sin() as f32;
    glow(p, r, 10.0, 0.0, col, 30.0, strength * pulse);
    // sparks for the first moment
    if (0.0..0.9).contains(&since) && rays > 0 {
        let t = since / 0.9;
        for k in 0..28 {
            let a = k as f32 * TAU / 28.0 + (k * 37 % 11) as f32 * 0.05;
            let d = (0.3 + 0.7 * ease_out(t)) * r.height() * (0.45 + (k * 13 % 7) as f32 * 0.04);
            p.circle_filled(cen + vec2(a.cos(), a.sin()) * d, 2.5 * (1.0 - t) + 0.5, alpha(col, 1.0 - t));
        }
    }
}

/// A band of light sweeping over a foil card.
fn shimmer(p: &Painter, r: Rect, now: f64) {
    let cp = p.with_clip_rect(r.shrink(2.0).intersect(p.clip_rect()));
    let t = ((now * 0.45) % 1.0) as f32;
    let x = r.left() - r.width() * 0.6 + t * r.width() * 2.2;
    for (k, (w, a)) in [(26.0, 0.10), (12.0, 0.16), (4.0, 0.22)].iter().enumerate() {
        let tint = [Color32::from_rgb(150, 230, 255), Color32::from_rgb(255, 170, 240), Color32::WHITE][k];
        let pts = vec![
            pos2(x - w, r.top()),
            pos2(x + w, r.top()),
            pos2(x + w - r.height() * 0.45, r.bottom()),
            pos2(x - w - r.height() * 0.45, r.bottom()),
        ];
        cp.add(egui::Shape::convex_polygon(pts, alpha(tint, *a), Stroke::NONE));
    }
}
