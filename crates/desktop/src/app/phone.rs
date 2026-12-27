//! The phone: layouts for an iPhone held upright (`Form::Tall`) or sideways (`Form::Wide`), and touch.
//!
//! Every screen draws into a rect; on a phone that rect is the safe area (under the status bar and
//! Dynamic Island, above the home bar) minus the section bar: a tab bar along the bottom when upright,
//! a rail down the left when sideways. Screens with a phone layout check `self.form` and draw it.
//!
//! Touch: a tap is a click; holding a finger still shows what hovering shows on desktop (a card large,
//! a button's help) and doesn't click when it lifts; dragging a page scrolls it, with a fling; a tap
//! that lands just outside a small button still finds it.
//!
//! Testing on desktop: `RB_WINDOW=393x852` (or `852x393`) opens a phone-sized window, `RB_TOUCH=1` makes
//! the mouse act like a finger, and `RB_SAFE=top,right,bottom,left` adds the iPhone's insets
//! (e.g. `59,0,34,0` upright, `0,59,21,59` sideways).

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Form {
    #[default]
    Desktop,
    Tall,
    Wide,
}
impl Form {
    pub(super) fn phone(self) -> bool {
        self != Form::Desktop
    }
}

/// Phone layouts below the desktop's smallest window (1120 x 740), with room to spare.
pub(super) fn form_of(r: Rect) -> Form {
    if r.width() >= 1000.0 && r.height() >= 640.0 {
        Form::Desktop
    } else if r.height() >= r.width() {
        Form::Tall
    } else {
        Form::Wide
    }
}

// (per thread: the UI runs on one thread, and tests that drive their own apps side by side each
// get their own)
thread_local! { static TOUCH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
/// Fingers, not a mouse: on iPhone, or `RB_TOUCH=1`, or once a touch has been seen.
pub(super) fn touch() -> bool {
    TOUCH.with(|t| t.get())
}
pub(super) fn set_touch(on: bool) {
    TOUCH.with(|t| t.set(on));
}

/// The area safe for content, inside the window.
pub(super) fn safe(ctx: &egui::Context, full: Rect) -> Rect {
    let mut r = ctx.content_rect().intersect(full);
    if !r.is_positive() {
        r = full;
    }
    if let Ok(v) = std::env::var("RB_SAFE") {
        let n: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if n.len() == 4 {
            r = Rect::from_min_max(pos2(r.left() + n[3], r.top() + n[0]), pos2(r.right() - n[1], r.bottom() - n[2]));
        }
    }
    r
}

/// The topmost thing under a point. With fingers, a point just outside a small target still finds
/// it (the nearest within 12 points), so buttons are easier to hit than they look.
pub(super) fn pick(pos: Pos2, hits: &[(Rect, Hit, bool)]) -> Option<Hit> {
    let modal = hits.iter().any(|h| h.2);
    let ok = |m: bool| !modal || m;
    if let Some(h) = hits.iter().rev().find(|(r, _, m)| r.contains(pos) && ok(*m)) {
        return Some(h.1);
    }
    if !touch() {
        return None;
    }
    hits.iter()
        .rev()
        .filter(|(r, _, m)| ok(*m) && r.is_positive() && r.width().is_finite())
        .map(|(r, h, _)| (r.distance_to_pos(pos), *h))
        .filter(|(d, _)| *d <= 12.0)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|x| x.1)
}

pub(super) const TAB_H: f32 = 56.0;
pub(super) const RAIL_W: f32 = 78.0;
pub(super) const HEAD: f32 = 48.0;
pub(super) const PAD: f32 = 14.0;

/// Phone-only state.
#[derive(Default)]
pub(super) struct PhoneUi {
    /// the More sheet over the tab bar (upright)
    pub more: bool,
    /// page scroll by page, how far each can go, and the fling going on
    pub scroll: HashMap<u16, f32>,
    pub vel: f32,
    pub fling: Option<u16>,
    /// the deck library's open deck (the list is the page; a deck opens over it)
    pub deck_open: bool,
    /// a screen's sub-tab (builder: cards / deck; theorycraft: setup / the steps; league builder: pool / deck)
    pub sub: u8,
    /// the board's menu drawer (log, chat, rules, leave)
    pub drawer: bool,
    /// the screen last drawn, and when the screen changed (pages fade in, as a game's do)
    pub seen: Option<(Screen, bool, u8)>,
    pub trans: f64,
    /// Home's open settings picker: 0 none, 1 opponent, 2 AI level, 3 who goes first, 4 format
    pub sheet: u8,
}

