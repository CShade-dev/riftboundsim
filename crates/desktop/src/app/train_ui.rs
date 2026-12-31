//! The Train page: Hard practises against itself (`rb_engine::train`), for as long as you let it.
//! A version that beats the best so far takes over Hard, once the run ends or right away when
//! nothing else is using it. Everything's in `brain/` in the data folder. Desktop only: a phone
//! plays with the network that comes with the app.

use super::shell::{GUTTER, MARGIN};
use super::*;
use rb_engine::brain;
use rb_engine::train::{self, Exam, Log, Phase as Stage, Progress, Settings, Shared, Store};
use std::sync::atomic::Ordering;
use std::sync::Arc;

const TIMES: [(&str, u64); 4] = [("1 h", 3600), ("4 h", 4 * 3600), ("8 h", 8 * 3600), ("Until I Stop", 0)];

pub(super) struct TrainPage {
    time: u8,
    /// use all cores but one, or half
    half: bool,
    job: Option<Arc<Shared>>,
    started: f64,
    log: Log,
    last: Progress,
    error: Option<String>,
    /// a new best waits on disk until nothing's using Hard
    waiting: bool,
    asking: bool,
    trained: bool,
}
fn store() -> Store {
    Store(library::data_dir().join("brain"))
}
fn cores() -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get())
}

