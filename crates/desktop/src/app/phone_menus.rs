//! Phone layouts of the menu screens (see `phone.rs` for the shell, touch and scrolling). Each one is
//! the desktop screen's content in one column (upright) or two (sideways), with the same buttons, so
//! every screen's input code works unchanged.

use super::decks_ui::{dots, status};
use super::phone::{draw_glyph, pg, Glyph, PAD};
use super::*;
use rb_engine::catalog::{catalog, CardData};

pub(super) fn cd(i: usize) -> &'static CardData {
    catalog().get(i)
}

impl App {
    // ------------------------------------------------------------------ shared pieces

    /// A labelled set of options as chips filling the row, with a line under it saying what the
    /// chosen one does. Returns the y under it.
    pub(super) fn ph_options(
        &self,
        p: &Painter,
        x0: f32,
        x1: f32,
        y: f32,
        name: &str,
        labs: &[String],
        active: usize,
        btns: &[Btn],
        sub: &str,
        locked: Option<usize>,
        fr: &mut Frame,
    ) -> f32 {
        label(p, pos2(x0, y + 8.0), Align2::LEFT_CENTER, name, 10.5, DIM);
        let n = labs.len() as f32;
        let w = (x1 - x0 - 6.0 * (n - 1.0)) / n;
        for (j, lab) in labs.iter().enumerate() {
            let r = Rect::from_min_size(pos2(x0 + j as f32 * (w + 6.0), y + 20.0), vec2(w, 40.0));
            let dim = locked == Some(j);
            button_look(
                p,
                r,
                lab,
                if j == active { selected() } else { option() },
                if dim { alpha(DIM, 0.7) } else { TXT },
                self.cur_hover == Some(Hit::Btn(btns[j])),
                true,
                0.0,
            );
            fr.hits.push((r, Hit::Btn(btns[j]), false));
        }
        let mut y2 = y + 66.0;
        if !sub.is_empty() {
            y2 += text_wrap(p, pos2(x0, y2), x1 - x0, sub, body(12.5), DIM, 0.0, pos2(x0, y2)) + 2.0;
        }
        y2 + 12.0
    }