/// Page ids for scrolling.
pub(super) mod pg {
    pub const DECKS: u16 = 2;
    pub const DECK: u16 = 3;
    pub const LEAGUE: u16 = 4;
    pub const REPLAYS: u16 = 5;
    pub const STATS: u16 = 6;
    pub const UPGRADE: u16 = 24;
    pub const FRIENDS: u16 = 7;
    pub const THEORY: u16 = 8;
    pub const TABLE: u16 = 9;
    pub const META: u16 = 10;
    pub const TOP: u16 = 11;
    pub const BUILD_CARDS: u16 = 12;
    pub const BUILD_DECK: u16 = 13;
    pub const LG_POOL: u16 = 14;
    pub const LG_DECK: u16 = 15;
    pub const PRIZE: u16 = 16;
    pub const SETUP: u16 = 17;
    pub const SIDE: u16 = 18;
    pub const PUZZLES: u16 = 22;
    /// a prompt's cards, when there are too many to fit (also on desktop)
    pub const PROMPT: u16 = 23;
}

/// The tabs along the bottom when upright, Play raised in the middle as in a card game's lobby;
/// More holds the rest.
const TALL_TABS: [(Option<Tab>, &str); 5] = [
    (Some(Tab::Decks), "Decks"),
    (Some(Tab::Puzzles), "Puzzles"),
    (Some(Tab::Play), "Play"),
    (Some(Tab::League), "League"),
    (None, "More"),
];
const MORE: [Tab; 4] = [Tab::Replays, Tab::Theory, Tab::Stats, Tab::Friends];
/// The bar's ground (also under the home indicator).
const BAR_TOP: Color32 = Color32::from_rgb(34, 36, 42);
const BAR_BOT: Color32 = Color32::from_rgb(10, 11, 14);

impl App {
    /// The page under the phone's section bar.
    pub(super) fn phone_page(&self, safe: Rect) -> Rect {
        match self.form {
            Form::Tall => Rect::from_min_max(safe.min, pos2(safe.right(), safe.bottom() - TAB_H)),
            _ => Rect::from_min_max(pos2(safe.left() + RAIL_W, safe.top()), safe.max),
        }
    }

