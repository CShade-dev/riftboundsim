//! The stats page: your results from `stats.rs`, filtered by opponent and time, broken down by
//! your deck, the opponent's legend and the battlefield you played, plus recent form.

use super::*;
use crate::stats::{self, Rec, Row, Tally};

pub(super) struct StatsView {
    pub recs: Vec<Rec>,
    /// 0 all games, 1 against the AI, 2 against friends
    pub vs: u8,
    /// 0 all time, 1 the last 30 days, 2 the last 7 days
    pub days: u8,
    /// only this deck (by name)
    pub deck: Option<String>,
    /// scroll offsets: your decks, matchups, battlefields
    pub scroll: [f32; 3],
}

const ROW_H: f32 = 34.0;

impl StatsView {
    /// The records the filters let through, oldest first.
    pub fn shown(&self, now: u64) -> Vec<&Rec> {
        let since = match self.days {
            1 => now.saturating_sub(30 * 86400),
            2 => now.saturating_sub(7 * 86400),
            _ => 0,
        };
        self.recs
            .iter()
            .filter(|r| {
                r.when >= since
                    && match self.vs {
                        1 => r.vs_ai(),
                        2 => !r.vs_ai(),
                        _ => true,
                    }
                    && self.deck.as_ref().is_none_or(|d| &r.deck == d)
            })
            .collect()
    }
    /// Your decks under the filters other than the deck one (so you can switch between them).
    pub fn decks(&self, now: u64) -> Vec<Row> {
        let keep = StatsView { recs: vec![], vs: self.vs, days: self.days, deck: None, scroll: [0.0; 3] };
        let all: Vec<&Rec> = {
            let since = match keep.days {
                1 => now.saturating_sub(30 * 86400),
                2 => now.saturating_sub(7 * 86400),
                _ => 0,
            };
            self.recs
                .iter()
                .filter(|r| {
                    r.when >= since
                        && match keep.vs {
                            1 => r.vs_ai(),
                            2 => !r.vs_ai(),
                            _ => true,
                        }
                })
                .collect()
        };
        stats::by(&all, |r| r.deck.clone())
    }
}

fn pct_col(t: &Tally) -> Color32 {
    match t.pct() {
        _ if t.n() < 5 => DIM,
        Some(p) if p >= 55.0 => OK,
        Some(p) if p <= 45.0 => OPP,
        _ => TXT,
    }
}
fn pct_txt(t: &Tally) -> String {
    t.pct().map_or("–".into(), |p| format!("{p:.0}%"))
}

impl App {
    pub(super) fn open_stats(&mut self) {
        let keep = self.stats.take().map(|s| (s.vs, s.days, s.deck));
        let (vs, days, deck) = keep.unwrap_or((0, 0, None));
        self.stats = Some(StatsView { recs: stats::load(), vs, days, deck, scroll: [0.0; 3] });
        self.screen = Screen::Stats;
        self.overlay = None;
    }

    pub(super) fn on_stats_btn(&mut self, b: Btn) {
        let now = crate::replays::now_secs();
        let Some(s) = self.stats.as_mut() else { return };
        match b {
            Btn::StatsVs(v) => {
                s.vs = v.min(2);
                s.scroll = [0.0; 3];
            }
            Btn::StatsDays(d) => {
                s.days = d.min(2);
                s.scroll = [0.0; 3];
            }
            Btn::StatsDeck(i) => {
                if i == u16::MAX {
                    s.deck = None;
                } else if let Some(r) = s.decks(now).get(i as usize) {
                    s.deck = if s.deck.as_ref() == Some(&r.key) { None } else { Some(r.key.clone()) };
                }
                s.scroll[1] = 0.0;
                s.scroll[2] = 0.0;
            }
            Btn::RBack => {
                self.screen = Screen::Menu;
                self.stats = None;
            }
            _ => {}
        }
    }