    /// A full-width button. Returns the y under it.
    pub(super) fn ph_button(
        &self,
        p: &Painter,
        x0: f32,
        x1: f32,
        y: f32,
        lab: &str,
        b: Btn,
        look: (Color32, Color32),
        enabled: bool,
        fr: &mut Frame,
    ) -> f32 {
        let r = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 46.0));
        button_look(
            p,
            r,
            lab,
            look,
            if look == accent() {
                ON_ACCENT
            } else if look == red() {
                Color32::WHITE
            } else {
                TXT
            },
            self.cur_hover == Some(Hit::Btn(b)),
            enabled,
            0.0,
        );
        if enabled {
            fr.hits.push((r, Hit::Btn(b), false));
        }
        y + 54.0
    }

    /// Buttons sharing a row equally. Returns the y under them.
    pub(super) fn ph_button_row(
        &self,
        p: &Painter,
        x0: f32,
        x1: f32,
        y: f32,
        items: &[(&str, Btn, (Color32, Color32), bool)],
        fr: &mut Frame,
    ) -> f32 {
        let n = items.len().max(1) as f32;
        let w = (x1 - x0 - 8.0 * (n - 1.0)) / n;
        for (j, (lab, b, look, en)) in items.iter().enumerate() {
            let r = Rect::from_min_size(pos2(x0 + j as f32 * (w + 8.0), y), vec2(w, 42.0));
            button_look(
                p,
                r,
                lab,
                *look,
                if *look == accent() {
                    ON_ACCENT
                } else if *look == red() {
                    Color32::WHITE
                } else {
                    TXT
                },
                self.cur_hover == Some(Hit::Btn(*b)),
                *en,
                0.0,
            );
            if *en {
                fr.hits.push((r, Hit::Btn(*b), false));
            }
        }
        y + 50.0
    }

    /// The pinned action at the foot of a phone page: returns the page above it.
    pub(super) fn ph_footer(
        &self,
        p: &Painter,
        body: Rect,
        lab: &str,
        b: Btn,
        look: (Color32, Color32),
        enabled: bool,
        fr: &mut Frame,
    ) -> Rect {
        let r = Rect::from_min_max(
            pos2(body.left() + PAD, body.bottom() - 58.0),
            pos2(body.right() - PAD, body.bottom() - 8.0),
        );
        p.rect_filled(Rect::from_min_max(pos2(body.left(), r.top() - 8.0), body.max), 0.0, alpha(BG0, 0.92));
        button_look(
            p,
            r,
            lab,
            look,
            if look == accent() { ON_ACCENT } else { TXT },
            self.cur_hover == Some(Hit::Btn(b)),
            enabled,
            0.0,
        );
        if enabled {
            fr.hits.push((r, Hit::Btn(b), false));
        }
        Rect::from_min_max(body.min, pos2(body.right(), r.top() - 8.0))
    }

    // ------------------------------------------------------------------ Play (Home)

    /// Home, a card game's lobby: the matchup as two big cards facing off, the match settings as
    /// chips (each opens a picker), a big Play button, and tiles into today's puzzle and the league.
    /// Upright it's one column; sideways the matchup is on the left and the rest on the right.
    pub(super) fn draw_menu_phone(&self, p: &Painter, page: Rect, now: f64, fr: &mut Frame) {
        let (you, foe) = self.seats();
        let ok = self.library[self.slots[you]].playable.is_ok()
            && (if self.meta.on { self.meta_ready() } else { self.library[self.slots[foe]].playable.is_ok() });
        let wide = self.form == Form::Wide;
        let x0 = page.left() + PAD;
        let x1 = page.right() - PAD;
        // ---- the top bar: the wordmark, and how your puzzle streak and league run stand
        let top = Rect::from_min_size(page.min, vec2(page.width(), 48.0));
        let wm = text_rot(p, pos2(x0, top.center().y - 1.0), Align2::LEFT_CENTER, "RIFTBOUND", title(21.0), GOLD2, 0.0);
        label(p, pos2(wm.right() + 8.0, top.center().y + 1.0), Align2::LEFT_CENTER, "Practice", 9.0, DIM);
        let mut cx = x1;
        if let Some(l) = self.lg.run.as_ref().filter(|l| !l.over()) {
            cx = self.stat_chip(
                p,
                pos2(cx, top.center().y),
                Glyph::Tab(Tab::League),
                &format!("{}–{}", l.wins, l.losses),
                ME,
                Btn::Nav(Tab::League.index()),
                fr,
            ) - 6.0;
        }
        let streak = self.pz.log.streak(puzzle_ui::today());
        if cx - wm.right() > 150.0 {
            self.stat_chip(
                p,
                pos2(cx, top.center().y),
                Glyph::Flame,
                &streak.to_string(),
                if streak > 0 { ACCENT } else { DIM },
                Btn::Nav(Tab::Puzzles.index()),
                fr,
            );
        }
        let main = Rect::from_min_max(pos2(page.left(), top.bottom()), page.max);
        // ---- the parts' sizes: Play, chips and tiles are fixed; the matchup gets the rest
        let play_h = 62.0;
        let chips_h = 2.0 * 54.0 + 8.0;
        let tiles_h = 74.0;
        let gap = 12.0;
        let (hero, right) = if wide {
            let w = (main.width() * 0.5).min(420.0);
            (
                Rect::from_min_max(main.min + vec2(PAD, 2.0), pos2(main.left() + w, main.bottom() - 8.0)),
                Rect::from_min_max(pos2(main.left() + w + 12.0, main.top() + 2.0), pos2(x1, main.bottom() - 8.0)),
            )
        } else {
            let fixed = chips_h + play_h + tiles_h + 4.0 * gap;
            let split = (main.bottom() - fixed).max(main.top() + 150.0);
            (
                Rect::from_min_max(pos2(x0, main.top() + 4.0), pos2(x1, split)),
                Rect::from_min_max(pos2(x0, split + gap), pos2(x1, main.bottom() - 4.0)),
            )
        };
        self.matchup(p, hero, you, foe, now, fr);
        // ---- the settings chips (two by two), Play, the tiles
        let mut y = right.top();
        let cw = (right.width() - 8.0) / 2.0;
        let lv = self.level.name().to_string();
        let first = ["Random", "Me", "Opponent"][self.first_pref as usize % 3].to_string();
        let fmt = ["Single Game", "Best of 3", "FFA · 2v2"][self.format as usize % 3].to_string();
        let (ready, n, _) = self.meta_progress();
        let opp = if self.meta.on {
            "Meta Cycle".to_string()
        } else if ready < n {
            "Fixed Deck".into()
        } else {
            "Fixed Deck".into()
        };
        let chips = [("Opponent", opp, 1u8), ("AI", lv, 2), ("Goes first", first, 3), ("Format", fmt, 4)];
        for (j, (lab, val, k)) in chips.iter().enumerate() {
            let r = Rect::from_min_size(
                pos2(right.left() + (j % 2) as f32 * (cw + 8.0), y + (j / 2) as f32 * 62.0),
                vec2(cw, 54.0),
            );
            self.setting_chip(p, r, lab, val, Btn::PhSheet(*k), fr);
        }
        y += chips_h + gap;
        // Play: the one warm, glowing thing on the page
        let start_lab = match self.format {
            1 => "Play Best of 3",
            2 => "Set Up the Table",
            _ => "Play",
        };
        let pr = Rect::from_min_size(pos2(right.left(), y), vec2(right.width(), play_h));
        let pulse = if ok { 0.35 + 0.25 * (now as f32 * 2.0).sin() } else { 0.0 };
        button_look(p, pr, start_lab, accent(), ON_ACCENT, self.cur_hover == Some(Hit::Btn(Btn::Start)), ok, pulse);
        if ok {
            fr.hits.push((pr, Hit::Btn(Btn::Start), false));
        }
        let sub = if !ok {
            if !self.library[self.slots[you]].playable.is_ok() {
                "Your deck can't be played yet".to_string()
            } else if self.meta.on {
                "The meta cycle is still locked".into()
            } else {
                "The opponent's deck can't be played yet".into()
            }
        } else if self.format == 2 {
            "3–4 players at one table".into()
        } else {
            format!("vs {} AI{}", self.level.name(), if self.format == 1 { " · Bo3" } else { "" })
        };
        let st = text_rot(
            p,
            pos2(pr.center().x, pr.bottom() + 10.0),
            Align2::CENTER_TOP,
            &sub,
            body(12.0),
            if ok { DIM } else { WARN },
            0.0,
        );
        y = pr.bottom() + gap + st.height().min(16.0);
        // ---- tiles: today's puzzle, the league
        let th = (right.bottom() - y).clamp(56.0, tiles_h);
        if right.bottom() - y >= 52.0 {
            let tw = (right.width() - 8.0) / 2.0;
            let t = puzzle_ui::today();
            let (pz_sub, pz_col) = match self.pz.log.days.get(&t) {
                Some(puzzle_ui::Day::Solved(_)) => ("Solved today ✓".to_string(), OK),
                Some(puzzle_ui::Day::Revealed) => ("Seen today".to_string(), DIM),
                _ => (
                    rb_engine::puzzle::daily(t)
                        .map(|p| format!("{} · {}", p.level.name(), p.goal()))
                        .unwrap_or_else(|| "A new one every day".into()),
                    if self.daily_open() { ACCENT } else { DIM },
                ),
            };
            self.mode_tile(
                p,
                Rect::from_min_size(pos2(right.left(), y), vec2(tw, th)),
                Glyph::Tab(Tab::Puzzles),
                "Daily Puzzle",
                &pz_sub,
                pz_col,
                Btn::Nav(Tab::Puzzles.index()),
                fr,
            );
            let (lg_sub, lg_col) = match self.lg.run.as_ref() {
                Some(l) if !l.over() => (format!("Run {}–{} · keep going", l.wins, l.losses), ME),
                _ => ("Open packs, build, play".to_string(), DIM),
            };
            self.mode_tile(
                p,
                Rect::from_min_size(pos2(right.left() + tw + 8.0, y), vec2(tw, th)),
                Glyph::Tab(Tab::League),
                "Sealed League",
                &lg_sub,
                lg_col,
                Btn::Nav(Tab::League.index()),
                fr,
            );
        }
        if self.ph.sheet != 0 {
            self.draw_ph_sheet(p, page, fr);
        }
        self.draw_notices(p, page, now);
    }

    /// The matchup: your legend and the opponent's as two big cards with VS between them, a name
    /// plate under each; tap one to change that deck.
    fn matchup(&self, p: &Painter, r: Rect, you: usize, foe: usize, now: f64, fr: &mut Frame) {
        let plate_h = 52.0;
        let vs_w = 34.0;
        let cw = ((r.width() - vs_w) / 2.0).min((r.height() - plate_h - 10.0) / 1.4).max(40.0);
        let ch = cw * 1.4;
        let y0 = r.top() + ((r.height() - ch - plate_h - 4.0) / 2.0).max(0.0);
        let cx = r.center().x;
        for (side, slot) in [(0usize, you), (1, foe)] {
            let left = if side == 0 { cx - vs_w / 2.0 - cw } else { cx + vs_w / 2.0 };
            let cr = Rect::from_min_size(pos2(left, y0), vec2(cw, ch));
            let b = Btn::Slot(slot as u8);
            let down = pressed(cr.union(Rect::from_min_size(pos2(left, cr.bottom()), vec2(cw, plate_h))));
            let cr = cr.translate(vec2(0.0, if down { 2.0 } else { 0.0 }));
            let col = if side == 0 { ME } else { OPP };
            if side == 1 && self.meta.on {
                // the meta cycle: a face-down card, the next legend unknown
                glow(p, cr, 10.0, 0.0, GOLD, 16.0, 0.5 + 0.2 * (now as f32 * 1.5).sin());
                card_back(p, cr, 0.0);
                let (ready, n, _) = self.meta_progress();
                let done = self.meta.cycle.played_this_round(n);
                self.name_plate(
                    p,
                    Rect::from_min_size(pos2(left - 6.0, cr.bottom() + 6.0), vec2(cw + 12.0, plate_h - 6.0)),
                    "Opponent",
                    col,
                    "Meta Cycle",
                    &if ready < n {
                        format!("{ready}/{n} decks ready")
                    } else {
                        format!("Round {} · {done}/{n}", self.meta.cycle.round.max(1))
                    },
                );
                continue;
            }
            let d = &self.library[self.slots[slot]];
            let dom = d.deck.identity().first().copied();
            glow(p, cr, 10.0, 0.0, dom_color(dom), 18.0, 0.75);
            if let Some(l) = d.deck.legend {
                cat_face_code(
                    p,
                    cr,
                    cd(l),
                    &d.deck.codes.get(&l).cloned().unwrap_or_else(|| cd(l).key.clone()),
                    CardLook::default(),
                );
            } else {
                card_back(p, cr, 0.0);
            }
            let lg = d.deck.legend.map(|l| cd(l).full.clone()).unwrap_or_else(|| "No Legend".into());
            let champ = lg.split_once(", ").map(|x| x.0.to_string()).unwrap_or(lg);
            let (st, stc) = status(d);
            // the deck's name, unless it only repeats the legend and its domains (a starter deck)
            let doms = d.deck.identity().iter().map(|x| x.name()).collect::<Vec<_>>().join(" / ");
            let sub = if stc != OK && !st.is_empty() {
                st
            } else if d.name.starts_with(&champ) && d.name.contains(&doms) {
                doms
            } else {
                d.name.clone()
            };
            self.name_plate(
                p,
                Rect::from_min_size(pos2(left - 6.0, cr.bottom() + 6.0), vec2(cw + 12.0, plate_h - 6.0)),
                if side == 0 { "You" } else { "Opponent" },
                col,
                &champ,
                &sub,
            );
            // a small "change" tab on the card's corner
            let tab = Rect::from_min_size(pos2(cr.right() - 30.0, cr.top() - 8.0), vec2(36.0, 22.0));
            grad_rr(p, tab, 11.0, 0.0, Color32::from_rgb(54, 58, 67), Color32::from_rgb(28, 29, 34));
            outline_rr(p, tab, 11.0, 0.0, Stroke::new(1.0, GOLD));
            p.add(egui::Shape::line(
                vec![tab.center() + vec2(-5.0, -2.5), tab.center() + vec2(0.0, 2.5), tab.center() + vec2(5.0, -2.5)],
                Stroke::new(1.8, GOLD2),
            ));
            fr.hits.push((
                cr.union(Rect::from_min_size(pos2(left, cr.bottom()), vec2(cw, plate_h))),
                Hit::Btn(b),
                false,
            ));
        }
        // VS: a medallion between them
        let c = pos2(cx, y0 + ch * 0.5);
        medallion(p, c, 19.0, true);
        text_rot(p, c, Align2::CENTER_CENTER, "VS", display(15.0), GOLD2, 0.0);
    }

    /// Under a matchup card: whose it is, the legend's name, and a line about the deck.
    fn name_plate(&self, p: &Painter, r: Rect, who: &str, col: Color32, name: &str, sub: &str) {
        plate(p, r);
        label(p, pos2(r.center().x, r.top() + 10.0), Align2::CENTER_CENTER, who, 8.5, col);
        text_rot(
            p,
            pos2(r.center().x, r.top() + 25.0),
            Align2::CENTER_CENTER,
            &clip_text(p, name, display(15.0), r.width() - 14.0),
            display(15.0),
            GOLD2,
            0.0,
        );
        text_rot(
            p,
            pos2(r.center().x, r.top() + 39.0),
            Align2::CENTER_CENTER,
            &clip_text(p, sub, body(10.5), r.width() - 14.0),
            body(10.5),
            DIM,
            0.0,
        );
    }

    /// A match setting as a chip: what it is, small, over its value, with a chevron; tap to pick.
    fn setting_chip(&self, p: &Painter, r: Rect, lab: &str, val: &str, b: Btn, fr: &mut Frame) {
        let down = pressed(r);
        let r2 = r.translate(vec2(0.0, if down { 1.5 } else { 0.0 }));
        row_box(p, r2, false, self.cur_hover == Some(Hit::Btn(b)));
        label(p, pos2(r2.left() + 14.0, r2.top() + 15.0), Align2::LEFT_CENTER, lab, 8.5, DIM);
        text_rot(
            p,
            pos2(r2.left() + 14.0, r2.top() + 35.0),
            Align2::LEFT_CENTER,
            &clip_text(p, val, bold(15.0), r2.width() - 44.0),
            bold(15.0),
            TXT,
            0.0,
        );
        let c = pos2(r2.right() - 18.0, r2.center().y);
        p.add(egui::Shape::line(
            vec![c + vec2(-5.0, -2.5), c + vec2(0.0, 2.5), c + vec2(5.0, -2.5)],
            Stroke::new(2.0, GOLD),
        ));
        fr.hits.push((r, Hit::Btn(b), false));
    }

    /// A tile into a mode: an icon medallion, its name, and how it stands.
    fn mode_tile(
        &self,
        p: &Painter,
        r: Rect,
        g: Glyph,
        name: &str,
        sub: &str,
        sub_col: Color32,
        b: Btn,
        fr: &mut Frame,
    ) {
        row_box(
            p,
            r.translate(vec2(0.0, if pressed(r) { 1.5 } else { 0.0 })),
            false,
            self.cur_hover == Some(Hit::Btn(b)),
        );
        let small = r.height() < 66.0 || r.width() < 170.0;
        let c = pos2(r.left() + if small { 22.0 } else { 26.0 }, r.center().y);
        medallion(p, c, if small { 15.0 } else { 17.0 }, false);
        draw_glyph(p, c, g, GOLD2);
        let tx = r.left() + if small { 42.0 } else { 50.0 };
        let (nf, sf) = if small { (bold(13.0), body(10.5)) } else { (bold(14.0), body(11.0)) };
        text_rot(
            p,
            pos2(tx, r.center().y - 9.0),
            Align2::LEFT_CENTER,
            &clip_text(p, name, nf.clone(), r.right() - tx - 6.0),
            nf,
            TXT,
            0.0,
        );
        text_rot(
            p,
            pos2(tx, r.center().y + 10.0),
            Align2::LEFT_CENTER,
            &clip_text(p, sub, sf.clone(), r.right() - tx - 6.0),
            sf,
            sub_col,
            0.0,
        );
        fr.hits.push((r, Hit::Btn(b), false));
    }

    /// A count in Home's top bar (the puzzle streak, the league record): an icon and a number on a
    /// pill, right-aligned at `right`. Returns its left edge.
    fn stat_chip(&self, p: &Painter, right: Pos2, g: Glyph, txt: &str, col: Color32, b: Btn, fr: &mut Frame) -> f32 {
        let w = p.layout_no_wrap(txt.to_string(), bold(14.0), TXT).size().x + 48.0;
        let r = Rect::from_min_size(pos2(right.x - w, right.y - 16.0), vec2(w, 32.0));
        grad_rr(p, r, 16.0, 0.0, Color32::from_rgb(39, 42, 49), Color32::from_rgb(17, 18, 21));
        outline_rr(p, r, 16.0, 0.0, Stroke::new(1.0, alpha(GOLD, 0.7)));
        let c = pos2(r.left() + 16.0, r.center().y);
        p.circle_filled(c, 13.0, alpha(col, 0.18));
        draw_glyph(p, c, g, col);
        text_rot(p, pos2(r.left() + 34.0, r.center().y), Align2::LEFT_CENTER, txt, bold(14.0), TXT, 0.0);
        fr.hits.push((r.expand(4.0), Hit::Btn(b), false));
        r.left()
    }

    /// A match setting's picker: a sheet from the bottom with each choice as a big row (its name and
    /// what it does); picking one closes it.
    fn draw_ph_sheet(&self, p: &Painter, page: Rect, fr: &mut Frame) {
        p.rect_filled(page.expand(80.0), 0.0, alpha(Color32::BLACK, 0.6));
        fr.hits.push((page.expand(80.0), Hit::Btn(Btn::PhSheet(0)), true));
        let (ready, n, left) = self.meta_progress();
        let (title_s, rows): (&str, Vec<(String, String, Btn, bool, bool)>) = match self.ph.sheet {
            1 => (
                "Opponent",
                vec![
                    (
                        "Fixed Deck".into(),
                        "Plays the opponent deck you picked".into(),
                        Btn::Meta(0),
                        !self.meta.on,
                        true,
                    ),
                    (
                        if ready < n { format!("Meta Cycle · {ready}/{n}") } else { "Meta Cycle".into() },
                        if ready < n {
                            format!("Unlocks when all {n} top legends play · {left} cards to script")
                        } else {
                            format!(
                                "A different top-{n} legend each {}, no repeats until all have played",
                                if self.format == 1 { "match" } else { "game" }
                            )
                        },
                        Btn::Meta(1),
                        self.meta.on,
                        ready >= n,
                    ),
                ],
            ),
            2 => (
                "AI Difficulty",
                ai::Level::ALL
                    .iter()
                    .enumerate()
                    .map(|(i, l)| {
                        (
                            l.name().to_string(),
                            match l {
                                ai::Level::Easy => "Plays like a beginner",
                                ai::Level::Normal => "Plans out each turn",
                                ai::Level::Hard => {
                                    "Reads your deck and hand from what you play, judges positions by what it learned playing itself"
                                }
                            }
                            .to_string(),
                            Btn::Level(i as u8),
                            self.level == *l,
                            true,
                        )
                    })
                    .collect(),
            ),
            3 => (
                "Who Goes First",
                vec![
                    ("Random".into(), "A coin flip".into(), Btn::First(0), self.first_pref == 0, true),
                    (
                        "Me".into(),
                        "You start; the opponent gets an extra rune on turn 1".into(),
                        Btn::First(1),
                        self.first_pref == 1,
                        true,
                    ),
                    (
                        "Opponent".into(),
                        "Going second: one extra rune on turn 1".into(),
                        Btn::First(2),
                        self.first_pref == 2,
                        true,
                    ),
                ],
            ),
            _ => (
                "Format",
                vec![
                    (
                        "Single Game".into(),
                        "Pick your battlefield, play one game".into(),
                        Btn::Format(0),
                        self.format == 0,
                        true,
                    ),
                    (
                        "Best of 3".into(),
                        "No battlefield twice, sideboarding between games".into(),
                        Btn::Format(1),
                        self.format == 1,
                        true,
                    ),
                    (
                        "FFA · 2v2".into(),
                        "3–4 players at one table, AI or friends".into(),
                        Btn::Format(2),
                        self.format == 2,
                        true,
                    ),
                ],
            ),
        };
        let row_h = 64.0;
        let h = 56.0 + rows.len() as f32 * (row_h + 8.0) + 8.0;
        let wide = self.form == Form::Wide;
        let w = if wide { page.width().min(460.0) } else { page.width() - 12.0 };
        let sheet = Rect::from_min_size(pos2(page.center().x - w / 2.0, page.bottom() - h - 6.0), vec2(w, h));
        panel(p, sheet, 16.0, GOLD_DK);
        p.rect_filled(
            Rect::from_center_size(pos2(sheet.center().x, sheet.top() + 9.0), vec2(38.0, 4.0)),
            2.0,
            alpha(GOLD, 0.35),
        );
        text_rot(
            p,
            pos2(sheet.left() + 18.0, sheet.top() + 30.0),
            Align2::LEFT_CENTER,
            title_s,
            display(19.0),
            GOLD2,
            0.0,
        );
        for (j, (name, sub, b, on, en)) in rows.iter().enumerate() {
            let r = Rect::from_min_size(
                pos2(sheet.left() + 10.0, sheet.top() + 52.0 + j as f32 * (row_h + 8.0)),
                vec2(sheet.width() - 20.0, row_h),
            );
            row_box(p, r, *on, self.cur_hover == Some(Hit::Btn(*b)));
            text_rot(
                p,
                pos2(r.left() + 16.0, r.top() + 22.0),
                Align2::LEFT_CENTER,
                name,
                bold(16.0),
                if !en {
                    DIM
                } else if *on {
                    GOLD2
                } else {
                    TXT
                },
                0.0,
            );
            text_rot(
                p,
                pos2(r.left() + 16.0, r.top() + 44.0),
                Align2::LEFT_CENTER,
                &clip_text(p, sub, body(12.0), r.width() - 60.0),
                body(12.0),
                DIM,
                0.0,
            );
            if *on {
                let c = pos2(r.right() - 24.0, r.center().y);
                p.circle_filled(c, 11.0, GOLD);
                p.add(egui::Shape::line(
                    vec![c + vec2(-5.0, 0.0), c + vec2(-1.5, 4.0), c + vec2(5.0, -4.0)],
                    Stroke::new(2.2, ON_ACCENT),
                ));
            }
            fr.hits.push((r, Hit::Btn(*b), true));
        }
    }
}