    /// The phone's section bar: a game's tab bar along the bottom (upright: Play a raised gold
    /// medallion in the middle) or a rail of icons down the left (sideways). `view` is the whole
    /// screen, so the bar's ground runs under the home bar / to the edge.
    pub(super) fn draw_phone_nav(&self, p: &Painter, view: Rect, safe: Rect, cur: Tab, now: f64, fr: &mut Frame) {
        let dot = |t: Tab| -> Option<Color32> {
            match t {
                Tab::League if self.lg.run.as_ref().is_some_and(|l| !l.over()) => Some(ME),
                Tab::Theory if self.theory.as_ref().is_some_and(|t| t.running()) => {
                    Some(alpha(ME, 0.55 + 0.45 * ((now * 3.0).sin() as f32).abs()))
                }
                Tab::Puzzles if self.daily_open() => Some(ACCENT),
                _ => None,
            }
        };
        // one tab: an icon (lit, with a glow under it, when it's where you are) and its name
        let item =
            |fr: &mut Frame, r: Rect, name: &str, glyph: Glyph, on: bool, b: Btn, dot: Option<Color32>, small: bool| {
                let down = pressed(r);
                let col = if on {
                    GOLD2
                } else if down {
                    TXT
                } else {
                    DIM
                };
                let c = pos2(r.center().x, r.top() + r.height() * if small { 0.4 } else { 0.38 })
                    + vec2(0.0, if down { 1.5 } else { 0.0 });
                if on {
                    for k in 0..6 {
                        p.circle_filled(c, 22.0 - k as f32 * 3.0, alpha(GOLD, 0.035));
                    }
                    p.line_segment(
                        [pos2(c.x - 12.0, r.bottom() - 3.0), pos2(c.x + 12.0, r.bottom() - 3.0)],
                        Stroke::new(2.5, GOLD),
                    );
                }
                draw_glyph(p, c, glyph, col);
                if let Some(d) = dot {
                    p.circle_filled(c + vec2(13.0, -10.0), 4.5, BAR_BOT);
                    p.circle_filled(c + vec2(13.0, -10.0), 3.5, d);
                }
                if !small || r.height() >= 40.0 {
                    text_rot(
                        p,
                        pos2(r.center().x, r.top() + r.height() * 0.8),
                        Align2::CENTER_CENTER,
                        name,
                        ui_font(if r.height() < 48.0 { 10.0 } else { 11.0 }),
                        col,
                        0.0,
                    );
                }
                fr.hits.push((r, Hit::Btn(b), false));
            };
        match self.form {
            Form::Tall => {
                let bar = Rect::from_min_max(pos2(view.left(), safe.bottom() - TAB_H), view.max);
                grad_rr(p, bar, 0.0, 0.0, BAR_TOP, BAR_BOT);
                // a gold rim along the top, lifted in the middle around Play
                p.line_segment([bar.left_top(), bar.right_top()], Stroke::new(1.5, alpha(GOLD, 0.65)));
                p.line_segment(
                    [bar.left_top() + vec2(0.0, 2.5), bar.right_top() + vec2(0.0, 2.5)],
                    Stroke::new(1.0, alpha(Color32::BLACK, 0.5)),
                );
                let w = safe.width() / TALL_TABS.len() as f32;
                for (j, (t, name)) in TALL_TABS.iter().enumerate() {
                    let r = Rect::from_min_size(pos2(safe.left() + j as f32 * w, bar.top()), vec2(w, TAB_H));
                    match t {
                        Some(Tab::Play) => self.play_medallion(p, r, cur == Tab::Play && !self.ph.more, now, fr),
                        Some(t) => item(
                            fr,
                            r,
                            name,
                            Glyph::Tab(*t),
                            *t == cur && !self.ph.more,
                            Btn::Nav(t.index()),
                            dot(*t),
                            false,
                        ),
                        None => item(
                            fr,
                            r,
                            name,
                            Glyph::More,
                            MORE.contains(&cur) || self.ph.more,
                            Btn::PhMore,
                            MORE.iter().find_map(|t| dot(*t)),
                            false,
                        ),
                    }
                }
                if self.ph.more {
                    self.draw_more_sheet(p, view, safe, cur, fr);
                }
            }
            _ => {
                let rail = Rect::from_min_max(view.min, pos2(safe.left() + RAIL_W, view.bottom()));
                grad_rr(p, rail, 0.0, 0.0, BAR_TOP, BAR_BOT);
                p.line_segment([rail.right_top(), rail.right_bottom()], Stroke::new(1.5, alpha(GOLD, 0.6)));
                let n = Tab::ALL.len() as f32 + 1.0;
                let h = ((safe.height() - 8.0) / n).min(56.0);
                let x0 = safe.left();
                for (j, t) in Tab::ALL.iter().enumerate() {
                    let r = Rect::from_min_size(pos2(x0, safe.top() + 4.0 + j as f32 * h), vec2(RAIL_W, h));
                    if *t == Tab::Play {
                        self.play_medallion(p, r, cur == Tab::Play, now, fr);
                        continue;
                    }
                    item(fr, r, t.short(), Glyph::Tab(*t), *t == cur, Btn::Nav(t.index()), dot(*t), true);
                }
                // sound, at the foot of the rail
                let sr = Rect::from_min_size(pos2(x0, safe.top() + 4.0 + Tab::ALL.len() as f32 * h), vec2(RAIL_W, h));
                self.sound_widget(p, pos2(sr.center().x + 20.0, sr.center().y - 13.0), false, fr);
            }
        }
    }