    pub(super) fn stats_input(
        &mut self,
        ctx: &egui::Context,
        resp: &egui::Response,
        pointer: Option<Pos2>,
        fr: &Frame,
    ) {
        if let (Some(pos), Some(s)) = (pointer, self.stats.as_mut()) {
            let dy = ctx.input(|i| i.smooth_scroll_delta.y);
            if dy != 0.0 {
                for (r, k, mx) in &fr.bscroll {
                    if r.contains(pos) && *k < 3 {
                        s.scroll[*k] = (s.scroll[*k] - dy).clamp(0.0, *mx);
                    }
                }
            }
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.screen = Screen::Menu;
            self.stats = None;
            return;
        }
        if resp.clicked() {
            if let Some(pos) = pointer {
                if let Some((_, Hit::Btn(b), _)) = fr.hits.iter().rev().find(|(r, _, _)| r.contains(pos)) {
                    self.on_stats_btn(*b);
                }
            }
        }
    }

    pub(super) fn draw_stats(&self, p: &Painter, full: Rect, fr: &mut Frame) {
        let Some(s) = &self.stats else { return };
        if self.form.phone() {
            return self.draw_stats_phone(p, full, fr);
        }
        let hov = |h: Hit| self.cur_hover == Some(h);
        let now = crate::replays::now_secs();
        use super::shell::MARGIN;
        let w = (full.width() - MARGIN * 2.0).min(1340.0);
        let x0 = full.center().x - w / 2.0;
        let since = s
            .recs
            .first()
            .map(|r| format!("{} games logged since {}", s.recs.len(), super::replay_ui::date(r.when)))
            .unwrap_or_else(|| "No games logged yet".into());
        let (row, _) = self.page_head(p, x0, x0 + w, full.top(), None, "Stats", &since, fr);
        // ---- filters: two option sets and the deck you clicked, on the header's right
        let fy = row.center().y - 17.0;
        let fw = 96.0;
        let mut fx = x0 + w - (fw * 6.0 + 6.0 * 4.0 + 20.0);
        // (no filters until there's something to filter)
        let sets: Vec<(&[&str], u8, u8)> = if s.recs.is_empty() {
            vec![]
        } else {
            vec![
                (&["All Games", "vs AI", "vs Friends"][..], s.vs, 0u8),
                (&["All Time", "30 Days", "7 Days"][..], s.days, 1u8),
            ]
        };
        for (labs, cur, mk) in sets {
            for (j, lab) in labs.iter().enumerate() {
                let b = if mk == 0 { Btn::StatsVs(j as u8) } else { Btn::StatsDays(j as u8) };
                let r = Rect::from_min_size(pos2(fx, fy), vec2(fw, 34.0));
                button_look(
                    p,
                    r,
                    lab,
                    if cur == j as u8 { selected() } else { option() },
                    TXT,
                    hov(Hit::Btn(b)),
                    true,
                    0.0,
                );
                fr.hits.push((r, Hit::Btn(b), false));
                fx += fw + 6.0;
            }
            fx += 14.0;
        }
        let mut body_top = row.bottom();
        if let Some(d) = &s.deck {
            let r = Rect::from_min_size(pos2(x0, body_top), vec2(300.0f32.min(w), 30.0));
            button_look(
                p,
                r,
                &clip_text(p, &format!("Deck: {d}  ×"), bold(13.0), r.width() - 20.0),
                selected(),
                TXT,
                hov(Hit::Btn(Btn::StatsDeck(u16::MAX))),
                true,
                0.0,
            );
            fr.hits.push((r, Hit::Btn(Btn::StatsDeck(u16::MAX)), false));
            fr.tip(r, "Showing one deck's games. Click to see them all.");
            body_top += 42.0;
        }
        let shown = s.shown(now);
        if shown.is_empty() {
            let r = Rect::from_min_max(pos2(x0, body_top), pos2(x0 + w, full.bottom() - MARGIN));
            if s.recs.is_empty() {
                self.empty_state(p, r, "No games yet", "Every game you finish against the AI or a friend is counted here: win rates, matchups, decks and recent form.", Some(("Go to Play", Btn::Nav(0))), fr);
            } else {
                self.empty_state(p, r, "Nothing matches these filters", "Try All Games or All Time.", None, fr);
            }
            return;
        }
        // ---- summary tiles
        let mut all = Tally::default();
        let mut first = Tally::default();
        let mut second = Tally::default();
        for r in &shown {
            all.add(r.won);
            if r.first {
                first.add(r.won)
            } else {
                second.add(r.won)
            }
        }
        let ms = stats::matches(&shown);
        let avg_turns = shown.iter().map(|r| r.turns as f32).sum::<f32>() / shown.len() as f32;
        let tiles: [(&str, String, String, Color32); 6] = [
            ("Games", format!("{}", all.n()), format!("{} won · {} lost", all.w, all.l), TXT),
            (
                "Win rate",
                pct_txt(&all),
                if all.n() < 20 { "small sample".into() } else { String::new() },
                pct_col(&all),
            ),
            ("Going first", pct_txt(&first), format!("{}–{}", first.w, first.l), pct_col(&first)),
            ("Going second", pct_txt(&second), format!("{}–{}", second.w, second.l), pct_col(&second)),
            (
                "Best of 3 matches",
                if ms.n() > 0 { format!("{}–{}", ms.w, ms.l) } else { "–".into() },
                if ms.n() > 0 { pct_txt(&ms) + " won" } else { "none finished".into() },
                pct_col(&ms),
            ),
            ("Game length", format!("{avg_turns:.1}"), "turns on average".into(), TXT),
        ];
        let tw = (w - 5.0 * 12.0) / 6.0;
        let th = 82.0;
        for (k, (lab, big, sub, col)) in tiles.iter().enumerate() {
            let r = Rect::from_min_size(pos2(x0 + k as f32 * (tw + 12.0), body_top), vec2(tw, th));
            panel(p, r, 10.0, LINE);
            label(p, pos2(r.left() + 14.0, r.top() + 16.0), Align2::LEFT_CENTER, lab, 10.5, DIM);
            text_rot(p, pos2(r.left() + 14.0, r.top() + 44.0), Align2::LEFT_CENTER, big, display(24.0), *col, 0.0);
            text_rot(
                p,
                pos2(r.left() + 14.0, r.top() + 68.0),
                Align2::LEFT_CENTER,
                &clip_text(p, sub, body(12.0), r.width() - 24.0),
                body(12.0),
                DIM,
                0.0,
            );
        }
        // ---- tables
        let top = body_top + th + 14.0;
        let bottom = full.bottom() - MARGIN;
        let lw = (w - 16.0) * 0.5;
        let rx = x0 + lw + 16.0;
        let form_h = 96.0;
        let split = (bottom - top - 12.0 - form_h) * 0.55;
        // your decks (click to filter)
        let deck_rows = s.decks(now);
        let dr = Rect::from_min_max(pos2(x0, top), pos2(x0 + lw, top + split));
        let deck_lab = |r: &Row| {
            let leg =
                s.recs.iter().find(|x| x.deck == r.key).map(|x| stats::name_of(&x.legend, true)).unwrap_or_default();
            format!("{}  ·  {leg}", r.key)
        };
        self.stat_table(
            p,
            dr,
            "Your decks",
            "click one to see only its games",
            &deck_rows,
            &deck_lab,
            0,
            s.scroll[0],
            |i| Some(Btn::StatsDeck(i as u16)),
            s.deck.as_ref(),
            fr,
        );
        // battlefields
        let bf_rows = stats::by(&shown, |r| r.bf.clone());
        let br = Rect::from_min_max(pos2(x0, top + split + 12.0), pos2(x0 + lw, bottom));
        self.stat_table(
            p,
            br,
            "Your battlefields",
            "when you played each",
            &bf_rows,
            &|r: &Row| stats::name_of(&r.key, false),
            2,
            s.scroll[2],
            |_| None,
            None,
            fr,
        );
        // matchups
        let mu_rows = stats::by(&shown, |r| r.opp_legend.clone());
        let mr = Rect::from_min_max(pos2(rx, top), pos2(x0 + w, bottom - form_h - 12.0));
        self.stat_table(
            p,
            mr,
            "Matchups",
            "by the opponent's legend",
            &mu_rows,
            &|r: &Row| stats::name_of(&r.key, false),
            1,
            s.scroll[1],
            |_| None,
            None,
            fr,
        );
        // recent form
        let fr_r = Rect::from_min_max(pos2(rx, bottom - form_h), pos2(x0 + w, bottom));
        panel(p, fr_r, 10.0, LINE);
        label(p, pos2(fr_r.left() + 16.0, fr_r.top() + 16.0), Align2::LEFT_CENTER, "Recent form", 10.5, DIM);
        let last: Vec<&&Rec> = shown.iter().rev().take(30).collect();
        let mut t10 = Tally::default();
        for r in last.iter().take(10) {
            t10.add(r.won);
        }
        text_rot(
            p,
            pos2(fr_r.right() - 16.0, fr_r.top() + 16.0),
            Align2::RIGHT_CENTER,
            &format!("last 10: {}–{}", t10.w, t10.l),
            bold(13.0),
            pct_col(&t10),
            0.0,
        );
        let sq = ((fr_r.width() - 32.0) / 30.0 - 4.0).clamp(8.0, 26.0);
        for (k, r) in last.iter().rev().enumerate() {
            let c =
                Rect::from_min_size(pos2(fr_r.left() + 16.0 + k as f32 * (sq + 4.0), fr_r.top() + 36.0), vec2(sq, sq));
            p.rect_filled(c, 2.0, alpha(if r.won { OK } else { OPP }, 0.85));
            if sq >= 16.0 {
                p.text(c.center(), Align2::CENTER_CENTER, if r.won { "W" } else { "L" }, bold(11.0), BG0);
            }
        }
        text_rot(
            p,
            pos2(fr_r.left() + 16.0, fr_r.bottom() - 14.0),
            Align2::LEFT_CENTER,
            "oldest → newest of your last 30 games",
            body(11.5),
            DIM,
            0.0,
        );
    }