// ---------------------------------------------------------------------- a match's setup
impl App {
    /// Picking your battlefield (and who goes first after a loss) on a phone.
    pub(super) fn draw_setup_phone(&self, p: &Painter, full: Rect, now: f64, fr: &mut Frame) {
        let (you, foe) = self.seats();
        let Some(m) = &self.mtch else { return };
        let friend = self.mp.as_ref();
        let foe_name = self.foe_name();
        let sent = friend.is_some_and(|x| x.sent_for == Some(m.game_no));
        let (row, bd) = self.ph_head(p, full, Some(Btn::MatchQuit), "Your Battlefield", fr);
        if self.mp.is_some() {
            let unread = self.mp.as_ref().map_or(0, |m| m.unread);
            self.ph_action(
                p,
                row,
                row.right() - PAD,
                &if unread > 0 { format!("Chat ({unread})") } else { "Chat".into() },
                Btn::Chat,
                ghost(),
                fr,
            );
        }
        let opts = m.options(you);
        let lost_last = m.bo3 && m.results.last().is_some_and(|r| r.0 == foe);
        let ready = if friend.is_some() {
            !sent && m.my_pick.is_some() && (!lost_last || m.first.is_some())
        } else {
            m.my_pick.is_some() && m.ai.is_some() && m.first.is_some()
        };
        // pinned: Random and Start
        let fy = bd.bottom() - 58.0;
        p.rect_filled(Rect::from_min_max(pos2(bd.left(), fy - 8.0), bd.max), 0.0, alpha(BG0, 0.92));
        let x0 = bd.left() + PAD;
        let x1 = bd.right() - PAD;
        let can_rand = opts.len() > 1 && !sent;
        self.ph_button_row(
            p,
            x0,
            x1,
            fy,
            &[
                ("Random Pick", Btn::BfRandom, slate(), can_rand),
                (
                    if friend.is_none() {
                        "Start Game"
                    } else if sent {
                        "Ready ✓"
                    } else {
                        "Ready"
                    },
                    Btn::SetupStart,
                    accent(),
                    ready,
                ),
            ],
            fr,
        );
        let page = Rect::from_min_max(bd.min, pos2(bd.right(), fy - 8.0));
        self.ph_scroll(p, page, pg::SETUP, fr, |p, mut y, fr| {
            y += 10.0;
            y += text_wrap(p, pos2(x0, y), x1 - x0, &self.match_title(m), bold(13.0), TXT, 0.0, pos2(x0, y)) + 10.0;
            // the battlefields, with their rules under them
            let bfs = &m.decks[you].bfs;
            let per = if self.form == Form::Wide { 4 } else { 2 };
            let gap = 10.0;
            let cw = (x1 - x0 - gap * (per as f32 - 1.0)) / per as f32;
            let ch = cw / 1.4;
            let mut rowy = y;
            for chunk in bfs.chunks(per) {
                let mut tallest = 0.0f32;
                for (j, &b) in chunk.iter().enumerate() {
                    let r = Rect::from_min_size(pos2(x0 + j as f32 * (cw + gap), rowy), vec2(cw, ch));
                    let ok = opts.contains(&b) && !sent;
                    let on = m.my_pick == Some(b);
                    let h = ok && self.cur_hover == Some(Hit::Btn(Btn::BfPick(b)));
                    cat_face_code(
                        p,
                        r,
                        cd(b),
                        &cd(b).key,
                        CardLook {
                            glow: if on {
                                Some(GOLD2)
                            } else if h {
                                Some(GOLD)
                            } else {
                                None
                            },
                            dim: !ok,
                            ..Default::default()
                        },
                    );
                    if let Some(g) = m.results.iter().position(|x| x.1 == b) {
                        let br = Rect::from_center_size(
                            pos2(r.center().x, r.top() + r.height() * 0.8),
                            vec2(cw - 8.0, (ch * 0.2).max(22.0)),
                        );
                        p.rect_filled(br, 3.0, BG0);
                        p.rect_stroke(br, 3.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
                        label(
                            p,
                            br.center(),
                            Align2::CENTER_CENTER,
                            &if br.width() < 104.0 {
                                format!("Game {}", g + 1)
                            } else {
                                format!("Played game {}", g + 1)
                            },
                            9.5,
                            DIM,
                        );
                    }
                    if on {
                        let br = Rect::from_center_size(pos2(r.center().x, r.top() + 2.0), vec2(80.0, 18.0));
                        p.rect_filled(br, 2.0, GOLD);
                        label(p, br.center(), Align2::CENTER_CENTER, "Your pick", 9.0, ON_ACCENT);
                    }
                    let txt = if b == rb_engine::sealed::blank_bf() {
                        "No abilities.".to_string()
                    } else {
                        cd(b).pretty_text()
                    };
                    let th = text_wrap(
                        p,
                        pos2(r.left() + 2.0, r.bottom() + 6.0),
                        cw - 4.0,
                        &txt,
                        body(11.5),
                        if ok { TXT } else { alpha(DIM, 0.6) },
                        0.0,
                        r.center(),
                    );
                    tallest = tallest.max(ch + 10.0 + th);
                    if ok {
                        fr.hits.push((
                            Rect::from_min_size(r.min, vec2(cw, ch + 8.0 + th)),
                            Hit::Btn(Btn::BfPick(b)),
                            false,
                        ));
                    }
                }
                rowy += tallest + 14.0;
            }
            y = rowy + 4.0;
            // the opponent
            let orr = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 92.0));
            panel(p, orr, 3.0, LINE);
            let lh = 72.0;
            let lr = Rect::from_min_size(pos2(orr.left() + 10.0, orr.top() + 10.0), vec2(lh / 1.4, lh));
            if let Some(l) = m.decks[foe].legend {
                cat_face_code(p, lr, cd(l), &cd(l).key, CardLook::default());
            }
            let tx = lr.right() + 12.0;
            label(
                p,
                pos2(tx, orr.top() + 18.0),
                Align2::LEFT_CENTER,
                if friend.is_some() || m.league.is_some() { &foe_name } else { "Opponent" },
                10.0,
                OPP,
            );
            let al = m.decks[foe].legend.map(|l| cd(l).full.clone()).unwrap_or_else(|| "No Legend".into());
            text_rot(
                p,
                pos2(tx, orr.top() + 40.0),
                Align2::LEFT_CENTER,
                &clip_text(p, &al, display(16.0), orr.right() - tx - 10.0),
                display(16.0),
                GOLD2,
                0.0,
            );
            let (st, sc) = match &m.ai {
                None => ("Choosing a battlefield…".to_string(), WARN),
                Some(a) if friend.is_none() && m.game_no > 1 && a.swaps > 0 => {
                    (format!("Swapped {} · battlefield chosen", a.swaps), OK)
                }
                Some(_) => ("Battlefield chosen".into(), OK),
            };
            text_rot(
                p,
                pos2(tx, orr.top() + 64.0),
                Align2::LEFT_CENTER,
                &clip_text(p, &st, body(12.5), orr.right() - tx - 10.0),
                body(12.5),
                sc,
                0.0,
            );
            y = orr.bottom() + 10.0;
            let shown: Vec<String> =
                m.results.iter().enumerate().map(|(g, r)| format!("G{}: {}", g + 1, cd(r.2).full)).collect();
            if !shown.is_empty() {
                y += text_wrap(
                    p,
                    pos2(x0, y),
                    x1 - x0,
                    &format!("Their battlefields so far · {}", shown.join(" · ")),
                    body(12.0),
                    DIM,
                    0.0,
                    pos2(x0, y),
                ) + 10.0;
            }
            // who goes first
            label(p, pos2(x0, y + 8.0), Align2::LEFT_CENTER, "Who goes first", 10.5, DIM);
            y += 20.0;
            if lost_last {
                y += text_wrap(
                    p,
                    pos2(x0, y),
                    x1 - x0,
                    "You lost the last game: you choose",
                    body(13.0),
                    TXT,
                    0.0,
                    pos2(x0, y),
                ) + 6.0;
                let w = (x1 - x0 - 8.0) / 2.0;
                for (k, lab) in ["Go First", "Go Second"].iter().enumerate() {
                    let r = Rect::from_min_size(pos2(x0 + k as f32 * (w + 8.0), y), vec2(w, 40.0));
                    let on = m.first == Some(if k == 0 { you } else { foe });
                    button_look(
                        p,
                        r,
                        lab,
                        if on { selected() } else { option() },
                        TXT,
                        !sent && self.cur_hover == Some(Hit::Btn(Btn::GoFirst(k as u8))),
                        !sent || on,
                        0.0,
                    );
                    if !sent {
                        fr.hits.push((r, Hit::Btn(Btn::GoFirst(k as u8)), false));
                    }
                }
                y += 50.0;
            } else {
                let who = match (m.first, m.game_no) {
                    (_, 1) if friend.is_some() => "A coin flip decides when the game starts.".to_string(),
                    (Some(f), 1) => format!(
                        "{} go{} first{}",
                        if f == you { "You" } else { "The AI" },
                        if f == you { "" } else { "es" },
                        if self.first_pref == 0 { " (random)" } else { "" }
                    ),
                    (Some(f), _) => format!(
                        "{foe_name} lost the last game and chose for {} to go first.",
                        if f == you { "you" } else { "themselves" }
                    ),
                    (None, _) => format!("{foe_name} lost the last game, so they choose."),
                };
                y += text_wrap(p, pos2(x0, y), x1 - x0, &who, body(13.0), TXT, 0.0, pos2(x0, y)) + 10.0;
            }
            let wait = format!("Waiting for {foe_name}…");
            let why = if m.my_pick.is_none() {
                "Pick a battlefield."
            } else if lost_last && m.first.is_none() {
                "Choose who goes first."
            } else if friend.is_some() && !sent {
                ""
            } else if m.ai.is_none() || friend.is_some() {
                &wait
            } else {
                ""
            };
            if !why.is_empty() {
                y += text_wrap(p, pos2(x0, y), x1 - x0, why, bold(13.0), WARN, 0.0, pos2(x0, y)) + 8.0;
            }
            y + 10.0
        });
        self.draw_notices(p, full, now);
    }

    /// Between games of a Best of 3 on a phone: the main deck, then the sideboard; tap one in each to swap.
    pub(super) fn draw_sideboard_phone(&self, p: &Painter, full: Rect, now: f64, fr: &mut Frame) {
        let (you, foe) = self.seats();
        let Some(m) = &self.mtch else { return };
        let foe_name = self.foe_name();
        let (row, bd) = self.ph_head(p, full, Some(Btn::MatchQuit), "Sideboarding", fr);
        let changed = !m.swaps(you).is_empty();
        let mut rx = row.right() - PAD;
        if changed {
            rx = self.ph_action(p, row, rx, "Reset", Btn::SideReset, ghost(), fr);
        }
        if self.mp.is_some() {
            self.ph_action(p, row, rx, "Chat", Btn::Chat, ghost(), fr);
        }
        let page = self.ph_footer(p, bd, "Continue", Btn::SideDone, accent(), true, fr);
        let x0 = bd.left() + PAD;
        let x1 = bd.right() - PAD;
        self.ph_scroll(p, page, pg::SIDE, fr, |p, mut y, fr| {
            y += 10.0;
            y += text_wrap(
                p,
                pos2(x0, y),
                x1 - x0,
                &format!("Before game {} · You {} – {} {foe_name}", m.game_no, m.wins[you], m.wins[foe]),
                bold(13.0),
                TXT,
                0.0,
                pos2(x0, y),
            ) + 6.0;
            let help = match m.side_sel {
                Some((0, c)) => format!("Out: {} · tap one in the sideboard to bring in", cd(c).full),
                Some((_, c)) => format!("In: {} · tap one in the main deck to take out", cd(c).full),
                None => "Tap a card in each list to swap them. Hold one to read it.".into(),
            };
            y += text_wrap(
                p,
                pos2(x0, y),
                x1 - x0,
                &help,
                body(12.5),
                if m.side_sel.is_some() { WARN } else { DIM },
                0.0,
                pos2(x0, y),
            ) + 10.0;
            let sw = m.swaps(you);
            if !sw.is_empty() {
                let ins: Vec<String> =
                    sw.iter().filter(|x| x.1 > 0).map(|(c, n)| format!("+{n} {}", cd(*c).full)).collect();
                let outs: Vec<String> =
                    sw.iter().filter(|x| x.1 < 0).map(|(c, n)| format!("−{} {}", -n, cd(*c).full)).collect();
                y += text_wrap(
                    p,
                    pos2(x0, y),
                    x1 - x0,
                    &format!("In: {}", ins.join(", ")),
                    body(12.5),
                    OK,
                    0.0,
                    pos2(x0, y),
                ) + 4.0;
                y += text_wrap(
                    p,
                    pos2(x0, y),
                    x1 - x0,
                    &format!("Out: {}", outs.join(", ")),
                    body(12.5),
                    OPP,
                    0.0,
                    pos2(x0, y),
                ) + 10.0;
            }
            let d = &m.decks[you];
            for (zone, title, list) in [
                (0u8, format!("Main deck · {}", d.main_count()), &d.main),
                (1u8, format!("Sideboard · {}", d.side.iter().map(|x| x.1).sum::<u32>()), &d.side),
            ] {
                label(p, pos2(x0, y + 10.0), Align2::LEFT_CENTER, &title, 10.5, if zone == 0 { ME } else { WARN });
                y += 22.0;
                let mut rows: Vec<(usize, u32)> = list.clone();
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
                rows.sort_by_key(|x| (grp(x.0), cd(x.0).energy.unwrap_or(0), cd(x.0).full.clone()));
                for (c, n) in rows {
                    let r = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 38.0));
                    let on = m.side_sel == Some((zone, c));
                    let h = self.cur_hover == Some(Hit::Btn(Btn::SideCard(zone, c)));
                    row_box(p, r, on, h);
                    p.text(pos2(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER, n.to_string(), bold(14.0), GOLD2);
                    p.text(
                        pos2(r.left() + 34.0, r.center().y),
                        Align2::LEFT_CENTER,
                        clip_text(p, &cd(c).full, body(14.0), r.width() - 80.0),
                        body(14.0),
                        TXT,
                    );
                    if let Some(e) = cd(c).energy {
                        p.text(
                            pos2(r.right() - 12.0, r.center().y),
                            Align2::RIGHT_CENTER,
                            e.to_string(),
                            body(13.0),
                            DIM,
                        );
                    }
                    fr.hits.push((r, Hit::Btn(Btn::SideCard(zone, c)), false));
                    y += 42.0;
                }
                y += 10.0;
            }
            let ai = match &m.ai {
                _ if self.mp.is_some() => format!("{foe_name} is sideboarding…"),
                None => "The AI is sideboarding…".to_string(),
                Some(a) if a.swaps > 0 => {
                    format!("The AI swapped {} card{}.", a.swaps, if a.swaps == 1 { "" } else { "s" })
                }
                Some(_) => "The AI kept its list.".into(),
            };
            y += text_wrap(p, pos2(x0, y), x1 - x0, &ai, body(12.5), DIM, 0.0, pos2(x0, y));
            y + 16.0
        });
        self.draw_notices(p, full, now);
    }
}