    /// Play in the section bar: a gold medallion with crossed swords, raised a little out of the
    /// tab bar, glowing when you're on it.
    fn play_medallion(&self, p: &Painter, r: Rect, on: bool, now: f64, fr: &mut Frame) {
        let b = Btn::Nav(Tab::Play.index());
        let down = pressed(r);
        let rad = (r.height() * 0.42).min(24.0).min(r.width() * 0.4);
        let tall = self.form == Form::Tall;
        let c = if tall { pos2(r.center().x, r.top() + 22.0 - 6.0) } else { r.center() }
            + vec2(0.0, if down { 1.5 } else { 0.0 });
        if on {
            let pulse = 0.5 + 0.5 * (now as f32 * 2.2).sin();
            for k in 0..7 {
                p.circle_filled(c, rad + 12.0 - k as f32 * 2.0, alpha(GOLD, 0.03 + 0.02 * pulse));
            }
        }
        p.circle_filled(c + vec2(0.0, 3.0), rad + 2.0, alpha(Color32::BLACK, 0.5));
        // a gold rim around a deep face; Play is the one warm thing in the bar
        p.circle_filled(c, rad + 3.0, if on { GOLD } else { GOLD_DK });
        let steps = 8;
        for i in 0..steps {
            let t = i as f32 / (steps - 1) as f32;
            p.circle_filled(
                c - vec2(0.0, rad * 0.3 * (1.0 - t)),
                rad * (1.0 - 0.1 * t),
                if on {
                    mix(Color32::from_rgb(255, 170, 70), Color32::from_rgb(196, 84, 10), t)
                } else {
                    mix(Color32::from_rgb(70, 62, 44), Color32::from_rgb(30, 26, 18), t)
                },
            );
        }
        p.circle_stroke(c, rad, Stroke::new(1.5, if on { GOLD2 } else { alpha(GOLD, 0.8) }));
        draw_glyph(p, c, Glyph::Swords, if on { ON_ACCENT } else { GOLD2 });
        if tall {
            text_rot(
                p,
                pos2(r.center().x, r.top() + r.height() * 0.8 + 1.0),
                Align2::CENTER_CENTER,
                "Play",
                ui_font(11.0),
                if on { GOLD2 } else { DIM },
                0.0,
            );
        }
        fr.hits.push((r.union(Rect::from_center_size(c, vec2(rad, rad) * 2.0)), Hit::Btn(b), false));
    }