    /// Stats on a phone: the filters, the six numbers in a grid, recent form, then each table as rows.
    fn draw_stats_phone(&self, p: &Painter, full: Rect, fr: &mut Frame) {
        use super::phone::{pg, PAD};
        let Some(s) = &self.stats else { return };
        let hov = |h: Hit| self.cur_hover == Some(h);
        let now = crate::replays::now_secs();
        let (_row, bd) = self.ph_head(p, full, None, "Stats", fr);
        if s.recs.is_empty() {
            self.empty_state(p, bd.shrink2(vec2(PAD, 12.0)), "No games yet", "Every game you finish against the AI or a friend is counted here: win rates, matchups, decks and recent form.", Some(("Go to Play", Btn::Nav(0))), fr);
            return;
        }
        let x0 = bd.left() + PAD;
        let x1 = bd.right() - PAD;
        let wide = self.form == super::phone::Form::Wide;
        self.ph_scroll(p, bd, pg::STATS, fr, |p, mut y, fr| {
            y += 6.0;
            let since = s
                .recs
                .first()
                .map(|r| format!("{} games logged since {}", s.recs.len(), super::replay_ui::date(r.when)))
                .unwrap_or_default();
            text_rot(p, pos2(x0, y + 10.0), Align2::LEFT_CENTER, &since, body(12.5), DIM, 0.0);
            y += 26.0;
            for (labs, cur, mk) in [
                (&["All Games", "vs AI", "vs Friends"][..], s.vs, 0u8),
                (&["All Time", "30 Days", "7 Days"][..], s.days, 1u8),
            ] {
                let w = (x1 - x0 - 12.0) / 3.0;
                for (j, lab) in labs.iter().enumerate() {
                    let b = if mk == 0 { Btn::StatsVs(j as u8) } else { Btn::StatsDays(j as u8) };
                    let r = Rect::from_min_size(pos2(x0 + j as f32 * (w + 6.0), y), vec2(w, 36.0));
                    button_look(
                        p,
                        r,
                        lab,
                        if cur == j as u8 { selected() } else { option() },
                        TXT,
                        hov(Hit::Btn(b)),
                        true,
                        0.0,
                    );
                    fr.hits.push((r, Hit::Btn(b), false));
                }
                y += 42.0;
            }
            if let Some(d) = &s.deck {
                let r = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 36.0));
                button_look(
                    p,
                    r,
                    &clip_text(p, &format!("Deck: {d}  ×"), bold(13.0), r.width() - 20.0),
                    selected(),
                    TXT,
                    hov(Hit::Btn(Btn::StatsDeck(u16::MAX))),
                    true,
                    0.0,
                );
                fr.hits.push((r, Hit::Btn(Btn::StatsDeck(u16::MAX)), false));
                y += 44.0;
            }
            let shown = s.shown(now);
            if shown.is_empty() {
                return y
                    + text_wrap(
                        p,
                        pos2(x0, y + 10.0),
                        x1 - x0,
                        "Nothing matches these filters. Try All Games or All Time.",
                        body(13.5),
                        DIM,
                        0.0,
                        pos2(x0, y),
                    )
                    + 20.0;
            }
            let mut all = Tally::default();
            let mut first = Tally::default();
            let mut second = Tally::default();
            for r in &shown {
                all.add(r.won);
                if r.first {
                    first.add(r.won)
                } else {
                    second.add(r.won)
                }
            }
            let ms = stats::matches(&shown);
            let avg_turns = shown.iter().map(|r| r.turns as f32).sum::<f32>() / shown.len() as f32;
            let tiles: [(&str, String, String, Color32); 6] = [
                ("Games", format!("{}", all.n()), format!("{} won · {} lost", all.w, all.l), TXT),
                (
                    "Win rate",
                    pct_txt(&all),
                    if all.n() < 20 { "small sample".into() } else { String::new() },
                    pct_col(&all),
                ),
                ("Going first", pct_txt(&first), format!("{}–{}", first.w, first.l), pct_col(&first)),
                ("Going second", pct_txt(&second), format!("{}–{}", second.w, second.l), pct_col(&second)),
                (
                    "Best of 3",
                    if ms.n() > 0 { format!("{}–{}", ms.w, ms.l) } else { "–".into() },
                    if ms.n() > 0 { pct_txt(&ms) + " won" } else { "none finished".into() },
                    pct_col(&ms),
                ),
                ("Game length", format!("{avg_turns:.1}"), "turns on average".into(), TXT),
            ];
            let cols = if wide { 3 } else { 2 };
            let tw = (x1 - x0 - 8.0 * (cols as f32 - 1.0)) / cols as f32;
            let th = 76.0;
            for (k, (lab, big, sub, col)) in tiles.iter().enumerate() {
                let r = Rect::from_min_size(
                    pos2(x0 + (k % cols) as f32 * (tw + 8.0), y + (k / cols) as f32 * (th + 8.0)),
                    vec2(tw, th),
                );
                panel(p, r, 8.0, LINE);
                label(p, pos2(r.left() + 12.0, r.top() + 15.0), Align2::LEFT_CENTER, lab, 10.0, DIM);
                text_rot(p, pos2(r.left() + 12.0, r.top() + 40.0), Align2::LEFT_CENTER, big, display(22.0), *col, 0.0);
                text_rot(
                    p,
                    pos2(r.left() + 12.0, r.top() + 62.0),
                    Align2::LEFT_CENTER,
                    &clip_text(p, sub, body(11.5), r.width() - 20.0),
                    body(11.5),
                    DIM,
                    0.0,
                );
            }
            y += (6 / cols) as f32 * (th + 8.0) + 8.0;
            // recent form
            let last: Vec<&&Rec> = shown.iter().rev().take(30).collect();
            let mut t10 = Tally::default();
            for r in last.iter().take(10) {
                t10.add(r.won);
            }
            label(p, pos2(x0, y + 8.0), Align2::LEFT_CENTER, "Recent form", 10.5, DIM);
            text_rot(
                p,
                pos2(x1, y + 8.0),
                Align2::RIGHT_CENTER,
                &format!("last 10: {}–{}", t10.w, t10.l),
                bold(13.0),
                pct_col(&t10),
                0.0,
            );
            y += 22.0;
            let per = 15usize;
            let sq = ((x1 - x0) / per as f32 - 4.0).min(24.0);
            for (k, r) in last.iter().rev().enumerate() {
                let c = Rect::from_min_size(
                    pos2(x0 + (k % per) as f32 * (sq + 4.0), y + (k / per) as f32 * (sq + 4.0)),
                    vec2(sq, sq),
                );
                p.rect_filled(c, 2.0, alpha(if r.won { OK } else { OPP }, 0.85));
                p.text(c.center(), Align2::CENTER_CENTER, if r.won { "W" } else { "L" }, bold(10.5), BG0);
            }
            y += last.len().div_ceil(per) as f32 * (sq + 4.0) + 4.0;
            text_rot(
                p,
                pos2(x0, y + 6.0),
                Align2::LEFT_CENTER,
                "oldest → newest of your last 30 games",
                body(11.5),
                DIM,
                0.0,
            );
            y += 24.0;
            // the tables
            let deck_rows = s.decks(now);
            let deck_lab = |r: &Row| {
                let leg = s
                    .recs
                    .iter()
                    .find(|x| x.deck == r.key)
                    .map(|x| stats::name_of(&x.legend, true))
                    .unwrap_or_default();
                format!("{}  ·  {leg}", r.key)
            };
            y = self.stat_rows(
                p,
                x0,
                x1,
                y,
                "Your decks",
                "tap one to see only its games",
                &deck_rows,
                &deck_lab,
                |i| Some(Btn::StatsDeck(i as u16)),
                s.deck.as_ref(),
                fr,
            );
            let mu_rows = stats::by(&shown, |r| r.opp_legend.clone());
            y = self.stat_rows(
                p,
                x0,
                x1,
                y,
                "Matchups",
                "by the opponent's legend",
                &mu_rows,
                &|r: &Row| stats::name_of(&r.key, false),
                |_| None,
                None,
                fr,
            );
            let bf_rows = stats::by(&shown, |r| r.bf.clone());
            y = self.stat_rows(
                p,
                x0,
                x1,
                y,
                "Your battlefields",
                "when you played each",
                &bf_rows,
                &|r: &Row| stats::name_of(&r.key, false),
                |_| None,
                None,
                fr,
            );
            y + 8.0
        });
    }

    /// One stats table on a phone: a two-line row per entry. Returns the y under it.
    #[allow(clippy::too_many_arguments)]
    fn stat_rows(
        &self,
        p: &Painter,
        x0: f32,
        x1: f32,
        mut y: f32,
        title: &str,
        sub: &str,
        rows: &[Row],
        name: &dyn Fn(&Row) -> String,
        click: impl Fn(usize) -> Option<Btn>,
        on: Option<&String>,
        fr: &mut Frame,
    ) -> f32 {
        let tr = text_rot(p, pos2(x0, y + 12.0), Align2::LEFT_CENTER, title, bold(15.0), GOLD2, 0.0);
        text_rot(
            p,
            pos2(tr.right() + 8.0, y + 13.0),
            Align2::LEFT_CENTER,
            &clip_text(p, sub, body(11.5), x1 - tr.right() - 10.0),
            body(11.5),
            DIM,
            0.0,
        );
        y += 28.0;
        if rows.is_empty() {
            text_rot(p, pos2(x0, y + 10.0), Align2::LEFT_CENTER, "–", body(14.0), DIM, 0.0);
            return y + 30.0;
        }
        for (i, row) in rows.iter().enumerate() {
            let rr = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 50.0));
            y += 54.0;
            let b = click(i);
            let sel = on == Some(&row.key);
            row_box(p, rr, sel, b.is_some_and(|b| self.cur_hover == Some(Hit::Btn(b))));
            if let Some(pct) = row.all.pct() {
                p.rect_filled(
                    Rect::from_min_size(rr.min, vec2(rr.width() * pct / 100.0, rr.height())),
                    2.0,
                    alpha(pct_col(&row.all), 0.07),
                );
            }
            if let Some(b) = b {
                fr.hits.push((rr, Hit::Btn(b), false));
            }
            let pr = text_rot(
                p,
                pos2(rr.right() - 12.0, rr.top() + 17.0),
                Align2::RIGHT_CENTER,
                &pct_txt(&row.all),
                bold(15.0),
                pct_col(&row.all),
                0.0,
            );
            text_rot(
                p,
                pos2(rr.left() + 12.0, rr.top() + 17.0),
                Align2::LEFT_CENTER,
                &clip_text(p, &name(row), bold(13.5), pr.left() - rr.left() - 24.0),
                bold(13.5),
                TXT,
                0.0,
            );
            let line = format!(
                "{} games · {}–{} · first {} · second {}",
                row.all.n(),
                row.all.w,
                row.all.l,
                pct_txt(&row.first),
                pct_txt(&row.second)
            );
            text_rot(
                p,
                pos2(rr.left() + 12.0, rr.top() + 36.0),
                Align2::LEFT_CENTER,
                &clip_text(p, &line, body(12.0), rr.width() - 24.0),
                body(12.0),
                DIM,
                0.0,
            );
        }
        y + 10.0
    }

    /// A titled, scrolling table of rows: name, games, W–L, win %, going first, going second.
    #[allow(clippy::too_many_arguments)]
    fn stat_table(
        &self,
        p: &Painter,
        r: Rect,
        title: &str,
        sub: &str,
        rows: &[Row],
        name: &dyn Fn(&Row) -> String,
        k: usize,
        scroll: f32,
        click: impl Fn(usize) -> Option<Btn>,
        on: Option<&String>,
        fr: &mut Frame,
    ) {
        panel(p, r, 10.0, LINE);
        let tr = text_rot(p, pos2(r.left() + 16.0, r.top() + 20.0), Align2::LEFT_CENTER, title, bold(15.0), GOLD2, 0.0);
        text_rot(
            p,
            pos2(tr.right() + 10.0, r.top() + 21.0),
            Align2::LEFT_CENTER,
            &clip_text(p, sub, body(12.0), r.right() - tr.right() - 30.0),
            body(12.0),
            DIM,
            0.0,
        );
        let cols = [("Games", 58.0), ("W–L", 64.0), ("Win", 54.0), ("First", 54.0), ("Second", 60.0)];
        let cw: f32 = cols.iter().map(|c| c.1).sum();
        let hy = r.top() + 44.0;
        let mut cx = r.right() - 14.0 - cw;
        for (lab, wd) in cols {
            label(p, pos2(cx + wd - 4.0, hy), Align2::RIGHT_CENTER, lab, 10.0, DIM);
            cx += wd;
        }
        let list = Rect::from_min_max(pos2(r.left() + 8.0, hy + 12.0), pos2(r.right() - 8.0, r.bottom() - 8.0));

        let pc = p.with_clip_rect(list);
        let max = (rows.len() as f32 * ROW_H - list.height()).max(0.0);
        fr.bscroll.push((list, k, max));
        let sc = scroll.min(max);
        for (i, row) in rows.iter().enumerate() {
            let y = list.top() + i as f32 * ROW_H - sc;
            if y + ROW_H < list.top() || y > list.bottom() {
                continue;
            }
            let rr = Rect::from_min_size(pos2(list.left(), y), vec2(list.width(), ROW_H - 3.0));
            let b = click(i);
            let hv = b.is_some_and(|b| self.cur_hover == Some(Hit::Btn(b)));
            let sel = on == Some(&row.key);
            if b.is_some() || sel {
                row_box(&pc, rr, sel, hv);
            }
            if let Some(b) = b {
                fr.hits.push((rr.intersect(list), Hit::Btn(b), false));
            }
            // the win rate as a faint bar behind the row
            if let Some(pct) = row.all.pct() {
                pc.rect_filled(
                    Rect::from_min_size(rr.min, vec2(rr.width() * pct / 100.0, rr.height())),
                    2.0,
                    alpha(pct_col(&row.all), 0.07),
                );
            }
            let name_w = list.width() - cw - 24.0;
            text_rot(
                &pc,
                pos2(rr.left() + 10.0, rr.center().y),
                Align2::LEFT_CENTER,
                &clip_text(&pc, &name(row), body(13.5), name_w),
                body(13.5),
                TXT,
                0.0,
            );
            let vals = [
                (format!("{}", row.all.n()), TXT),
                (format!("{}–{}", row.all.w, row.all.l), TXT),
                (pct_txt(&row.all), pct_col(&row.all)),
                (pct_txt(&row.first), pct_col(&row.first)),
                (pct_txt(&row.second), pct_col(&row.second)),
            ];
            let mut cx = list.right() - 6.0 - cw;
            for ((v, col), (_, wd)) in vals.iter().zip(cols.iter()) {
                text_rot(&pc, pos2(cx + wd - 4.0, rr.center().y), Align2::RIGHT_CENTER, v, bold(13.0), *col, 0.0);
                cx += wd;
            }
        }
        if rows.is_empty() {
            text_rot(p, list.center(), Align2::CENTER_CENTER, "–", body(14.0), DIM, 0.0);
        }
    }
}