// ---------------------------------------------------------------------- the deck library
impl App {
    pub(super) fn draw_decks_phone(&self, p: &Painter, page: Rect, now: f64, fr: &mut Frame) {
        let (you, _) = self.seats();
        let modal = self.import.is_some() || self.coll_box.is_some();
        if self.ph.deck_open && self.library.get(self.deck_sel).is_some() {
            self.draw_deck_phone(p, page, now, fr);
        } else {
            let title_s = match self.deck_for {
                Some(s) if s >= 10 => "Choose a Deck".to_string(),
                Some(s) => format!("Deck for {}", if s == you { "You" } else { "the AI" }),
                None => "Decks".into(),
            };
            let (row, bd) = self.ph_head(p, page, self.deck_for.map(|_| Btn::Back), &title_s, fr);
            let rx = self.ph_action(
                p,
                row,
                row.right() - PAD,
                "Import",
                Btn::Import,
                if self.deck_for.is_none() { accent() } else { slate() },
                fr,
            );
            self.ph_action(p, row, rx, "New", Btn::NewDeck, slate(), fr);
            let x0 = bd.left() + PAD;
            let x1 = bd.right() - PAD;
            self.ph_scroll(p, bd, pg::DECKS, fr, |p, mut y, fr| {
                y += 10.0;
                self.draw_coll_button(
                    p,
                    Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 42.0)),
                    !modal && self.cur_hover == Some(Hit::Btn(Btn::Coll)),
                    fr,
                );
                y += 52.0;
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
                    (
                        if rb_engine::meta::is_updated() { "Meta decks · new" } else { "Meta decks" },
                        (0..self.library.len()).filter(|&i| self.library[i].meta.is_some()).collect(),
                    ),
                    (
                        if rb_engine::top::is_updated() { "Top decks · new" } else { "Top decks" },
                        (0..self.library.len()).filter(|&i| self.library[i].top.is_some()).collect(),
                    ),
                ];
                // the decks as boxes, a game's deck collection: the legend's art over a name plate
                let cols = ((x1 - x0 + 8.0) / 168.0).floor().max(2.0) as usize;
                let cw = (x1 - x0 - 8.0 * (cols as f32 - 1.0)) / cols as f32;
                let bh = (cw * 0.95).clamp(150.0, 178.0);
                for (gname, ids) in &groups {
                    if ids.is_empty() {
                        continue;
                    }
                    text_rot(p, pos2(x0, y + 13.0), Align2::LEFT_CENTER, gname, display(16.0), GOLD2, 0.0);
                    let gw = p.layout_no_wrap(gname.to_string(), display(16.0), TXT).size().x;
                    label(p, pos2(x0 + gw + 8.0, y + 14.0), Align2::LEFT_CENTER, &ids.len().to_string(), 10.5, DIM);
                    let upd = if gname.starts_with("Meta decks") {
                        Some(Btn::MetaUpd)
                    } else if gname.starts_with("Top decks") {
                        Some(Btn::TopUpd)
                    } else {
                        None
                    };
                    if let Some(b) = upd {
                        let ub = Rect::from_min_size(pos2(x1 - 88.0, y - 2.0), vec2(88.0, 32.0));
                        button_look(p, ub, "Update", ghost(), GOLD2, self.cur_hover == Some(Hit::Btn(b)), true, 0.0);
                        fr.hits.push((ub, Hit::Btn(b), false));
                    }
                    y += 34.0;
                    for (k, &i) in ids.iter().enumerate() {
                        let r = Rect::from_min_size(
                            pos2(x0 + (k % cols) as f32 * (cw + 8.0), y + (k / cols) as f32 * (bh + 10.0)),
                            vec2(cw, bh),
                        );
                        if r.bottom() < bd.top() - 20.0 || r.top() > bd.bottom() + 20.0 {
                            fr.hits.push((r, Hit::Btn(Btn::Lib(i)), false));
                            continue;
                        }
                        let hv = !modal && self.cur_hover == Some(Hit::Btn(Btn::Lib(i)));
                        self.deck_box(p, r, i, self.deck_sel == i && self.deck_for.is_some(), hv);
                        fr.hits.push((r, Hit::Btn(Btn::Lib(i)), false));
                    }
                    y += ids.len().div_ceil(cols) as f32 * (bh + 10.0) + 10.0;
                }
                y + 8.0
            });
        }
        if self.import.is_some() {
            self.draw_import(p, page, now, fr);
        }
        if self.coll_box.is_some() {
            self.draw_coll_box(p, page, fr);
        }
    }

    /// A deck as a box in the collection: the legend's art (or its domains' colours) across the top
    /// with the domain gems, a plate under it with the name, the legend and how it stands.
    fn deck_box(&self, p: &Painter, r: Rect, i: usize, on: bool, hv: bool) {
        let d = &self.library[i];
        let down = pressed(r);
        let r = r.translate(vec2(0.0, if down { 2.0 } else { 0.0 }));
        let doms = d.deck.identity();
        let c0 = dom_color(doms.first().copied());
        let c1 = dom_color(doms.get(1).copied().or(doms.first().copied()));
        shadow(p, r, 12.0, 0.0, 1.0);
        if on || hv {
            glow(p, r, 12.0, 0.0, if on { GOLD2 } else { alpha(GOLD, 0.6) }, 12.0, 0.8);
        }
        grad_rr(p, r, 12.0, 0.0, Color32::from_rgb(35, 37, 43), Color32::from_rgb(14, 15, 18));
        // the art window
        let art = Rect::from_min_max(r.min + vec2(5.0, 5.0), pos2(r.right() - 5.0, r.top() + r.height() * 0.56));
        let code = d.deck.legend.map(|l| d.deck.codes.get(&l).cloned().unwrap_or_else(|| cd(l).key.clone()));
        match code.as_deref().and_then(crate::art::get) {
            Some((t, sz)) => tex_rr(p, art, 8.0, 0.0, t, art_uv(sz, art.width() / art.height()), Color32::WHITE),
            None => {
                grad_rr(p, art, 8.0, 0.0, mix(c0, BG0, 0.25), mix(c1, BG0, 0.55));
                for k in 0..4 {
                    p.circle_stroke(
                        art.center() + vec2(0.0, 4.0),
                        art.height() * (0.2 + k as f32 * 0.16),
                        Stroke::new(1.2, alpha(Color32::WHITE, 0.07)),
                    );
                }
                let champ = d
                    .deck
                    .legend
                    .map(|l| {
                        cd(l).full.split_once(", ").map(|x| x.0.to_string()).unwrap_or_else(|| cd(l).name.to_string())
                    })
                    .unwrap_or_else(|| "?".into());
                text_rot(
                    p,
                    art.center() + vec2(0.0, 2.0),
                    Align2::CENTER_CENTER,
                    &clip_text(p, &champ.to_uppercase(), display(22.0), art.width() - 12.0),
                    display(22.0),
                    alpha(Color32::WHITE, 0.32),
                    0.0,
                );
            }
        }
        // a fade from the art into the plate
        grad_rr(
            p,
            Rect::from_min_max(pos2(art.left(), art.bottom() - art.height() * 0.45), art.max),
            8.0,
            0.0,
            alpha(Color32::from_rgb(14, 15, 18), 0.0),
            alpha(Color32::from_rgb(14, 15, 18), 0.85),
        );
        outline_rr(p, art, 8.0, 0.0, Stroke::new(1.0, alpha(GOLD, 0.35)));
        // the domains as gems on the art's corner; YOU / AI, or a meta rank, on the other
        for (k, dm) in doms.iter().enumerate() {
            let c = pos2(art.left() + 14.0 + k as f32 * 20.0, art.top() + 14.0);
            p.circle_filled(c, 9.0, Color32::from_rgb(13, 13, 16));
            p.circle_filled(c, 6.5, dom_color(Some(*dm)));
            p.circle_stroke(c, 9.0, Stroke::new(1.2, GOLD));
        }
        let mut tags: Vec<(String, Color32)> = vec![];
        for (s, col) in [(0usize, ME), (1, OPP)] {
            if self.slots[s] == i {
                tags.push((if s == 0 { "YOU".into() } else { "AI".into() }, col));
            }
        }
        if let Some(mi) = d.meta {
            tags.push((format!("#{}", rb_engine::meta::entries()[mi].rank), GOLD));
        }
        let mut tx = art.right() - 6.0;
        for (t, col) in &tags {
            let w = p.layout_no_wrap(t.clone(), bold(10.0), TXT).size().x + 12.0;
            let cr = Rect::from_min_size(pos2(tx - w, art.top() + 6.0), vec2(w, 18.0));
            p.rect_filled(cr, 9.0, *col);
            p.text(cr.center(), Align2::CENTER_CENTER, t, bold(10.0), Color32::from_rgb(16, 18, 20));
            tx = cr.left() - 4.0;
        }
        // the plate
        let px = r.left() + 10.0;
        let pw = r.width() - 20.0;
        let ny = art.bottom() + 4.0;
        let nm_font =
            if p.layout_no_wrap(d.name.clone(), bold(14.0), TXT).size().x <= pw { bold(14.0) } else { bold(12.5) };
        text_rot(
            p,
            pos2(px, ny + 10.0),
            Align2::LEFT_CENTER,
            &clip_text(p, &d.name, nm_font.clone(), pw),
            nm_font,
            if on { GOLD2 } else { TXT },
            0.0,
        );
        let sub = d.deck.legend.map(|l| cd(l).full.clone()).unwrap_or_else(|| "No legend".into());
        text_rot(
            p,
            pos2(px, ny + 28.0),
            Align2::LEFT_CENTER,
            &clip_text(p, &sub, body(11.0), pw),
            body(11.0),
            DIM,
            0.0,
        );
        let (st, stc) = status(d);
        if !st.is_empty() {
            label(p, pos2(px, r.bottom() - 13.0), Align2::LEFT_CENTER, &clip_text(p, &st, bold(9.0), pw), 9.0, stc);
        }
        outline_rr(
            p,
            r,
            12.0,
            0.0,
            Stroke::new(if on { 2.0 } else { 1.3 }, if on { GOLD2 } else { alpha(mix(c0, GOLD_DK, 0.5), 0.9) }),
        );
    }

    /// One deck, opened from the list: its cards, what's wrong with it, and what you can do with it.
    fn draw_deck_phone(&self, p: &Painter, page: Rect, _now: f64, fr: &mut Frame) {
        let (you, _) = self.seats();
        let Some(d) = self.library.get(self.deck_sel) else { return };
        let (_row, bd) = self.ph_head(p, page, Some(Btn::PhDeck(false)), &d.name, fr);
        let x0 = bd.left() + PAD;
        let x1 = bd.right() - PAD;
        let playable = d.playable.is_ok();
        // the deck's use: pinned at the bottom
        let page2 = if let Some(s) = self.deck_for {
            let lab = if s >= 10 {
                if s - 10 == self.table_you() {
                    "Use This Deck".to_string()
                } else {
                    format!("Use for Seat {}", s - 9)
                }
            } else if s == you {
                "Use for You".into()
            } else {
                "Use for the AI".into()
            };
            self.ph_footer(p, bd, &lab, Btn::Use(if s >= 10 { 0 } else { s as u8 }), accent(), playable, fr)
        } else {
            bd
        };
        self.ph_scroll(p, page2, pg::DECK, fr, |p, mut y, fr| {
            y += 12.0;
            let fw = 84.0;
            let fh = fw * 1.4;
            let mut fx = x0;
            for i in d.deck.legend.into_iter().chain(d.deck.champion) {
                let r = Rect::from_min_size(pos2(fx, y), vec2(fw, fh));
                cat_face_code(
                    p,
                    r,
                    cd(i),
                    &d.deck.codes.get(&i).cloned().unwrap_or_else(|| cd(i).key.clone()),
                    CardLook {
                        dim: catalog().cid(i).is_none(),
                        ribbon: Some(if Some(i) == d.deck.legend { "LEGEND" } else { "CHAMPION" }),
                        ..Default::default()
                    },
                );
                fr.hits.push((r, Hit::Cat(i), false));
                fx += fw + 10.0;
            }
            // beside the cards: identity, counts, status
            let tx = fx + 4.0;
            let tw = x1 - tx;
            dots(p, pos2(tx + 6.0, y + 10.0), &d.deck.identity(), 5.5);
            text_rot(
                p,
                pos2(tx + d.deck.identity().len() as f32 * 16.0 + 4.0, y + 10.0),
                Align2::LEFT_CENTER,
                &clip_text(
                    p,
                    &d.deck.identity().iter().map(|x| x.name()).collect::<Vec<_>>().join(" / "),
                    body(12.0),
                    tw - 40.0,
                ),
                body(12.0),
                DIM,
                0.0,
            );
            let side_n: u32 = d.deck.side.iter().map(|x| x.1).sum();
            let stats = [
                ("Main", format!("{}/40", d.deck.main_count()), d.deck.main_count() >= 40),
                ("Runes", format!("{}/12", d.deck.rune_count()), d.deck.rune_count() == 12),
                ("Fields", format!("{}/3", d.deck.bfs.len()), d.deck.bfs.len() == 3),
                ("Side", side_n.to_string(), side_n <= 10),
            ];
            for (j, (lab, val, good)) in stats.iter().enumerate() {
                let r = Rect::from_min_size(
                    pos2(tx + (j % 2) as f32 * (tw / 2.0), y + 26.0 + (j / 2) as f32 * 44.0),
                    vec2(tw / 2.0 - 6.0, 38.0),
                );
                tile(p, r);
                label(p, pos2(r.center().x, r.top() + 11.0), Align2::CENTER_CENTER, lab, 9.0, DIM);
                text_rot(
                    p,
                    pos2(r.center().x, r.top() + 27.0),
                    Align2::CENTER_CENTER,
                    val,
                    bold(14.0),
                    if *good { TXT } else { OPP },
                    0.0,
                );
            }
            y += fh + 12.0;
            let (st, stc) = status(d);
            text_rot(p, pos2(x0, y + 6.0), Align2::LEFT_CENTER, &st, bold(11.5), stc, 0.0);
            y += 16.0;
            if let Err(e) = &d.playable {
                if d.errors() == 0 {
                    y += text_wrap(p, pos2(x0, y), x1 - x0, e, body(12.5), TXT, 0.0, pos2(x0, y)) + 4.0;
                }
            }
            for is in d.issues.iter().filter(|i| i.error).take(3) {
                y += 4.0
                    + text_wrap(
                        p,
                        pos2(x0, y),
                        x1 - x0,
                        &format!("• {}", is.msg),
                        body(12.5),
                        mix(OPP, TXT, 0.35),
                        0.0,
                        pos2(x0, y),
                    );
            }
            for is in d.issues.iter().filter(|i| !i.error).take(1) {
                y += 4.0
                    + text_wrap(p, pos2(x0, y), x1 - x0, &format!("• {}", is.msg), body(12.5), WARN, 0.0, pos2(x0, y));
            }
            if let Some(mi) = d.meta {
                let m = &rb_engine::meta::entries()[mi];
                y += 4.0
                    + text_wrap(
                        p,
                        pos2(x0, y),
                        x1 - x0,
                        &format!("Meta #{} · tier {} · {}", m.rank, m.tier, m.provenance()),
                        body(12.0),
                        if m.proven() { GOLD2 } else { DIM },
                        0.0,
                        pos2(x0, y),
                    );
            }
            if let Some(t) = d.top.and_then(|k| rb_engine::top::entries().get(k)) {
                y += 4.0
                    + text_wrap(
                        p,
                        pos2(x0, y),
                        x1 - x0,
                        &t.provenance(),
                        body(12.0),
                        if t.best_of() { GOLD2 } else { DIM },
                        0.0,
                        pos2(x0, y),
                    );
            }
            y += 12.0;
            // what you can do with it
            if self.deck_for.is_none() {
                y = self.ph_button_row(
                    p,
                    x0,
                    x1,
                    y,
                    &[("Use for You", Btn::Use(0), slate(), playable), ("Use for AI", Btn::Use(1), slate(), playable)],
                    fr,
                );
            }
            let ed = if d.builtin { "Edit a Copy" } else { "Edit" };
            let mut row2: Vec<(&str, Btn, (Color32, Color32), bool)> = vec![(ed, Btn::EditDeck, slate(), true)];
            if !d.builtin {
                row2.push(("Delete", Btn::Delete, red(), true));
            }
            y = self.ph_button_row(p, x0, x1, y, &row2, fr);
            y = self.ph_button_row(
                p,
                x0,
                x1,
                y,
                &[
                    ("Copy Code", Btn::Copy(0), ghost(), d.deck.legend.is_some()),
                    ("Copy Text", Btn::Copy(1), ghost(), true),
                    ("Copy TTS", Btn::Copy(2), ghost(), true),
                ],
                fr,
            ) + 2.0;
            if playable {
                let h = if x1 - x0 < 440.0 { 116.0 } else { 64.0 };
                y += self.draw_speed_strip(p, Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, h)), self.deck_sel, fr)
                    + 10.0;
            }
            if let Some(s) = self.short_of(self.deck_sel) {
                y += self.draw_coll_strip(p, Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 50.0)), &s, fr) + 8.0;
                y = self.ph_button_row(p, x0, x1, y, &[("Find Upgrades", Btn::UpOpen, slate(), true)], fr) + 2.0;
            }
            // the cards
            let cols = if self.form == Form::Wide { 6 } else { 3 };
            let gx = 10.0;
            let cw = (x1 - x0 - gx * (cols as f32 - 1.0)) / cols as f32;
            let ch = cw * 1.4;
            let mut main = d.deck.main.clone();
            main.sort_by_key(|&(i, _)| (cd(i).ctype != "Unit", cd(i).energy.unwrap_or(0), cd(i).full.clone()));
            let mut bfs: Vec<(usize, u32)> = vec![];
            for &b in &d.deck.bfs {
                match bfs.iter_mut().find(|x| x.0 == b) {
                    Some(x) => x.1 += 1,
                    None => bfs.push((b, 1)),
                }
            }
            let mut sections: Vec<(&str, Vec<(usize, u32)>)> =
                vec![("Main deck", main), ("Battlefields", bfs), ("Runes", d.deck.runes.clone())];
            if !d.deck.side.is_empty() {
                sections.push(("Sideboard", d.deck.side.clone()));
            }
            for (lab, v) in &sections {
                if v.is_empty() {
                    continue;
                }
                let n: u32 = v.iter().map(|x| x.1).sum();
                label(p, pos2(x0, y + 10.0), Align2::LEFT_CENTER, &format!("{lab} · {n}"), 10.5, GOLD2);
                y += 24.0;
                for (k, &(i, cnt)) in v.iter().enumerate() {
                    let r = Rect::from_min_size(
                        pos2(x0 + (k % cols) as f32 * (cw + gx), y + (k / cols) as f32 * (ch + 16.0)),
                        vec2(cw, ch),
                    );
                    let c = cd(i);
                    let unscripted = catalog().cid(i).is_none() && !c.is_rune();
                    cat_face_code(
                        p,
                        r,
                        c,
                        &d.deck.codes.get(&i).cloned().unwrap_or_else(|| c.key.clone()),
                        CardLook {
                            dim: unscripted,
                            ribbon: if unscripted { Some("NOT SCRIPTED") } else { None },
                            ..Default::default()
                        },
                    );
                    badge(p, pos2(r.center().x, r.bottom() + 1.0), &format!("x{cnt}"), GOLD2);
                    fr.hits.push((r, Hit::Cat(i), false));
                }
                y += v.len().div_ceil(cols) as f32 * (ch + 16.0) + 6.0;
            }
            y + 10.0
        });
    }

    /// Press and hold a card on a menu screen (a deck's cards, the builder, the league's pool, a
    /// sideboard) to read it.
    pub(super) fn hold_cat_reader(&self, ctx: &egui::Context, p: &Painter, full: Rect) {
        if !phone::touch() {
            return;
        }
        let held = ctx.input(|i| {
            i.pointer.primary_down()
                && i.pointer.time_since_last_movement() > 0.4
                && i.pointer.press_start_time().is_some_and(|t| i.time - t > 0.4)
        });
        if !held {
            return;
        }
        let Some(at) = ctx.input(|i| i.pointer.latest_pos()) else { return };
        let idx = match self.cur_hover {
            Some(Hit::Cat(i)) => i,
            Some(Hit::Btn(
                Btn::SideCard(_, i)
                | Btn::LgAdd(i)
                | Btn::LgRem(i)
                | Btn::LgChamp(i)
                | Btn::BfPick(i)
                | Btn::BAdd(i)
                | Btn::BInc(i, _)
                | Btn::BRem(i, _)
                | Btn::TAdd(i)
                | Btn::TDec(i)
                | Btn::TLegend(i),
            )) => i,
            _ => return,
        };
        let tall = full.height() >= full.width();
        let w = if tall { (full.width() - 40.0).min(300.0) } else { (full.width() * 0.36).min(270.0) };
        let r = if tall {
            let top = at.y > full.center().y;
            Rect::from_min_size(
                pos2(full.center().x - w / 2.0, if top { full.top() + 10.0 } else { full.center().y + 10.0 }),
                vec2(w, full.height() / 2.0 - 20.0),
            )
        } else {
            let left = at.x > full.center().x;
            Rect::from_min_size(
                pos2(if left { full.left() + 10.0 } else { full.right() - w - 10.0 }, full.top() + 8.0),
                vec2(w, full.height() - 16.0),
            )
        };
        let bg = r.expand(6.0);
        p.rect_filled(bg, 8.0, alpha(BG0, 0.96));
        p.rect_stroke(bg, 8.0, Stroke::new(1.0, GOLD_DK), egui::StrokeKind::Inside);
        card_reader_cat(&p.with_clip_rect(bg), r, idx, None, catalog().cid(idx), None);
    }
}