    /// More (upright): a sheet rising from the tab bar with the other sections as big tiles, then
    /// sound and card art.
    fn draw_more_sheet(&self, p: &Painter, view: Rect, safe: Rect, cur: Tab, fr: &mut Frame) {
        let above = Rect::from_min_max(view.min, pos2(view.right(), safe.bottom() - TAB_H));
        p.rect_filled(above, 0.0, alpha(Color32::BLACK, 0.6));
        fr.hits.push((above, Hit::Btn(Btn::PhMore), true));
        let tile_h = 92.0;
        let h = 40.0 + 2.0 * tile_h + 10.0 + 182.0;
        let sheet = Rect::from_min_max(
            pos2(safe.left() + 6.0, safe.bottom() - TAB_H - h - 6.0),
            pos2(safe.right() - 6.0, safe.bottom() - TAB_H - 6.0),
        );
        panel(p, sheet, 16.0, GOLD_DK);
        // a grabber, and the title
        p.rect_filled(
            Rect::from_center_size(pos2(sheet.center().x, sheet.top() + 9.0), vec2(38.0, 4.0)),
            2.0,
            alpha(GOLD, 0.35),
        );
        text_rot(
            p,
            pos2(sheet.left() + 18.0, sheet.top() + 26.0),
            Align2::LEFT_CENTER,
            "More",
            display(19.0),
            GOLD2,
            0.0,
        );
        let gx = 8.0;
        let tw = (sheet.width() - 24.0 - gx) / 2.0;
        for (j, t) in MORE.iter().enumerate() {
            let r = Rect::from_min_size(
                pos2(
                    sheet.left() + 12.0 + (j % 2) as f32 * (tw + gx),
                    sheet.top() + 42.0 + (j / 2) as f32 * (tile_h + 8.0),
                ),
                vec2(tw, tile_h),
            );
            let b = Btn::Nav(t.index());
            row_box(p, r, *t == cur, self.cur_hover == Some(Hit::Btn(b)));
            let c = pos2(r.left() + 30.0, r.top() + 30.0);
            medallion(p, c, 19.0, *t == cur);
            draw_glyph(p, c, Glyph::Tab(*t), if *t == cur { GOLD2 } else { TXT });
            text_rot(
                p,
                pos2(r.left() + 58.0, r.top() + 30.0),
                Align2::LEFT_CENTER,
                &clip_text(p, t.full(), bold(15.0), r.right() - r.left() - 64.0),
                bold(15.0),
                if *t == cur { GOLD2 } else { TXT },
                0.0,
            );
            let sub = match t {
                Tab::Replays => "Watch your games back",
                Tab::Theory => "Build around a legend",
                Tab::Stats => "Win rates and matchups",
                _ => "Play someone online",
            };
            text_rot(
                p,
                pos2(r.left() + 14.0, r.bottom() - 18.0),
                Align2::LEFT_CENTER,
                &clip_text(p, sub, body(12.0), r.width() - 24.0),
                body(12.0),
                DIM,
                0.0,
            );
            fr.hits.push((r, Hit::Btn(b), true));
        }
        // settings: sound (mute, volume) and card art
        let sy = sheet.top() + 42.0 + 2.0 * (tile_h + 8.0) + 4.0;
        p.line_segment(
            [pos2(sheet.left() + 16.0, sy), pos2(sheet.right() - 16.0, sy)],
            Stroke::new(1.0, alpha(GOLD_DK, 0.8)),
        );
        label(p, pos2(sheet.left() + 20.0, sy + 28.0), Align2::LEFT_CENTER, "Sound", 10.5, DIM);
        let n0 = fr.hits.len();
        self.sound_widget(p, pos2(sheet.right() - 20.0, sy + 15.0), true, fr);
        for h in &mut fr.hits[n0..] {
            h.2 = true;
        }
        let on = crate::art::enabled();
        label(p, pos2(sheet.left() + 20.0, sy + 82.0), Align2::LEFT_CENTER, "Card art", 10.5, DIM);
        let tg = Rect::from_min_size(pos2(sheet.right() - 20.0 - 120.0, sy + 62.0), vec2(120.0, 40.0));
        button_look(
            p,
            tg,
            if on { "On" } else { "Off" },
            if on { selected() } else { option() },
            TXT,
            self.cur_hover == Some(Hit::Btn(Btn::ArtToggle)),
            true,
            0.0,
        );
        fr.hits.push((tg, Hit::Btn(Btn::ArtToggle), true));
        // updates: the live content version, and the panel
        label(p, pos2(sheet.left() + 20.0, sy + 136.0), Align2::LEFT_CENTER, "Updates", 10.5, DIM);
        let v = rb_engine::content::version();
        let ub = Rect::from_min_size(pos2(sheet.right() - 20.0 - 170.0, sy + 116.0), vec2(170.0, 40.0));
        let lab = if self.content.pending.is_some() {
            "Ready next start".to_string()
        } else if v > 0 {
            format!("Content v{v}")
        } else {
            "Check".to_string()
        };
        button_look(
            p,
            ub,
            &lab,
            if self.content.pending.is_some() { selected() } else { option() },
            TXT,
            self.cur_hover == Some(Hit::Btn(Btn::Upd(5))),
            true,
            0.0,
        );
        fr.hits.push((ub, Hit::Btn(Btn::Upd(5)), true));
    }