impl TrainPage {
    /// At start: put the network trained here in use.
    pub fn load() -> TrainPage {
        let s = store();
        let best = if cfg!(test) { None } else { s.best() };
        let trained = best.is_some();
        if trained {
            brain::install(best);
        }
        TrainPage {
            time: 2,
            half: false,
            job: None,
            started: 0.0,
            log: if cfg!(test) { Log::default() } else { s.log() },
            last: Progress::default(),
            error: None,
            waiting: false,
            asking: false,
            trained,
        }
    }
    pub fn running(&self) -> bool {
        self.job.is_some()
    }
    #[cfg(test)]
    pub fn exams(&self) -> usize {
        self.log.exams.len()
    }
    /// The app is closing: let the run save what it has.
    pub fn close(&mut self) {
        let Some(j) = self.job.take() else { return };
        j.stop.store(true, Ordering::Relaxed);
        let t = std::time::Instant::now();
        while j.done.lock().unwrap().is_none() && t.elapsed().as_secs() < 5 {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    pub fn home_label(&self) -> String {
        match &self.job {
            Some(j) if j.pause.load(Ordering::Relaxed) => "Training paused".into(),
            Some(_) => "Training Hard…".into(),
            None => "Train Hard AI".into(),
        }
    }
    fn threads(&self) -> usize {
        if self.half {
            cores().div_ceil(2)
        } else {
            cores().saturating_sub(1).max(1)
        }
    }
}
impl Drop for TrainPage {
    fn drop(&mut self) {
        if let Some(j) = &self.job {
            j.stop.store(true, Ordering::Relaxed);
        }
    }
}
fn hm(s: u64) -> String {
    if s < 3600 {
        format!("{} min", s / 60)
    } else {
        format!("{} h {:02} min", s / 3600, s % 3600 / 60)
    }
}
fn pct(w: u32, n: u32) -> f64 {
    w as f64 * 100.0 / n.max(1) as f64
}

impl App {
    pub(super) fn on_train_btn(&mut self, b: Btn, ctx: &egui::Context, now: f64) {
        let Btn::Tr(k) = b else { return };
        let busy = self.theory.as_ref().is_some_and(|t| t.running())
            || self.upgrade.as_ref().is_some_and(|u| u.running())
            || self.speed_job.is_some();
        let t = &mut self.train;
        if k != 4 && k != 5 {
            t.asking = false;
        }
        match k {
            0 => {
                self.screen = Screen::Train;
                self.overlay = None;
            }
            1 => self.screen = Screen::Menu,
            2 if t.running() => {}
            2 if busy => self.toast("A search is running. Start training when it's done.".into(), WARN, now),
            2 => {
                let st = Settings {
                    secs: TIMES[t.time as usize % 4].1,
                    threads: if cfg!(test) { 2 } else { t.threads() },
                    practice: if cfg!(test) { 0.5 } else { Settings::default().practice },
                    exam: if cfg!(test) { (4, 4) } else { Settings::default().exam },
                    check: if cfg!(test) { 4 } else { Settings::default().check },
                    original: if cfg!(test) { 2 } else { Settings::default().original },
                    tiny: cfg!(test),
                };
                let sh = Arc::new(Shared::default());
                let s2 = sh.clone();
                std::thread::spawn(move || {
                    let _awake = crate::awake::KeepAwake::new();
                    train::run(&st, &store(), &s2);
                });
                t.job = Some(sh);
                t.started = now;
                t.error = None;
                t.last = Progress { log: t.log.clone(), ..Progress::default() };
            }
            3 => {
                if let Some(j) = &t.job {
                    j.stop.store(true, Ordering::Relaxed);
                }
            }
            4 if !t.running() => t.asking = !t.asking,
            5 if t.asking && !t.running() => {
                store().clear();
                brain::install(None);
                t.log = Log::default();
                t.last = Progress::default();
                (t.asking, t.trained, t.waiting) = (false, false, false);
                self.toast("Hard is back to how it came with the app.".into(), OK, now);
            }
            6 => {
                ctx.copy_text(store().best_path().display().to_string());
                self.toast("Copied where the trained AI's file is.".into(), ME, now);
            }
            10..=13 if !t.running() => t.time = k - 10,
            20 | 21 if !t.running() => t.half = k == 21,
            _ => {}
        }
    }

    pub(super) fn poll_train(&mut self, ctx: &egui::Context, now: f64) {
        // Hard is in use by a search or a game: a new version waits (the game would change under you)
        let playing = matches!(self.screen, Screen::Game) && self.g.is_some();
        let busy = playing
            || self.theory.as_ref().is_some_and(|t| t.running())
            || self.upgrade.as_ref().is_some_and(|u| u.running());
        let t = &mut self.train;
        if let Some(j) = t.job.clone() {
            // your game needs the computer more
            j.pause.store(playing, Ordering::Relaxed);
            t.last = j.progress.lock().unwrap().clone();
            t.log = t.last.log.clone();
            t.waiting |= j.fresh.swap(false, Ordering::Relaxed);
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
            if let Some(r) = j.done.lock().unwrap().take() {
                t.job = None;
                let kept = t.log.exams.iter().filter(|e| e.kept).count();
                let m = match r {
                    Ok(()) => (format!("Training stopped and saved. New versions kept so far: {kept}."), OK),
                    Err(e) => {
                        t.error = Some(e.clone());
                        (e, OPP)
                    }
                };
                self.toast(m.0, m.1, now);
            }
        }
        let t = &mut self.train;
        if t.waiting && !busy {
            t.waiting = false;
            if let Some(n) = store().best() {
                brain::install(Some(n));
                t.trained = true;
                self.toast("Hard just got better: a new version beat the old one.".into(), OK, now);
            }
        }
    }

    pub(super) fn train_input(
        &mut self,
        ctx: &egui::Context,
        resp: &egui::Response,
        pointer: Option<Pos2>,
        fr: &Frame,
        now: f64,
    ) {
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.screen = Screen::Menu;
            return;
        }
        if resp.clicked() {
            if let Some(Hit::Btn(b)) = pointer.and_then(|pos| phone::pick(pos, &fr.hits)) {
                self.on_train_btn(b, ctx, now);
            }
        }
    }

    pub(super) fn draw_train(&self, p: &Painter, full: Rect, now: f64, fr: &mut Frame) {
        if self.form.phone() {
            // (only by turning a desktop window into a phone-sized one)
            let (_, bd) = self.ph_head(p, full, Some(Btn::Tr(1)), "Train", fr);
            let at = pos2(bd.left() + 16.0, bd.top() + 12.0);
            let t = "Training needs a computer and a bigger window. It keeps going if it was already started.";
            text_wrap(p, at, bd.width() - 32.0, t, body(14.0), DIM, 0.0, at);
            return;
        }
        let t = &self.train;
        let w = (full.width() - MARGIN * 2.0).min(1240.0);
        let x = full.center().x - w / 2.0;
        let (row, _) = self.page_head(p, x, x + w, full.top(), Some(("Play", Btn::Tr(1))), "Train the Hard AI", "", fr);
        let area = Rect::from_min_max(pos2(x, row.bottom()), pos2(x + w, full.bottom() - MARGIN));
        let left = Rect::from_min_size(area.min, vec2(380.0, area.height()));
        panel(p, left, 3.0, LINE);
        let (x0, x1) = (left.left() + 20.0, left.right() - 20.0);
        let wrap = |s: &str, f: egui::FontId, c: Color32, y: f32| {
            text_wrap(p, pos2(x0, y), x1 - x0, s, f, c, 0.0, pos2(x0, y))
        };
        let mut y = left.top() + 18.0;
        let n0 = fr.hits.len();
        let times = TIMES.map(|t| t.0.to_string());
        let note = "You can stop any time and carry on another night. Longer runs find more.";
        y = self.ph_options(
            p,
            x0,
            x1,
            y,
            "Train for",
            &times,
            t.time as usize,
            &[10, 11, 12, 13].map(Btn::Tr),
            note,
            None,
            fr,
        ) + 6.0;
        let use_ = ["All But One".to_string(), "Half".to_string()];
        let c = t.threads();
        let note = format!(
            "{c} of this computer's {} cores. It pauses while you play, and keeps the computer awake.",
            cores()
        );
        y = self.ph_options(
            p,
            x0,
            x1,
            y,
            "Processor",
            &use_,
            usize::from(t.half),
            &[20, 21].map(Btn::Tr),
            &note,
            None,
            fr,
        ) + 8.0;
        if let Some(j) = &t.job {
            // (the settings stay in view while it runs, but don't answer)
            fr.hits.truncate(n0);
            let el = (now - t.started).max(0.0) as u64;
            label(p, pos2(x0, y + 8.0), Align2::LEFT_CENTER, "Training", 10.5, GOLD2);
            let games = goldfish_ui::thou(j.games.load(Ordering::Relaxed) as u32);
            let r = format!("{} · {games} practice games", hm(el));
            text_rot(p, pos2(x1, y + 8.0), Align2::RIGHT_CENTER, &r, body(12.0), DIM, 0.0);
            y += 22.0;
            let bar = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 8.0));
            p.rect_filled(bar, 4.0, Color32::from_rgb(20, 22, 26));
            let f = t.last.frac.clamp(0.01, 1.0);
            p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * f, 8.0)), 4.0, GOLD);
            y += 18.0;
            let (won, of) = t.last.exam;
            let s = match t.last.phase {
                Stage::Practice => "Practising: playing itself and studying the games".to_string(),
                Stage::Check => format!("Quick check against the best so far: won {won} of {of}"),
                Stage::Exam if of == 0 => "Exam: against the best version so far".into(),
                Stage::Exam => format!("Exam against the best so far: won {won} of {of}"),
                Stage::Original => format!("New best! Measuring it against the original Hard: {won} of {of}"),
            };
            y += wrap(&s, body(13.0), TXT, y) + 12.0;
            let stopping = j.stop.load(Ordering::Relaxed);
            let lab = if stopping { "Saving…" } else { "Stop and Save" };
            self.ph_button(p, x0, x1, y, lab, Btn::Tr(3), slate(), !stopping, fr);
        } else {
            let lab = if t.log.games > 0 { "Keep Training" } else { "Start Training" };
            y = self.ph_button(p, x0, x1, y, lab, Btn::Tr(2), accent(), true, fr) + 6.0;
            if let Some(e) = &t.error {
                y += wrap(e, body(13.0), WARN, y) + 8.0;
            }
            if t.trained || t.log.games > 0 {
                if t.asking {
                    y += wrap("Forget all training on this computer?", bold(13.5), TXT, y) + 8.0;
                    let b = [("Yes, Forget", Btn::Tr(5), red(), true), ("Keep It", Btn::Tr(4), slate(), true)];
                    self.ph_button_row(p, x0, x1, y, &b, fr);
                } else {
                    let b =
                        [("Copy File Path", Btn::Tr(6), slate(), t.trained), ("Start Over", Btn::Tr(4), slate(), true)];
                    self.ph_button_row(p, x0, x1, y, &b, fr);
                }
            }
        }
        let right = Rect::from_min_max(pos2(left.right() + GUTTER, area.top()), area.max);
        panel(p, right, 3.0, LINE);
        self.draw_train_results(p, right.shrink2(vec2(24.0, 18.0)), fr);
    }

    fn draw_train_results(&self, p: &Painter, r: Rect, fr: &mut Frame) {
        let t = &self.train;
        let (x0, mut y) = (r.left(), r.top());
        let wrap = |s: &str, f: egui::FontId, c: Color32, y: f32| {
            text_wrap(p, pos2(x0, y), r.width(), s, f, c, 0.0, pos2(x0, y))
        };
        // ---- how good it is now
        label(p, pos2(x0, y + 8.0), Align2::LEFT_CENTER, "Hard now, against the original Hard", 10.5, GOLD2);
        y += 22.0;
        let measured: Vec<&Exam> = t.log.exams.iter().filter(|e| e.kept && e.original.is_some()).collect();
        match measured.last().and_then(|e| e.original) {
            Some((w, n)) => {
                let tr = text_rot(
                    p,
                    pos2(x0, y + 20.0),
                    Align2::LEFT_CENTER,
                    &format!("{:.0}%", pct(w, n)),
                    bold(34.0),
                    OK,
                    0.0,
                );
                let s = format!("of {n} games won (give or take {:.0})", train::margin(w, n) * 100.0);
                text_rot(p, pos2(tr.right() + 12.0, y + 23.0), Align2::LEFT_CENTER, &s, body(14.0), DIM, 0.0);
                y += 48.0;
            }
            None => {
                let s = if t.trained {
                    "A version trained here is in use. Its strength shows once it has been measured."
                } else {
                    "Nothing trained on this computer yet. Hard already plays with what it learned before the app was built: that version won 61% of 400 games against the original."
                };
                y += wrap(s, body(14.0), TXT, y) + 14.0;
            }
        }
        // ---- the climb
        let ch = Rect::from_min_size(pos2(x0, y), vec2(r.width(), 170.0));
        draw_climb(p, ch, &measured);
        y = ch.bottom() + 16.0;
        // ---- the exams
        label(p, pos2(x0, y + 8.0), Align2::LEFT_CENTER, "Exams", 10.5, GOLD2);
        let s = format!("{} practice games · {} of training", goldfish_ui::thou(t.log.games as u32), hm(t.log.secs));
        text_rot(p, pos2(r.right(), y + 8.0), Align2::RIGHT_CENTER, &s, body(12.0), DIM, 0.0);
        y += 24.0;
        let foot = "Each exam is fresh games on the same deals from both seats, a quarter of them with decks it never practised. A version only takes over when its win rate is clearly above half. Progress comes in small steps, so a new version can take more than one night. What it learned is kept either way.";
        let fh = p.layout(foot.into(), body(12.0), DIM, r.width()).size().y;
        let bottom = r.bottom() - fh - 10.0;
        if t.log.exams.is_empty() {
            wrap("None yet. The first comes after a round of practice.", body(13.0), DIM, y);
        }
        for e in t.log.exams.iter().rev() {
            if y + 30.0 > bottom {
                break;
            }
            let row = Rect::from_min_size(pos2(x0, y), vec2(r.width(), 27.0));
            p.rect_filled(row, 3.0, alpha(if e.kept { OK } else { Color32::WHITE }, if e.kept { 0.09 } else { 0.03 }));
            let cy = row.center().y;
            let (m, c) = if e.kept { ("✓", OK) } else { ("–", DIM) };
            p.text(pos2(x0 + 14.0, cy), Align2::CENTER_CENTER, m, bold(14.0), c);
            let of = goldfish_ui::thou(e.games);
            let s = format!(
                "Won {:.1}% of {of} {}against the best so far",
                e.rate() * 100.0,
                if e.quick { "quick games " } else { "" }
            );
            text_rot(p, pos2(x0 + 30.0, cy), Align2::LEFT_CENTER, &s, body(13.0), TXT, 0.0);
            let s = match (e.kept, e.original) {
                (true, Some((w, n))) => format!("New best · {:.0}% against the original", pct(w, n)),
                (true, None) => "New best".into(),
                _ if e.quick => "Practise more first".into(),
                _ => "Not clearly better".into(),
            };
            text_rot(p, pos2(row.right() - 10.0, cy), Align2::RIGHT_CENTER, &s, bold(12.5), c, 0.0);
            y += 30.0;
        }
        wrap(foot, body(12.0), alpha(DIM, 0.85), r.bottom() - fh);
        if let Some((a, b)) = t.last.reads {
            fr.tip(
                ch,
                format!(
                    "It names the winner of {:.0}% of positions it hasn't studied; the original weights name {:.0}%.",
                    a * 100.0,
                    b * 100.0
                ),
            );
        }
    }

    /// Screenshots: `train` (before), `train_run` and `train_done` (made-up numbers).
    pub(super) fn scene_train(&mut self, s: &str) {
        self.screen = Screen::Train;
        if s == "train" {
            return;
        }
        let e = |won, games, kept, original| Exam {
            when: 0,
            practice: 0,
            won,
            games,
            kept,
            original,
            quick: games == 3000,
        };
        let log = Log {
            exams: vec![
                e(231, 400, true, Some((228, 400))),
                e(1572, 3000, false, None),
                e(318, 600, false, None),
                e(452, 800, true, Some((239, 400))),
                e(612, 1200, false, None),
                e(601, 1200, false, None),
                e(224, 400, true, Some((251, 400))),
                e(103, 200, false, None),
            ],
            games: 1_284_300,
            secs: 7 * 3600 + 1500,
            met: 1,
        };
        self.train.log = log.clone();
        self.train.trained = true;
        self.train.last = Progress { phase: Stage::Exam, frac: 0.35, exam: (212, 400), log, reads: Some((0.84, 0.7)) };
        if s == "train_run" {
            let sh = Shared::default();
            *sh.progress.lock().unwrap() = self.train.last.clone();
            sh.games.store(183_204, Ordering::Relaxed);
            self.train.job = Some(Arc::new(sh));
            self.train.started = -5000.0;
        }
    }
}