/// Where the parts of a paste-in dialog go on a phone (the import box, the collection box).
pub(super) struct PhDialog {
    pub r: Rect,
    pub text: Rect,
    pub name: Option<Rect>,
    pub paste: Rect,
    pub res: Rect,
    pub btns: Rect,
}

/// A paste-in dialog filling the phone's page: title and line, a text box with a Paste button (and a
/// name box if asked), the live reading under it (beside it when sideways), buttons along the foot.
pub(super) fn ph_dialog(p: &Painter, full: Rect, title: &str, sub: &str, with_name: bool, fr: &mut Frame) -> PhDialog {
    p.rect_filled(full, 0.0, alpha(BG0, 0.86));
    let wide = full.width() > full.height();
    let r = full.shrink2(vec2(if wide { 12.0 } else { 8.0 }, 8.0));
    panel(p, r, 12.0, GOLD);
    fr.hits.push((full, Hit::Pick(0), true));
    text_rot(p, r.min + vec2(16.0, 24.0), Align2::LEFT_CENTER, title, display(20.0), GOLD2, 0.0);
    text_rot(
        p,
        r.min + vec2(16.0, 46.0),
        Align2::LEFT_CENTER,
        &clip_text(p, sub, body(12.0), r.width() - 32.0),
        body(12.0),
        DIM,
        0.0,
    );
    let top = r.top() + 62.0;
    let btns = Rect::from_min_max(
        pos2(if wide { r.center().x + 6.0 } else { r.left() + 14.0 }, r.bottom() - 56.0),
        pos2(r.right() - 14.0, r.bottom() - 12.0),
    );
    let colr = if wide { r.center().x - 6.0 } else { r.right() - 14.0 };
    let row_h = 40.0;
    let text_h = if wide { r.bottom() - 12.0 - row_h - 10.0 - top } else { (r.height() * 0.30).clamp(90.0, 230.0) };
    let text = Rect::from_min_size(pos2(r.left() + 14.0, top), vec2(colr - r.left() - 14.0, text_h));
    field(p, text);
    let ry = text.bottom() + 10.0;
    let paste = Rect::from_min_size(pos2(colr - 92.0, ry), vec2(92.0, row_h));
    let name = with_name.then(|| {
        let n = Rect::from_min_max(pos2(text.left(), ry), pos2(paste.left() - 8.0, ry + row_h));
        field(p, n);
        n
    });
    let res = if wide {
        Rect::from_min_max(pos2(r.center().x + 8.0, top), pos2(r.right() - 16.0, btns.top() - 8.0))
    } else {
        Rect::from_min_max(pos2(r.left() + 16.0, ry + row_h + 14.0), pos2(r.right() - 16.0, btns.top() - 8.0))
    };
    PhDialog { r, text, name, paste, res, btns }
}