    /// A phone page's header: a round back button (when there's somewhere to go back to), the title
    /// in the display face over a short gold rule, and room on the right for the page's actions.
    /// Returns (header row, body under it).
    pub(super) fn ph_head(
        &self,
        p: &Painter,
        page: Rect,
        back: Option<Btn>,
        title_s: &str,
        fr: &mut Frame,
    ) -> (Rect, Rect) {
        let row = Rect::from_min_size(page.min, vec2(page.width(), HEAD));
        let mut x = page.left() + PAD;
        // a fade behind the header, so content scrolling under it reads as going under
        grad_rr(p, row, 0.0, 0.0, alpha(Color32::from_rgb(18, 19, 22), 0.9), alpha(Color32::from_rgb(18, 19, 22), 0.0));
        if let Some(b) = back {
            let br = Rect::from_min_size(pos2(page.left() + 4.0, row.top() + 2.0), vec2(44.0, 44.0));
            let c = br.center() + vec2(0.0, if pressed(br) { 1.0 } else { 0.0 });
            medallion(p, c, 16.0, self.cur_hover == Some(Hit::Btn(b)));
            p.add(egui::Shape::line(
                vec![c + vec2(3.0, -7.0), c + vec2(-4.0, 0.0), c + vec2(3.0, 7.0)],
                Stroke::new(2.4, GOLD2),
            ));
            fr.hits.push((br, Hit::Btn(b), false));
            x = br.right() + 4.0;
        }
        let tr = text_rot(
            p,
            pos2(x, row.center().y - 2.0),
            Align2::LEFT_CENTER,
            &clip_text(p, title_s, display(23.0), page.right() - x - 120.0),
            display(23.0),
            GOLD2,
            0.0,
        );
        // the rule under the title: gold, fading out, with a diamond at its start
        let ry = row.bottom() - 7.0;
        let rx1 = (tr.right() + 30.0).min(page.right() - PAD);
        let st = 8;
        for i in 0..st {
            let a = i as f32 / st as f32;
            let b2 = (i + 1) as f32 / st as f32;
            p.line_segment(
                [pos2(x + 8.0 + (rx1 - x - 8.0) * a, ry), pos2(x + 8.0 + (rx1 - x - 8.0) * b2, ry)],
                Stroke::new(1.2, alpha(GOLD, 0.8 * (1.0 - a))),
            );
        }
        let d = pos2(x + 3.0, ry);
        p.add(egui::Shape::convex_polygon(
            vec![d + vec2(0.0, -3.0), d + vec2(3.0, 0.0), d + vec2(0.0, 3.0), d + vec2(-3.0, 0.0)],
            GOLD,
            Stroke::NONE,
        ));
        (row, Rect::from_min_max(pos2(page.left(), row.bottom()), page.max))
    }

    /// A small action in a phone header, placed right to left; returns where the next one ends.
    pub(super) fn ph_action(
        &self,
        p: &Painter,
        row: Rect,
        right: f32,
        lab: &str,
        b: Btn,
        look: (Color32, Color32),
        fr: &mut Frame,
    ) -> f32 {
        let w = btn_width(p, lab, 34.0) - 8.0;
        let r = Rect::from_min_size(pos2(right - w, row.center().y - 17.0), vec2(w, 34.0));
        button_look(
            p,
            r,
            lab,
            look,
            if look == accent() { ON_ACCENT } else { TXT },
            self.cur_hover == Some(Hit::Btn(b)),
            true,
            0.0,
        );
        fr.hits.push((r, Hit::Btn(b), false));
        r.left() - 8.0
    }

    /// Draw a page that scrolls: `f` draws its content from the y it's given and returns the y where
    /// the content ends. What scrolls out of view can't be tapped.
    pub(super) fn ph_scroll(
        &self,
        p: &Painter,
        body: Rect,
        id: u16,
        fr: &mut Frame,
        f: impl FnOnce(&Painter, f32, &mut Frame) -> f32,
    ) {
        let off = self.ph.scroll.get(&id).copied().unwrap_or_else(start_scroll);
        let cp = p.with_clip_rect(body.intersect(p.clip_rect()));
        let (h0, t0) = (fr.hits.len(), fr.tips.len());
        let end = f(&cp, body.top() - off, fr);
        let max = (end + off - body.bottom()).max(0.0);
        for h in &mut fr.hits[h0..] {
            if !h.0.intersects(body) {
                h.0 = Rect::NOTHING;
            } else {
                h.0 = h.0.intersect(body);
            }
        }
        for t in &mut fr.tips[t0..] {
            t.0 = t.0.intersect(body);
        }
        fr.pages.push((body, id, max));
        if max > 1.0 {
            // a thin bar shows there's more and where you are
            let frac = body.height() / (body.height() + max);
            let bh = (body.height() * frac).max(30.0);
            let y = body.top() + (body.height() - bh) * (off / max).clamp(0.0, 1.0);
            p.rect_filled(Rect::from_min_size(pos2(body.right() - 4.0, y), vec2(3.0, bh)), 1.5, alpha(GOLD, 0.35));
        }
    }