/// Win rate against the original Hard, version by version, with its margin.
fn draw_climb(p: &Painter, r: Rect, v: &[&Exam]) {
    p.rect_filled(r, 4.0, Color32::from_rgb(16, 18, 22));
    let pts: Vec<(f32, f32)> = v
        .iter()
        .filter_map(|e| e.original)
        .map(|(w, n)| (w as f32 / n.max(1) as f32, train::margin(w, n) as f32))
        .collect();
    let top = pts.iter().map(|x| x.0 + x.1).fold(0.70f32, f32::max).min(1.0);
    let (lo, plot) = (0.4, Rect::from_min_max(r.min + vec2(48.0, 14.0), r.max - vec2(18.0, 24.0)));
    let yy = |f: f32| plot.bottom() - (f - lo) / (top - lo) * plot.height();
    let mut g = 0.4;
    while g <= top + 0.001 {
        let half = (g - 0.5).abs() < 0.01;
        p.line_segment(
            [pos2(plot.left(), yy(g)), pos2(plot.right(), yy(g))],
            Stroke::new(1.0, alpha(if half { GOLD } else { LINE }, if half { 0.6 } else { 0.5 })),
        );
        let t = format!("{:.0}%", g * 100.0);
        p.text(pos2(plot.left() - 8.0, yy(g)), Align2::RIGHT_CENTER, t, body(11.5), if half { GOLD2 } else { DIM });
        g += 0.1;
    }
    p.text(pos2(plot.right(), yy(0.5) + 9.0), Align2::RIGHT_CENTER, "Original Hard", body(11.5), alpha(GOLD2, 0.8));
    if pts.is_empty() {
        p.text(
            pos2(plot.center().x, yy(0.6)),
            Align2::CENTER_CENTER,
            "Each new best adds a point here",
            body(13.0),
            DIM,
        );
        return;
    }
    let xx = |k: usize| plot.left() + plot.width() * (k as f32 + 1.0) / (pts.len() as f32 + 0.5);
    let mut last = pos2(plot.left(), yy(0.5));
    for (k, (w, m)) in pts.iter().enumerate() {
        let c = pos2(xx(k), yy(*w));
        p.line_segment([last, c], Stroke::new(2.0, OK));
        p.line_segment([pos2(c.x, yy(w - m)), pos2(c.x, yy((w + m).min(top)))], Stroke::new(1.0, alpha(OK, 0.5)));
        p.circle_filled(c, 4.0, OK);
        p.text(pos2(c.x, plot.bottom() + 12.0), Align2::CENTER_CENTER, format!("{}", k + 1), body(11.5), DIM);
        last = c;
    }
}