impl App {
    /// The Paste button by a text box on a phone (iOS gives egui's boxes no paste menu).
    pub(super) fn ph_paste(&self, p: &Painter, r: Rect, k: u8, fr: &mut Frame) {
        let b = Btn::PhPaste(k);
        button_look(p, r, "Paste", slate(), TXT, self.cur_hover == Some(Hit::Btn(b)), true, 0.0);
        // in a dialog it's one of the dialog's controls; on a page (Play a Friend) it's an ordinary
        // button, so it mustn't hold back the page's other taps and the tab bar
        let in_dialog = fr.hits.iter().any(|h| h.2);
        fr.hits.push((r, Hit::Btn(b), in_dialog));
    }

    /// Buttons sharing a row in a phone dialog.
    pub(super) fn ph_dialog_btns(
        &self,
        p: &Painter,
        r: Rect,
        items: &[(&str, Btn, (Color32, Color32), bool)],
        fr: &mut Frame,
    ) {
        let n = items.len().max(1) as f32;
        let w = (r.width() - 8.0 * (n - 1.0)) / n;
        for (j, (lab, b, look, en)) in items.iter().enumerate() {
            let br = Rect::from_min_size(pos2(r.left() + j as f32 * (w + 8.0), r.top()), vec2(w, r.height()));
            button_look(
                p,
                br,
                lab,
                *look,
                if *look == accent() {
                    ON_ACCENT
                } else if *look == red() {
                    Color32::WHITE
                } else {
                    TXT
                },
                self.cur_hover == Some(Hit::Btn(*b)),
                *en,
                0.0,
            );
            if *en {
                fr.hits.push((br, Hit::Btn(*b), true));
            }
        }
    }

    /// A Paste button: the clipboard into the box it sits by.
    pub(super) fn on_paste(&mut self, k: u8, now: f64) {
        let Some(t) = crate::platform::paste().filter(|t| !t.trim().is_empty()) else {
            self.toast("Nothing to paste. Copy the code or list first.".into(), DIM, now);
            return;
        };
        match k {
            0 => {
                if let Some(ib) = self.import.as_mut() {
                    ib.text = t;
                }
            }
            1 => {
                if let Some(bx) = self.coll_box.as_mut() {
                    bx.text = t;
                    bx.drop_err = None;
                }
            }
            2 => self.mp_code = t.trim().to_string(),
            _ => {}
        }
    }
}