    /// How far to scroll this frame: the wheel, plus a finger dragging, plus a fling after it lets go.
    pub(super) fn scroll_dy(&mut self, ctx: &egui::Context) -> f32 {
        let (wheel, down, d, dt, moved) = ctx.input(|i| {
            let moved =
                i.pointer.press_origin().zip(i.pointer.latest_pos()).is_some_and(|(a, b)| (a - b).length() > 6.0);
            (
                i.smooth_scroll_delta.y,
                i.pointer.primary_down(),
                i.pointer.delta().y,
                i.stable_dt.clamp(1.0 / 240.0, 1.0 / 20.0),
                moved,
            )
        });
        if touch() && down {
            if moved {
                self.ph.vel = 0.75 * self.ph.vel + 0.25 * (d / dt);
                return wheel + d;
            }
            return wheel;
        }
        if self.ph.vel.abs() > 40.0 {
            let s = self.ph.vel * dt;
            self.ph.vel *= 0.94f32.powf(dt * 60.0);
            ctx.request_repaint();
            return wheel + s;
        }
        self.ph.vel = 0.0;
        wheel
    }

    /// Phone pages scroll under a finger (or the wheel); a fling carries on in the page it started in.
    pub(super) fn phone_scroll(&mut self, ctx: &egui::Context, pointer: Option<Pos2>, pages: &[(Rect, u16, f32)]) {
        let down = ctx.input(|i| i.pointer.primary_down());
        let origin = ctx.input(|i| i.pointer.press_origin()).or(pointer);
        if down {
            self.ph.fling = origin.and_then(|o| pages.iter().rev().find(|(r, _, _)| r.contains(o)).map(|x| x.1));
        }
        let dy = self.scroll_dy(ctx);
        let target = if down {
            self.ph.fling
        } else {
            self.ph
                .fling
                .or_else(|| pointer.and_then(|o| pages.iter().rev().find(|(r, _, _)| r.contains(o)).map(|x| x.1)))
        };
        for (_, id, max) in pages {
            let s = self.ph.scroll.entry(*id).or_insert_with(start_scroll);
            if Some(*id) == target && dy != 0.0 {
                *s -= dy;
            }
            *s = s.clamp(0.0, *max);
        }
    }
}

/// Where a page starts scrolled to: the top, or RB_PH_SCROLL points down (for screenshots).
fn start_scroll() -> f32 {
    static START: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *START.get_or_init(|| std::env::var("RB_PH_SCROLL").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0))
}

/// Section icons, drawn (no icon font): about 22 points across, centred on `c`.
#[derive(Clone, Copy)]
pub(super) enum Glyph {
    Tab(Tab),
    More,
    Swords,
    Flame,
}
pub(super) fn draw_glyph(p: &Painter, c: Pos2, g: Glyph, col: Color32) {
    let s = Stroke::new(1.8, col);
    match g {
        Glyph::Tab(Tab::Play) => {
            p.add(egui::Shape::convex_polygon(
                vec![c + vec2(-6.0, -9.0), c + vec2(9.0, 0.0), c + vec2(-6.0, 9.0)],
                col,
                Stroke::NONE,
            ));
        }
        Glyph::Tab(Tab::Decks) => {
            p.rect_stroke(
                Rect::from_center_size(c + vec2(-3.0, 2.0), vec2(13.0, 17.0)),
                2.0,
                s,
                egui::StrokeKind::Middle,
            );
            p.rect_filled(Rect::from_center_size(c + vec2(3.0, -2.0), vec2(13.0, 17.0)), 2.0, col);
        }
        Glyph::Tab(Tab::League) => {
            // a cup
            p.add(egui::Shape::convex_polygon(
                vec![
                    c + vec2(-8.0, -9.0),
                    c + vec2(8.0, -9.0),
                    c + vec2(6.0, 1.0),
                    c + vec2(0.0, 4.0),
                    c + vec2(-6.0, 1.0),
                ],
                col,
                Stroke::NONE,
            ));
            p.line_segment([c + vec2(0.0, 4.0), c + vec2(0.0, 8.0)], s);
            p.line_segment([c + vec2(-5.0, 9.0), c + vec2(5.0, 9.0)], s);
        }
        Glyph::Tab(Tab::Theory) => {
            // a flask
            p.add(egui::Shape::line(
                vec![
                    c + vec2(-3.0, -10.0),
                    c + vec2(-3.0, -3.0),
                    c + vec2(-9.0, 9.0),
                    c + vec2(9.0, 9.0),
                    c + vec2(3.0, -3.0),
                    c + vec2(3.0, -10.0),
                ],
                s,
            ));
            p.line_segment([c + vec2(-5.0, -10.0), c + vec2(5.0, -10.0)], s);
            p.add(egui::Shape::convex_polygon(
                vec![c + vec2(-6.0, 3.0), c + vec2(6.0, 3.0), c + vec2(8.0, 8.0), c + vec2(-8.0, 8.0)],
                col,
                Stroke::NONE,
            ));
        }
        Glyph::Tab(Tab::Replays) => {
            p.circle_stroke(c, 9.5, s);
            p.add(egui::Shape::convex_polygon(
                vec![c + vec2(-3.0, -5.0), c + vec2(5.0, 0.0), c + vec2(-3.0, 5.0)],
                col,
                Stroke::NONE,
            ));
        }
        Glyph::Tab(Tab::Stats) => {
            for (k, h) in [8.0f32, 15.0, 11.0].iter().enumerate() {
                p.rect_filled(
                    Rect::from_min_max(c + vec2(-9.0 + k as f32 * 7.0, 9.0 - h), c + vec2(-4.0 + k as f32 * 7.0, 9.0)),
                    1.0,
                    col,
                );
            }
        }
        Glyph::Tab(Tab::Friends) => {
            p.circle_stroke(c + vec2(-4.0, -4.0), 4.0, s);
            p.circle_stroke(c + vec2(5.0, -3.0), 3.4, s);
            p.add(egui::Shape::line(
                (0..=10)
                    .map(|i| {
                        let a = std::f32::consts::PI * i as f32 / 10.0;
                        c + vec2(-4.0 - 7.0 * a.cos(), 9.0 - 6.0 * a.sin())
                    })
                    .collect(),
                s,
            ));
            p.add(egui::Shape::line(
                (0..=10)
                    .map(|i| {
                        let a = std::f32::consts::PI * i as f32 / 10.0;
                        c + vec2(5.0 - 5.5 * a.cos(), 8.0 - 4.5 * a.sin())
                    })
                    .collect(),
                s,
            ));
        }
        Glyph::Tab(Tab::Puzzles) => {
            // a jigsaw piece
            p.rect_filled(Rect::from_center_size(c + vec2(-2.0, 2.0), vec2(14.0, 14.0)), 2.0, col);
            p.circle_filled(c + vec2(-2.0, -7.0), 3.4, col);
            p.circle_filled(c + vec2(7.0, 2.0), 3.4, col);
            p.circle_filled(c + vec2(-2.0, 9.5), 3.0, Color32::from_rgb(10, 10, 12));
        }
        Glyph::More => {
            for dx in [-7.0f32, 0.0, 7.0] {
                p.circle_filled(c + vec2(dx, 0.0), 2.4, col);
            }
        }
        Glyph::Flame => {
            // a streak's flame: an outer teardrop, a darker core
            let drop = |h: f32, w: f32, dy: f32| -> Vec<Pos2> {
                (0..=16)
                    .map(|i| {
                        let t = i as f32 / 16.0 * std::f32::consts::TAU;
                        let y = -t.cos();
                        let x = t.sin() * w * (1.0 - y) * 0.5 * (0.6 + 0.4 * (1.0 + y) * 0.5).sqrt();
                        c + vec2(x, dy + y * -h * 0.5 + h * 0.08)
                    })
                    .collect()
            };
            p.add(egui::Shape::convex_polygon(drop(19.0, 11.0, 0.0), col, Stroke::NONE));
            p.add(egui::Shape::convex_polygon(drop(10.0, 7.0, 4.0), Color32::from_rgb(20, 14, 10), Stroke::NONE));
        }
        Glyph::Swords => {
            // two blades crossed, hilts down
            for sx in [-1.0f32, 1.0] {
                let tip = c + vec2(sx * 9.0, -10.0);
                let base = c + vec2(-sx * 6.0, 6.0);
                p.line_segment([tip, base], Stroke::new(3.2, col));
                let g0 = base + vec2(-sx * -1.0, -1.0) * 0.0;
                let perp = vec2(1.0, sx * 1.0).normalized() * 5.0;
                p.line_segment([g0 - perp, g0 + perp], Stroke::new(2.6, col));
                p.line_segment([base, base + vec2(-sx * 4.0, 4.0)], Stroke::new(3.0, col));
            }
        }
    }
}
