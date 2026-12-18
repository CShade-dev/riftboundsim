//! Puzzles: a daily puzzle (the same one for everyone that day), the calendar of past days, your
//! streak, and Endless (puzzle after puzzle at one level). A puzzle is a position from a real game
//! where you can force a win: this turn, or by the end of your next one. The puzzles come with the
//! app (`rb_engine::puzzle`, mined from AI games by `examples/puzzles.rs`).
//!
//! In a puzzle the opponent does nothing (Easy: they have no cards), answers with its best reply
//! (Medium and Hard one-turn puzzles: their hand face up), or plays as the Normal AI (two-turn
//! puzzles). Restart as often as you like; Show Solution plays the winning line, and then that day
//! doesn't count toward your streak. Puzzles don't go into Stats or Replays.

use super::*;
use rb_engine::puzzle::{self, Level, Opp, Puzzle};
use rb_engine::replay::Input;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Where a puzzle stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Run {
    Playing,
    Solved,
    Failed,
    Showing,
    Shown,
}

/// The puzzle on the board.
pub(super) struct PuzzleRun {
    pub p: &'static Puzzle,
    /// The daily puzzle of this day, or None in Endless.
    pub day: Option<i64>,
    pub endless: Option<Level>,
    pub start: Game,
    pub deadline: u32,
    /// Attempts so far (1 for the first).
    pub tries: u32,
    pub state: Run,
    pub revealed: bool,
    /// Next solution step while showing it.
    pub show_at: usize,
    /// The opponent's best reply, being worked out.
    pub thinking: Option<(std::sync::mpsc::Receiver<Option<Input>>, u64)>,
}

/// How a day went.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub(super) enum Day {
    Solved(u32),
    Revealed,
    Tried(u32),
}

/// Saved: each day's result and Endless's best scores.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct PuzzleLog {
    pub days: BTreeMap<i64, Day>,
    /// Best Endless score at Easy, Medium, Hard.
    pub best: [u32; 3],
    /// Puzzles solved in Endless (so the next one is new), per level.
    #[serde(default)]
    pub done: Vec<String>,
}

/// The Puzzles page.
pub(super) struct PuzzlesPage {
    pub log: PuzzleLog,
    /// The month the calendar shows (year, month).
    pub month: (i32, u32),
    /// The day picked on the calendar.
    pub sel: i64,
    pub level: Level,
    /// The Endless run going: its score.
    pub score: u32,
    /// Each puzzle's position, worked out once: (your points, theirs, your legend, theirs, cards in their hand).
    pub cache: std::cell::RefCell<HashMap<String, (i32, i32, Option<Cid>, Option<Cid>, usize)>>,
}
impl Default for PuzzlesPage {
    fn default() -> Self {
        let t = today();
        let (y, m, _) = puzzle::date_of(t);
        PuzzlesPage { log: load(), month: (y, m), sel: t, level: Level::Easy, score: 0, cache: Default::default() }
    }
}

fn path() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("RB_PUZZLES_FILE") {
        return p.into();
    }
    crate::library::data_dir().join("puzzles.json")
}
fn load() -> PuzzleLog {
    let Ok(s) = std::fs::read_to_string(path()) else { return PuzzleLog::default() };
    // a file that doesn't read is kept (puzzles.json.bak) before the next result writes over it
    serde_json::from_str(&s).unwrap_or_else(|_| {
        let _ = std::fs::copy(path(), path().with_extension("json.bak"));
        PuzzleLog::default()
    })
}
/// Written whole and then swapped in, so the app closing mid-write (iOS can) never leaves half a file.
fn save(l: &PuzzleLog) {
    let p = path();
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = p.with_extension("json.tmp");
    if std::fs::write(&tmp, serde_json::to_string(l).unwrap_or_default()).is_ok() {
        let _ = std::fs::rename(&tmp, &p);
    }
}

/// Today's day number, in your time zone (RB_TODAY=YYYY-MM-DD pretends).
pub(super) fn today() -> i64 {
    if let Some((y, m, d)) = std::env::var("RB_TODAY").ok().and_then(|v| {
        let mut it = v.split('-');
        Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?.parse().ok()?))
    }) {
        return puzzle::day_of(y, m, d);
    }
    use chrono::Datelike;
    let n = chrono::Local::now().date_naive();
    puzzle::day_of(n.year(), n.month(), n.day())
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
/// "Monday, December 14".
pub(super) fn long_date(day: i64) -> String {
    let (_, m, d) = puzzle::date_of(day);
    format!("{}, {} {d}", puzzle::WEEKDAYS[puzzle::weekday(day)], MONTHS[(m - 1) as usize])
}
pub(super) fn level_col(l: Level) -> Color32 {
    match l {
        Level::Easy => OK,
        Level::Medium => GOLD2,
        Level::Hard => OPP,
    }
}
fn opp_line(p: &Puzzle) -> &'static str {
    match p.opp {
        Opp::Passive => "They have no cards",
        Opp::Best => "Their hand is face up, and they answer with their best reply",
        Opp::Ai => "Their hand is face up, and they play their turn as the Normal AI",
    }
}

impl PuzzleLog {
    /// Days solved in a row, up to today (or yesterday, while today's isn't solved yet).
    pub fn streak(&self, today: i64) -> u32 {
        let ok = |d: i64| matches!(self.days.get(&d), Some(Day::Solved(_)));
        let mut d = if ok(today) { today } else { today - 1 };
        let mut n = 0;
        while d >= 0 && ok(d) {
            n += 1;
            d -= 1;
        }
        n
    }
    pub fn best_streak(&self) -> u32 {
        let (mut best, mut run, mut last) = (0, 0, i64::MIN);
        for (&d, r) in &self.days {
            if matches!(r, Day::Solved(_)) {
                run = if d == last + 1 { run + 1 } else { 1 };
                last = d;
                best = best.max(run);
            } else {
                run = 0;
                last = i64::MIN;
            }
        }
        best
    }
    pub fn solved(&self) -> usize {
        self.days.values().filter(|r| matches!(r, Day::Solved(_))).count()
    }
}

impl App {
    pub(super) fn open_puzzles(&mut self) {
        self.screen = Screen::Puzzles;
        self.overlay = None;
        let t = today();
        if self.pz.sel > t {
            self.pz.sel = t;
        }
    }

    /// The position's summary for the page (worked out once per puzzle).
    fn pz_summary(&self, p: &Puzzle) -> (i32, i32, Option<Cid>, Option<Cid>, usize) {
        if let Some(s) = self.pz.cache.borrow().get(&p.id) {
            return *s;
        }
        let s = match p.position() {
            Ok(g) => {
                let o = 1 - p.me;
                (
                    g.players[p.me].points,
                    g.players[o].points,
                    Some(g.players[p.me].legend.id),
                    Some(g.players[o].legend.id),
                    g.players[o].hand.len(),
                )
            }
            Err(_) => (0, 0, None, None, 0),
        };
        self.pz.cache.borrow_mut().insert(p.id.clone(), s);
        s
    }

    /// Start a puzzle: a day's, or Endless's next one.
    pub(super) fn start_puzzle(&mut self, p: &'static Puzzle, day: Option<i64>, endless: Option<Level>, now: f64) {
        let g = match p.position() {
            Ok(g) => g,
            Err(e) => {
                self.toast(format!("This puzzle can't be set up: {e}"), OPP, now);
                return;
            }
        };
        if let (Some(old), true) = (self.g.take(), self.live.is_some()) {
            self.save_live(&old, now);
        }
        self.live = None;
        self.mtch = None;
        self.goldfish = None;
        if let Some(t) = self.table.as_mut() {
            t.playing = false;
        }
        self.seat = p.me;
        let deadline = p.deadline(&g);
        self.toasts.clear();
        self.floats.clear();
        self.ghosts.clear();
        self.pops.clear();
        self.sel = Sel::None;
        self.pick.clear();
        self.prompt_key = None;
        self.amap.clear();
        self.toast(format!("{}. {}.", p.goal(), opp_line(p)), GOLD2, now);
        self.set_names(&g);
        self.last_log_n = g.log_n;
        self.last_fx = g.fx_n;
        self.puzzle = Some(PuzzleRun {
            p,
            day,
            endless,
            start: g.clone(),
            deadline,
            tries: 1,
            state: Run::Playing,
            revealed: false,
            show_at: 0,
            thinking: None,
        });
        self.g = Some(g);
        self.thinking = None;
        self.screen = Screen::Game;
        self.last_change = now;
        self.overlay = None;
        self.end_sounded = false;
        self.ph.drawer = false;
    }

    /// Endless: the next puzzle at the level, one you haven't solved there yet.
    fn next_endless(&mut self, now: f64) {
        let lv = self.pz.level;
        let pool: Vec<&'static Puzzle> = puzzle::bundle().puzzles.iter().filter(|p| p.level == lv).collect();
        if pool.is_empty() {
            self.toast("No puzzles at this level yet.".into(), WARN, now);
            return;
        }
        let mut fresh: Vec<&'static Puzzle> =
            pool.iter().copied().filter(|p| !self.pz.log.done.contains(&p.id)).collect();
        if fresh.is_empty() {
            self.pz.log.done.retain(|id| !pool.iter().any(|p| &p.id == id));
            fresh = pool;
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(7);
        let p = fresh[(stamp ^ (now * 1000.0) as u64) as usize % fresh.len()];
        self.start_puzzle(p, None, Some(lv), now);
    }

    fn leave_puzzle(&mut self) {
        self.puzzle = None;
        self.g = None;
        self.drop_g = true;
        self.thinking = None;
        self.overlay = None;
        self.ph.drawer = false;
        if self.mp.is_none() {
            self.seat = 0;
        }
        self.screen = Screen::Puzzles;
    }

    /// The page's buttons (and Endless's).
    pub(super) fn on_puzzle_btn(&mut self, b: Btn, now: f64) {
        let t = today();
        match b {
            Btn::PzDay(d) => {
                let d = d as i64;
                if (0..=t).contains(&d) {
                    self.pz.sel = d;
                }
            }
            Btn::PzPlay(d) => {
                let d = d as i64;
                if (0..=t).contains(&d) {
                    if let Some(p) = puzzle::daily(d) {
                        self.pz.sel = d;
                        self.start_puzzle(p, Some(d), None, now);
                    }
                }
            }
            Btn::PzMonth(k) => {
                let (y, m) = self.pz.month;
                let (y, m) = if k < 0 {
                    if m == 1 {
                        (y - 1, 12)
                    } else {
                        (y, m - 1)
                    }
                } else if m == 12 {
                    (y + 1, 1)
                } else {
                    (y, m + 1)
                };
                // between the first puzzle's month and this one
                let first = puzzle::date_of(0);
                let last = puzzle::date_of(t);
                if (y, m) >= (first.0, first.1) && (y, m) <= (last.0, last.1) {
                    self.pz.month = (y, m);
                }
            }
            Btn::PzLevel(k) => {
                self.pz.level = Level::ALL[(k as usize).min(2)];
                self.pz.score = 0;
            }
            Btn::PzEndless => {
                self.pz.score = 0;
                self.next_endless(now);
            }
            _ => {}
        }
    }

    /// The buttons of a puzzle in play (on the board, its result card, the drawer).
    pub(super) fn on_puzzle_game_btn(&mut self, g: &mut Game, b: Btn, now: f64) {
        let Some(run) = self.puzzle.as_mut() else { return };
        match b {
            Btn::PzRestart => {
                *g = run.start.clone();
                if run.state != Run::Showing && run.state != Run::Shown {
                    run.tries += 1;
                }
                run.state = Run::Playing;
                run.show_at = 0;
                run.thinking = None;
            }
            Btn::PzShow => {
                *g = run.start.clone();
                run.state = Run::Showing;
                run.show_at = 0;
                run.thinking = None;
                run.revealed = true;
                if let Some(d) = run.day {
                    if !matches!(self.pz.log.days.get(&d), Some(Day::Solved(_))) {
                        self.pz.log.days.insert(d, Day::Revealed);
                        save(&self.pz.log);
                    }
                }
                if run.endless.is_some() {
                    self.pz.score = 0;
                }
            }
            Btn::PzNext => {
                return self.next_endless(now);
            }
            Btn::PzHand => {
                self.overlay = Some(Btn::PzHand);
                self.ph.drawer = false;
                return;
            }
            Btn::PzBack | Btn::Menu | Btn::ToMenu => {
                return self.leave_puzzle();
            }
            _ => return,
        }
        self.overlay = None;
        self.ph.drawer = false;
        self.sel = Sel::None;
        self.pick.clear();
        self.amap.clear();
        self.prompt_key = None;
        self.drag = None;
        self.toasts.clear();
        self.floats.clear();
        self.ghosts.clear();
        self.pops.clear();
        self.spot = None;
        self.banner = None;
        self.last_log_n = g.log_n;
        self.last_fx = g.fx_n;
        self.last_change = now;
        self.end_sounded = false;
    }

    /// Each frame of a puzzle: the result, the opponent's move, the solution playing.
    pub(super) fn puzzle_tick(&mut self, g: &mut Game, now: f64) {
        let (you, foe) = self.seats();
        let since = now - self.last_change;
        let Some(run) = self.puzzle.as_mut() else { return };
        match run.state {
            Run::Showing => {
                if since < 0.8 {
                    return;
                }
                match run.p.solution.get(run.show_at).cloned() {
                    Some(i) => {
                        run.show_at += 1;
                        let _ = puzzle::apply(g, &i);
                        self.changed(g, now);
                    }
                    None => run.state = Run::Shown,
                }
                return;
            }
            Run::Playing => {}
            _ => return,
        }
        // won, lost or out of time
        if g.winner == Some(you) {
            return self.puzzle_done(true);
        }
        if g.winner.is_some() || g.turn_num > run.deadline {
            return self.puzzle_done(false);
        }
        if puzzle::actor(g) == Some(foe) {
            let key = g.log_n ^ ((g.pending.is_some() as u64) << 62);
            match run.p.opp {
                Opp::Passive => {
                    if since > 0.35 {
                        let i = match g.pending_req() {
                            Some(r) => Input::Ans { p: foe, a: ai::ai_choose(g, r) },
                            None => Input::Act { p: foe, a: Action::Pass },
                        };
                        let _ = puzzle::apply(g, &i);
                        self.changed(g, now);
                    }
                }
                Opp::Best if g.active == you => match &run.thinking {
                    None => {
                        let (tx, rx) = std::sync::mpsc::channel();
                        let (gc, deadline) = (g.clone(), run.deadline);
                        let _ = std::thread::Builder::new().stack_size(32 << 20).spawn(move || {
                            let _ = tx.send(puzzle::best_reply(&gc, you, deadline, 3000));
                        });
                        run.thinking = Some((rx, key));
                    }
                    Some((rx, k)) => {
                        if *k != key {
                            run.thinking = None;
                            return;
                        }
                        if since < 0.6 {
                            return;
                        }
                        let Ok(i) = rx.try_recv() else { return };
                        run.thinking = None;
                        let ok = i.is_some_and(|i| puzzle::apply(g, &i));
                        if !ok {
                            let fb = match g.pending_req() {
                                Some(r) => Input::Ans { p: foe, a: ai::ai_choose(g, r) },
                                None => Input::Act { p: foe, a: Action::Pass },
                            };
                            let _ = puzzle::apply(g, &fb);
                        }
                        self.changed(g, now);
                    }
                },
                _ => {
                    if since > if g.active == foe { 0.75 } else { 0.55 } {
                        let pol = ai::Policy::default();
                        ai::ai_step_with(g, [&pol, &pol]);
                        self.changed(g, now);
                    }
                }
            }
            return;
        }
        // you: pass on your own when there's nothing to respond with
        if g.pending_req().is_none()
            && g.priority == Some(you)
            && (!g.chain.is_empty() || g.showdown.is_some())
            && !self.should_stop(g)
        {
            let top_foe = g.chain.last().is_some_and(|t| t.pi == foe);
            if since > if top_foe { 0.9 } else { 0.3 } {
                let _ = g.dispatch(you, Action::Pass);
                self.changed(g, now);
            }
        }
    }

    fn puzzle_done(&mut self, won: bool) {
        let Some(run) = self.puzzle.as_mut() else { return };
        run.state = if won { Run::Solved } else { Run::Failed };
        run.thinking = None;
        if let Some(d) = run.day {
            if !run.revealed {
                let rec = self.pz.log.days.get(&d).copied();
                let new = match (rec, won) {
                    (Some(Day::Solved(n)), _) => Day::Solved(n),
                    (Some(Day::Revealed), _) => Day::Revealed,
                    (_, true) => Day::Solved(run.tries),
                    (_, false) => Day::Tried(run.tries),
                };
                self.pz.log.days.insert(d, new);
            }
        }
        if let (Some(lv), true) = (run.endless, won) {
            if !run.revealed {
                self.pz.score += 1;
                let k = lv as usize;
                self.pz.log.best[k] = self.pz.log.best[k].max(self.pz.score);
                if !self.pz.log.done.contains(&run.p.id) {
                    self.pz.log.done.push(run.p.id.clone());
                }
            }
        }
        save(&self.pz.log);
    }

    /// Today's puzzle is there and not solved yet (a dot on the Puzzles tab).
    pub(super) fn daily_open(&self) -> bool {
        let t = today();
        puzzle::daily(t).is_some() && !matches!(self.pz.log.days.get(&t), Some(Day::Solved(_)) | Some(Day::Revealed))
    }

    /// Show the opponent's cards (a Medium, Hard or two-turn puzzle).
    pub(super) fn puzzle_reveal(&self) -> bool {
        self.puzzle.as_ref().is_some_and(|r| r.p.opp != Opp::Passive)
    }
    /// A puzzle that's over or playing its solution: no prompts, no input on the board.
    pub(super) fn puzzle_locked(&self) -> bool {
        self.puzzle.as_ref().is_some_and(|r| r.state != Run::Playing)
    }

    // ------------------------------------------------------------------ the puzzle on the board

    /// The goal banner over the battlefields, and the result card when it's over.
    pub(super) fn draw_puzzle_layer(&self, p: &Painter, full: Rect, area: Rect, g: &Game, fr: &mut Frame) {
        let Some(run) = &self.puzzle else { return };
        let phone = self.form.phone();
        let (you, _) = self.seats();
        let hv = |b: Btn| self.cur_hover == Some(Hit::Btn(b));
        match run.state {
            Run::Playing | Run::Showing => {
                let showing = run.state == Run::Showing;
                if showing {
                    fr.hits.push((Rect::NOTHING, Hit::Btn(Btn::Cancel), true));
                }
                let goal = if showing {
                    format!("Solution · step {} of {}", run.show_at, run.p.solution.len())
                } else {
                    run.p.goal().to_string()
                };
                // a narrow column (a phone held sideways): the goal over the buttons
                if area.width() < 200.0 {
                    let gh = text_wrap(
                        p,
                        pos2(area.left() + 4.0, area.top()),
                        area.width() - 8.0,
                        &goal,
                        bold(12.5),
                        if showing { ME } else { GOLD2 },
                        0.0,
                        area.center(),
                    );
                    let mut y = area.top() + gh + 4.0;
                    if run.tries > 1 && !showing {
                        label(
                            p,
                            pos2(area.left() + 4.0, y + 6.0),
                            Align2::LEFT_CENTER,
                            &format!("Try {}", run.tries),
                            9.5,
                            DIM,
                        );
                        y += 16.0;
                    }
                    let btns: Vec<(&str, Btn, (Color32, Color32))> = if showing {
                        vec![("Stop", Btn::PzRestart, slate())]
                    } else {
                        vec![("Restart", Btn::PzRestart, slate()), ("Solution", Btn::PzShow, ghost())]
                    };
                    for (lab, b, look) in btns {
                        let br = Rect::from_min_size(pos2(area.left() + 2.0, y + 4.0), vec2(area.width() - 4.0, 34.0));
                        button_look(p, br, lab, look, TXT, hv(b), true, 0.0);
                        fr.hits.push((br, Hit::Btn(b), showing));
                        y = br.bottom() + 2.0;
                    }
                    return;
                }
                let w = area.width().min(if phone { area.width() } else { 760.0 });
                let h = if phone { area.height().max(30.0) } else { 46.0 };
                let r = Rect::from_center_size(pos2(area.center().x, area.top() + h / 2.0), vec2(w, h));
                p.rect_filled(r, 3.0, alpha(BG0, 0.94));
                p.rect_stroke(
                    r,
                    3.0,
                    Stroke::new(1.2, if showing { ME } else { level_col(run.p.level) }),
                    egui::StrokeKind::Inside,
                );
                // the buttons at the right
                let bh = h - if phone { 8.0 } else { 10.0 };
                let mut bx = r.right() - 5.0;
                let btns: Vec<(&str, Btn, (Color32, Color32))> = if showing {
                    vec![("Stop", Btn::PzRestart, slate())]
                } else {
                    vec![
                        (if phone { "Solution" } else { "Show Solution" }, Btn::PzShow, ghost()),
                        ("Restart", Btn::PzRestart, slate()),
                    ]
                };
                for (lab, b, look) in btns {
                    let bw = btn_width(p, lab, bh) - if phone { 14.0 } else { 0.0 };
                    let br = Rect::from_min_size(pos2(bx - bw, r.center().y - bh / 2.0), vec2(bw, bh));
                    button_look(p, br, lab, look, TXT, hv(b), true, 0.0);
                    fr.hits.push((br, Hit::Btn(b), showing));
                    bx = br.left() - 6.0;
                }
                let tx = r.left() + 12.0;
                let tw = bx - tx - 6.0;
                let (line, sub) = if showing {
                    (goal.clone(), String::new())
                } else {
                    let turn = if run.p.turns == 2 {
                        if g.turn_num < run.deadline {
                            " · turn 1 of 2"
                        } else {
                            " · turn 2 of 2"
                        }
                    } else {
                        ""
                    };
                    (
                        format!("{}{turn}", run.p.goal()),
                        format!(
                            "{} · {}{}",
                            match run.day {
                                Some(d) => puzzle::WEEKDAYS[puzzle::weekday(d)].to_string(),
                                None => format!("Endless · score {}", self.pz.score),
                            },
                            run.p.level.name(),
                            if run.tries > 1 { format!(" · try {}", run.tries) } else { String::new() }
                        ),
                    )
                };
                if phone || sub.is_empty() {
                    text_rot(
                        p,
                        pos2(tx, r.center().y),
                        Align2::LEFT_CENTER,
                        &clip_text(p, &line, bold(13.5), tw),
                        bold(13.5),
                        if showing { ME } else { GOLD2 },
                        0.0,
                    );
                } else {
                    text_rot(
                        p,
                        pos2(tx, r.top() + 15.0),
                        Align2::LEFT_CENTER,
                        &clip_text(p, &line, bold(15.0), tw),
                        bold(15.0),
                        GOLD2,
                        0.0,
                    );
                    text_rot(
                        p,
                        pos2(tx, r.top() + 33.0),
                        Align2::LEFT_CENTER,
                        &clip_text(p, &sub, body(12.0), tw),
                        body(12.0),
                        DIM,
                        0.0,
                    );
                }
            }
            state => {
                p.rect_filled(full, 0.0, alpha(Color32::BLACK, 0.66));
                fr.hits.push((Rect::NOTHING, Hit::Btn(Btn::Cancel), true));
                let w = if phone { (full.width() - 24.0).min(360.0) } else { 520.0 };
                let r = Rect::from_center_size(full.center(), vec2(w, if phone { 300.0 } else { 280.0 }));
                frame(p, r, true);
                let (title_s, col) = match state {
                    Run::Solved => ("Solved", GOLD2),
                    Run::Failed => ("Not This Time", OPP),
                    _ => ("That's the Line", ME),
                };
                text_rot(
                    p,
                    pos2(r.center().x, r.top() + 46.0),
                    Align2::CENTER_CENTER,
                    title_s,
                    display(if phone { 32.0 } else { 40.0 }),
                    col,
                    0.0,
                );
                let line1 = match state {
                    Run::Solved => format!(
                        "{} · {}",
                        match run.day {
                            Some(d) => format!("{}'s puzzle", puzzle::WEEKDAYS[puzzle::weekday(d)]),
                            None => "Endless".into(),
                        },
                        if run.tries == 1 { "first try".to_string() } else { format!("in {} tries", run.tries) }
                    ),
                    Run::Failed => {
                        if g.winner.is_some() && g.winner != Some(you) {
                            "The opponent won.".to_string()
                        } else if run.p.turns == 1 {
                            "You didn't win this turn.".into()
                        } else {
                            "You didn't win by the end of your next turn.".into()
                        }
                    }
                    _ => "Restart and play it yourself.".into(),
                };
                let line2 = match (run.day, run.endless) {
                    (Some(_), _) if state == Run::Solved && !run.revealed => format!(
                        "Streak: {} day{}",
                        self.pz.log.streak(today()),
                        if self.pz.log.streak(today()) == 1 { "" } else { "s" }
                    ),
                    (Some(_), _) if run.revealed => "Solution shown: this day won't count toward your streak.".into(),
                    (_, Some(lv)) => {
                        format!("Score {} · best {} at {}", self.pz.score, self.pz.log.best[lv as usize], lv.name())
                    }
                    _ => String::new(),
                };
                text_wrap(
                    p,
                    pos2(r.left() + 24.0, r.top() + 82.0),
                    r.width() - 48.0,
                    &line1,
                    bold(15.0),
                    TXT,
                    0.0,
                    r.center(),
                );
                text_wrap(
                    p,
                    pos2(r.left() + 24.0, r.top() + 108.0),
                    r.width() - 48.0,
                    &line2,
                    body(13.5),
                    DIM,
                    0.0,
                    r.center(),
                );
                let btns: Vec<(&str, Btn, (Color32, Color32))> = match (state, run.endless.is_some()) {
                    (Run::Solved, true) => vec![("Next Puzzle", Btn::PzNext, accent()), ("Stop", Btn::PzBack, slate())],
                    (Run::Solved, false) => {
                        vec![("Back to Puzzles", Btn::PzBack, accent()), ("Play Again", Btn::PzRestart, slate())]
                    }
                    (Run::Failed, _) => vec![
                        ("Try Again", Btn::PzRestart, accent()),
                        ("Show Solution", Btn::PzShow, slate()),
                        ("Back", Btn::PzBack, ghost()),
                    ],
                    _ => vec![
                        ("Try It Yourself", Btn::PzRestart, accent()),
                        (
                            if run.endless.is_some() { "Next Puzzle" } else { "Back to Puzzles" },
                            if run.endless.is_some() { Btn::PzNext } else { Btn::PzBack },
                            slate(),
                        ),
                    ],
                };
                let n = btns.len() as f32;
                if phone {
                    for (k, (lab, b, look)) in btns.into_iter().enumerate() {
                        let br = Rect::from_min_size(
                            pos2(r.left() + 20.0, r.top() + 140.0 + k as f32 * 50.0),
                            vec2(r.width() - 40.0, 42.0),
                        );
                        self.modal_btn(p, br, lab, b, look, true, fr);
                    }
                } else {
                    let bw = (r.width() - 48.0 - 10.0 * (n - 1.0)) / n;
                    for (k, (lab, b, look)) in btns.into_iter().enumerate() {
                        let br = Rect::from_min_size(
                            pos2(r.left() + 24.0 + k as f32 * (bw + 10.0), r.bottom() - 70.0),
                            vec2(bw, 46.0),
                        );
                        self.modal_btn(p, br, lab, b, look, true, fr);
                    }
                }
            }
        }
    }

    /// Their hand (and facedown cards), face up: a phone's way to see them.
    pub(super) fn draw_their_hand(&self, p: &Painter, full: Rect, g: &Game, fr: &mut Frame) {
        let (_, foe) = self.seats();
        p.rect_filled(full, 0.0, alpha(Color32::BLACK, 0.7));
        fr.hits.push((Rect::NOTHING, Hit::Btn(Btn::Cancel), true));
        let r = full.shrink(6.0);
        panel(p, r, 12.0, GOLD_DK);
        text_rot(p, r.min + vec2(16.0, 26.0), Align2::LEFT_CENTER, "Their Hand", display(20.0), GOLD2, 0.0);
        self.modal_btn(
            p,
            Rect::from_min_size(pos2(r.right() - 96.0, r.top() + 8.0), vec2(86.0, 36.0)),
            "Close",
            Btn::CloseOverlay,
            slate(),
            true,
            fr,
        );
        let mut cards: Vec<Cid> = g.players[foe].hand.iter().map(|c| c.id).collect();
        let fd: Vec<Cid> = g
            .bfs
            .iter()
            .flat_map(|b| [b.facedown.as_ref(), b.facedown2.as_ref()])
            .flatten()
            .filter(|f| f.owner == foe)
            .map(|f| f.card.id)
            .collect();
        let n_hand = cards.len();
        cards.extend(fd);
        let grid = Rect::from_min_max(pos2(r.left() + 12.0, r.top() + 56.0), pos2(r.right() - 12.0, r.bottom() - 12.0));
        if cards.is_empty() {
            text_rot(p, grid.center(), Align2::CENTER_CENTER, "No cards.", body(15.0), DIM, 0.0);
            return;
        }
        let cols = if full.width() > full.height() { 6 } else { 3 };
        let gap = 8.0;
        let cw = (grid.width() - gap * (cols as f32 - 1.0)) / cols as f32;
        let ch = cw * 1.4;
        for (i, id) in cards.iter().enumerate() {
            let cr = Rect::from_min_size(
                pos2(grid.left() + (i % cols) as f32 * (cw + gap), grid.top() + (i / cols) as f32 * (ch + gap + 14.0)),
                vec2(cw, ch),
            );
            if cr.top() > grid.bottom() {
                break;
            }
            card_face(
                p,
                cr,
                *id,
                CardLook { glow: (self.cur_hover == Some(Hit::Peek(*id))).then_some(GOLD2), ..Default::default() },
            );
            if i >= n_hand {
                label(p, pos2(cr.center().x, cr.bottom() + 8.0), Align2::CENTER_CENTER, "Facedown", 9.0, DIM);
            }
            fr.hits.push((cr, Hit::Peek(*id), true));
        }
    }

    // ------------------------------------------------------------------ the Puzzles page

    pub(super) fn draw_puzzles(&self, p: &Painter, full: Rect, now: f64, fr: &mut Frame) {
        if self.form.phone() {
            return self.draw_puzzles_phone(p, full, now, fr);
        }
        use super::shell::{GUTTER, MARGIN};
        let w = (full.width() - MARGIN * 2.0).min(1240.0);
        let x0 = full.center().x - w / 2.0;
        let t = today();
        let (row, _) = self.page_head(
            p,
            x0,
            x0 + w,
            full.top(),
            None,
            "Puzzles",
            "A new one every day: find the line that wins",
            fr,
        );
        let body_r = Rect::from_min_max(pos2(x0, row.bottom()), pos2(x0 + w, full.bottom() - MARGIN));
        let lw = (w * 0.56).floor();
        let left = Rect::from_min_size(body_r.min, vec2(lw, body_r.height()));
        let right = Rect::from_min_max(pos2(left.right() + GUTTER, body_r.top()), body_r.max);
        if puzzle::bundle().puzzles.is_empty() {
            self.empty_state(
                p,
                body_r,
                "No puzzles yet",
                "The puzzles come with the app; this build has none.",
                None,
                fr,
            );
            return;
        }
        // the left column: the day's puzzle, the streak tiles, Endless (it scrolls in a short window)
        let dh = 290.0;
        let need = dh + GUTTER + 84.0 + GUTTER + 210.0;
        let draw_left = |p: &Painter, top: f32, fr: &mut Frame| -> f32 {
            // ---- the day's puzzle (today, or the day picked on the calendar)
            let dr = Rect::from_min_size(pos2(left.left(), top), vec2(left.width(), dh));
            self.day_card(p, dr, self.pz.sel, t, false, fr);
            // ---- streak tiles
            let ty = dr.bottom() + GUTTER;
            let tw = (left.width() - 2.0 * 12.0) / 3.0;
            let tiles = [
                (
                    "Streak",
                    self.pz.log.streak(t).to_string(),
                    if self.pz.log.streak(t) == 1 { "day".to_string() } else { "days".into() },
                ),
                ("Best Streak", self.pz.log.best_streak().to_string(), "days in a row".into()),
                ("Solved", self.pz.log.solved().to_string(), "daily puzzles".into()),
            ];
            for (k, (lab, big, sub)) in tiles.iter().enumerate() {
                let r = Rect::from_min_size(pos2(left.left() + k as f32 * (tw + 12.0), ty), vec2(tw, 84.0));
                panel(p, r, 10.0, LINE);
                label(p, pos2(r.left() + 14.0, r.top() + 16.0), Align2::LEFT_CENTER, lab, 10.5, DIM);
                let br = text_rot(
                    p,
                    pos2(r.left() + 14.0, r.top() + 46.0),
                    Align2::LEFT_CENTER,
                    big,
                    display(28.0),
                    if k == 0 && big != "0" { GOLD2 } else { TXT },
                    0.0,
                );
                text_rot(p, pos2(br.right() + 8.0, r.top() + 50.0), Align2::LEFT_CENTER, sub, body(12.5), DIM, 0.0);
            }
            // ---- Endless
            let er = Rect::from_min_size(pos2(left.left(), ty + 84.0 + GUTTER), vec2(left.width(), 210.0));
            self.endless_card(p, er, false, fr);
            er.bottom()
        };
        if need > left.height() {
            self.ph_scroll(p, left, super::phone::pg::PUZZLES, fr, |cp, top, fr| draw_left(cp, top, fr) + 4.0);
        } else {
            draw_left(p, left.top(), fr);
        }
        // ---- the calendar
        panel(p, right, 3.0, LINE);
        let ci = right.shrink(18.0);
        let cal_h = self.calendar(p, ci, t, false, fr);
        // what each weekday brings
        let mut y = ci.top() + cal_h + 18.0;
        label(p, pos2(ci.left(), y), Align2::LEFT_CENTER, "The week", 10.5, DIM);
        y += 16.0;
        for (days, what, lv) in [
            ("Mon · Tue", "Easy: win this turn; they have no cards", Level::Easy),
            ("Wed · Thu", "Medium: win this turn against their best reply", Level::Medium),
            ("Fri", "Hard: win this turn against their best reply", Level::Hard),
            ("Sat", "Medium: win by the end of your next turn", Level::Medium),
            ("Sun", "Hard: win by the end of your next turn", Level::Hard),
        ] {
            if y + 20.0 > ci.bottom() {
                break;
            }
            p.circle_filled(pos2(ci.left() + 5.0, y + 10.0), 4.0, level_col(lv));
            text_rot(p, pos2(ci.left() + 16.0, y + 10.0), Align2::LEFT_CENTER, days, bold(12.5), TXT, 0.0);
            text_rot(
                p,
                pos2(ci.left() + 96.0, y + 10.0),
                Align2::LEFT_CENTER,
                &clip_text(p, what, body(12.5), ci.width() - 96.0),
                body(12.5),
                DIM,
                0.0,
            );
            y += 22.0;
        }
        let _ = now;
    }

    /// A day's puzzle: what it asks, the position in brief, how you did, and Solve.
    fn day_card(&self, p: &Painter, r: Rect, day: i64, today: i64, compact: bool, fr: &mut Frame) {
        frame(p, r, true);
        let pad = if compact { 14.0 } else { 26.0 };
        let x = r.left() + pad;
        let w = r.width() - pad * 2.0;
        let Some(pz) = puzzle::daily(day) else {
            text_wrap(p, pos2(x, r.top() + pad), w, "No puzzle for this day.", body(14.0), DIM, 0.0, r.center());
            return;
        };
        let head = if day == today { format!("Today · {}", long_date(day)) } else { long_date(day) };
        label(p, pos2(x, r.top() + pad + 6.0), Align2::LEFT_CENTER, &head, 10.5, if day == today { ME } else { DIM });
        let lc = level_col(pz.level);
        let cw = p.layout_no_wrap(pz.level.name().to_uppercase(), bold(9.5), TXT).size().x + 12.0;
        super::decks_ui::chip(p, pos2(r.right() - pad - cw, r.top() + pad + 6.0), &pz.level.name().to_uppercase(), lc);
        let ty = r.top() + pad + 40.0;
        text_rot(
            p,
            pos2(x, ty),
            Align2::LEFT_CENTER,
            &clip_text(p, pz.goal(), display(if compact { 22.0 } else { 28.0 }), w),
            display(if compact { 22.0 } else { 28.0 }),
            GOLD2,
            0.0,
        );
        let mut y = ty + if compact { 22.0 } else { 28.0 };
        y += text_wrap(p, pos2(x, y), w, opp_line(pz), body(13.5), TXT, 0.0, r.center()) + 10.0;
        // the position in brief: the two legends and the score
        let (mine, theirs, ml, tl, hand) = self.pz_summary(pz);
        let th = if compact { 62.0 } else { 78.0 };
        let tw = th / 1.4;
        if let Some(l) = ml {
            card_face(p, Rect::from_min_size(pos2(x, y), vec2(tw, th)), l, CardLook::default());
        }
        let sx = x + tw + 12.0;
        let sc = text_rot(
            p,
            pos2(sx, y + th * 0.35),
            Align2::LEFT_CENTER,
            &format!("{mine} – {theirs}"),
            display(if compact { 24.0 } else { 30.0 }),
            TXT,
            0.0,
        );
        if let Some(l) = tl {
            card_face(p, Rect::from_min_size(pos2(sc.right() + 12.0, y), vec2(tw, th)), l, CardLook::default());
        }
        let info_x = sc.right() + 24.0 + tw;
        if !compact {
            text_rot(
                p,
                pos2(info_x, y + th * 0.3),
                Align2::LEFT_CENTER,
                &clip_text(p, &pz.title, bold(13.5), r.right() - pad - info_x),
                bold(13.5),
                TXT,
                0.0,
            );
            let more = if pz.opp != Opp::Passive {
                format!("{hand} card{} in their hand", if hand == 1 { "" } else { "s" })
            } else {
                "Their hand is empty".into()
            };
            text_rot(
                p,
                pos2(info_x, y + th * 0.62),
                Align2::LEFT_CENTER,
                &clip_text(p, &more, body(12.5), r.right() - pad - info_x),
                body(12.5),
                DIM,
                0.0,
            );
            y += th + 12.0;
        } else {
            y += th + 6.0;
            text_rot(
                p,
                pos2(x, y + 8.0),
                Align2::LEFT_CENTER,
                &clip_text(p, &pz.title, body(12.5), w),
                body(12.5),
                DIM,
                0.0,
            );
            y += 20.0;
        }
        // how you did, and the button
        let (st, stc) = match self.pz.log.days.get(&day) {
            Some(Day::Solved(n)) => {
                (if *n == 1 { "Solved on the first try".to_string() } else { format!("Solved in {n} tries") }, OK)
            }
            Some(Day::Revealed) => ("Solution shown".to_string(), WARN),
            Some(Day::Tried(n)) => (format!("Not solved yet · {n} tr{}", if *n == 1 { "y" } else { "ies" }), DIM),
            None => ("Not tried yet".to_string(), DIM),
        };
        let solved = matches!(self.pz.log.days.get(&day), Some(Day::Solved(_)) | Some(Day::Revealed));
        let bw = if compact { w } else { 200.0 };
        let br = if compact {
            Rect::from_min_size(pos2(x, r.bottom() - pad - 44.0), vec2(bw, 44.0))
        } else {
            Rect::from_min_size(pos2(r.right() - pad - bw, r.bottom() - pad - 48.0), vec2(bw, 48.0))
        };
        let b = Btn::PzPlay(day as i32);
        button_look(
            p,
            br,
            if solved { "Play Again" } else { "Solve" },
            if solved { slate() } else { accent() },
            if solved { TXT } else { ON_ACCENT },
            self.cur_hover == Some(Hit::Btn(b)),
            true,
            0.0,
        );
        fr.hits.push((br, Hit::Btn(b), false));
        let sy = if compact { br.top() - 16.0 } else { br.center().y };
        let mk = pos2(x + 7.0, sy);
        match self.pz.log.days.get(&day) {
            Some(Day::Solved(_)) => check_mark(p, mk, 6.0, OK),
            Some(Day::Revealed) => eye_mark(p, mk, 6.0, WARN),
            _ => {
                p.circle_stroke(mk, 5.0, Stroke::new(1.2, DIM));
            }
        }
        text_rot(p, pos2(x + 20.0, sy), Align2::LEFT_CENTER, &st, bold(13.0), stc, 0.0);
        let _ = y;
    }

    /// Endless: pick a level, start, the best scores.
    fn endless_card(&self, p: &Painter, r: Rect, compact: bool, fr: &mut Frame) {
        panel(p, r, 3.0, LINE);
        let pad = if compact { 14.0 } else { 22.0 };
        let x = r.left() + pad;
        let w = r.width() - pad * 2.0;
        heading(p, pos2(x, r.top() + pad + 8.0), "Endless", 18.0, None);
        let mut y = r.top() + pad + 26.0;
        y += text_wrap(
            p,
            pos2(x, y),
            w,
            "Puzzle after puzzle at one level. Showing a solution ends the run.",
            body(13.0),
            DIM,
            0.0,
            r.center(),
        ) + 10.0;
        let ow = (w - 12.0) / 3.0;
        for (k, lv) in Level::ALL.iter().enumerate() {
            let b = Btn::PzLevel(k as u8);
            let br = Rect::from_min_size(pos2(x + k as f32 * (ow + 6.0), y), vec2(ow, 40.0));
            let on = self.pz.level == *lv;
            button_look(
                p,
                br,
                lv.name(),
                if on { selected() } else { option() },
                if on { GOLD2 } else { TXT },
                self.cur_hover == Some(Hit::Btn(b)),
                true,
                0.0,
            );
            fr.hits.push((br, Hit::Btn(b), false));
            let n = puzzle::bundle().puzzles.iter().filter(|p| p.level == *lv).count();
            label(
                p,
                pos2(br.center().x, br.bottom() + 12.0),
                Align2::CENTER_CENTER,
                &if compact {
                    format!("best {}", self.pz.log.best[k])
                } else {
                    format!("best {} · {n} puzzles", self.pz.log.best[k])
                },
                9.5,
                DIM,
            );
        }
        y += 66.0;
        let br = Rect::from_min_size(pos2(x, y), vec2(if compact { w } else { w.min(240.0) }, 46.0));
        button_look(p, br, "Start Endless", slate(), TXT, self.cur_hover == Some(Hit::Btn(Btn::PzEndless)), true, 0.0);
        fr.hits.push((br, Hit::Btn(Btn::PzEndless), false));
    }

    /// The month grid: each day's result, today ringed, the picked day lit. Returns its height.
    fn calendar(&self, p: &Painter, r: Rect, today: i64, compact: bool, fr: &mut Frame) -> f32 {
        let (y0, m0) = self.pz.month;
        let hv = |b: Btn| self.cur_hover == Some(Hit::Btn(b));
        // title and arrows
        let title_s = format!("{} {y0}", MONTHS[(m0 - 1) as usize]);
        text_rot(
            p,
            pos2(r.left(), r.top() + 16.0),
            Align2::LEFT_CENTER,
            &title_s,
            display(if compact { 18.0 } else { 20.0 }),
            GOLD2,
            0.0,
        );
        let first = puzzle::date_of(0);
        let last = puzzle::date_of(today);
        for (k, (lab, d)) in [("‹", -1i8), ("›", 1)].iter().enumerate() {
            let br = Rect::from_min_size(pos2(r.right() - 84.0 + k as f32 * 44.0, r.top()), vec2(40.0, 34.0));
            let can = if *d < 0 { (y0, m0) > (first.0, first.1) } else { (y0, m0) < (last.0, last.1) };
            button_look(p, br, lab, slate(), TXT, hv(Btn::PzMonth(*d)), can, 0.0);
            if can {
                fr.hits.push((br, Hit::Btn(Btn::PzMonth(*d)), false));
            }
        }
        let top = r.top() + 46.0;
        let cw = r.width() / 7.0;
        for (k, d) in ["M", "T", "W", "T", "F", "S", "S"].iter().enumerate() {
            label(p, pos2(r.left() + cw * (k as f32 + 0.5), top + 6.0), Align2::CENTER_CENTER, d, 10.0, DIM);
        }
        let ch = if compact { 46.0 } else { 52.0 };
        let gy = top + 18.0;
        // the month's first day and its weekday
        let d1 = puzzle::day_of(y0, m0, 1);
        let col0 = puzzle::weekday(d1);
        let next = if m0 == 12 { puzzle::day_of(y0 + 1, 1, 1) } else { puzzle::day_of(y0, m0 + 1, 1) };
        let n = (next - d1) as usize;
        let rows = (col0 + n).div_ceil(7);
        for i in 0..n {
            let day = d1 + i as i64;
            let slot = col0 + i;
            let cr = Rect::from_min_size(
                pos2(r.left() + (slot % 7) as f32 * cw + 2.0, gy + (slot / 7) as f32 * ch + 2.0),
                vec2(cw - 4.0, ch - 4.0),
            );
            let open = day >= 0 && day <= today && puzzle::daily(day).is_some();
            let b = Btn::PzDay(day as i32);
            let on = day == self.pz.sel;
            if open {
                row_box(p, cr, on, hv(b));
            }
            if day == today {
                p.rect_stroke(cr.expand(1.0), 3.0, Stroke::new(1.6, ME), egui::StrokeKind::Inside);
            }
            let (_, _, dd) = puzzle::date_of(day);
            text_rot(
                p,
                pos2(cr.left() + 7.0, cr.top() + 11.0),
                Align2::LEFT_CENTER,
                &dd.to_string(),
                bold(12.0),
                if open { TXT } else { alpha(DIM, 0.45) },
                0.0,
            );
            if open {
                let mk = pos2(cr.center().x + 4.0, cr.bottom() - 13.0);
                match self.pz.log.days.get(&day) {
                    Some(Day::Solved(_)) => check_mark(p, mk, 6.0, OK),
                    Some(Day::Revealed) => eye_mark(p, mk, 6.0, WARN),
                    Some(Day::Tried(_)) => {
                        p.circle_filled(mk, 3.0, DIM);
                    }
                    None => {}
                }
                if let Some(pz) = puzzle::daily(day) {
                    p.circle_filled(pos2(cr.right() - 8.0, cr.top() + 10.0), 3.0, alpha(level_col(pz.level), 0.85));
                }
                fr.hits.push((cr, Hit::Btn(b), false));
            }
        }
        (gy - r.top()) + rows as f32 * ch
    }

    /// The Puzzles page on a phone: the day's puzzle, the streak, the calendar, Endless, in one column.
    fn draw_puzzles_phone(&self, p: &Painter, full: Rect, now: f64, fr: &mut Frame) {
        use super::phone::{pg, PAD};
        let (_row, bd) = self.ph_head(p, full, None, "Puzzles", fr);
        if puzzle::bundle().puzzles.is_empty() {
            self.empty_state(
                p,
                bd.shrink2(vec2(PAD, 12.0)),
                "No puzzles yet",
                "The puzzles come with the app; this build has none.",
                None,
                fr,
            );
            return;
        }
        let x0 = bd.left() + PAD;
        let x1 = bd.right() - PAD;
        let t = today();
        let wide = self.form == phone::Form::Wide;
        self.ph_scroll(p, bd, pg::PUZZLES, fr, |p, mut y, fr| {
            y += 8.0;
            let colw = if wide { (x1 - x0 - 12.0) / 2.0 } else { x1 - x0 };
            let dr = Rect::from_min_size(pos2(x0, y), vec2(colw, 300.0));
            self.day_card(p, dr, self.pz.sel, t, true, fr);
            // streak tiles
            let (sx, mut sy) = if wide { (x0 + colw + 12.0, y) } else { (x0, dr.bottom() + 10.0) };
            let tw = (colw - 12.0) / 3.0;
            let tiles = [
                ("Streak", self.pz.log.streak(t).to_string()),
                ("Best", self.pz.log.best_streak().to_string()),
                ("Solved", self.pz.log.solved().to_string()),
            ];
            for (k, (lab, big)) in tiles.iter().enumerate() {
                let r = Rect::from_min_size(pos2(sx + k as f32 * (tw + 6.0), sy), vec2(tw, 64.0));
                panel(p, r, 8.0, LINE);
                label(p, pos2(r.left() + 10.0, r.top() + 14.0), Align2::LEFT_CENTER, lab, 9.5, DIM);
                text_rot(
                    p,
                    pos2(r.left() + 10.0, r.top() + 40.0),
                    Align2::LEFT_CENTER,
                    big,
                    display(22.0),
                    if k == 0 && big != "0" { GOLD2 } else { TXT },
                    0.0,
                );
            }
            sy += 76.0;
            // the calendar (sideways: beside the day card, under the tiles)
            let (cx, cy) = if wide { (sx, sy) } else { (x0, sy) };
            let cr = Rect::from_min_size(pos2(cx, cy), vec2(colw, 340.0));
            let ch = self.calendar(p, cr, t, true, fr);
            let after_cal = cy + ch + 14.0;
            y = if wide { dr.bottom().max(after_cal) + 12.0 } else { after_cal };
            let er = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 210.0));
            self.endless_card(p, er, true, fr);
            y = er.bottom() + 14.0;
            label(p, pos2(x0, y + 6.0), Align2::LEFT_CENTER, "The week", 10.5, DIM);
            y += 20.0;
            for (days, what, lv) in [
                ("Mon · Tue", "Easy · win this turn · no cards", Level::Easy),
                ("Wed · Thu", "Medium · this turn · their best reply", Level::Medium),
                ("Fri", "Hard · this turn · their best reply", Level::Hard),
                ("Sat", "Medium · by the end of your next turn", Level::Medium),
                ("Sun", "Hard · by the end of your next turn", Level::Hard),
            ] {
                p.circle_filled(pos2(x0 + 5.0, y + 10.0), 4.0, level_col(lv));
                text_rot(p, pos2(x0 + 16.0, y + 10.0), Align2::LEFT_CENTER, days, bold(12.5), TXT, 0.0);
                text_rot(
                    p,
                    pos2(x0 + 96.0, y + 10.0),
                    Align2::LEFT_CENTER,
                    &clip_text(p, what, body(12.5), x1 - x0 - 96.0),
                    body(12.5),
                    DIM,
                    0.0,
                );
                y += 22.0;
            }
            y + 10.0
        });
        let _ = now;
    }
}

fn check_mark(p: &Painter, c: Pos2, s: f32, col: Color32) {
    p.add(egui::Shape::line(
        vec![c + vec2(-s, 0.0), c + vec2(-s * 0.3, s * 0.7), c + vec2(s, -s * 0.8)],
        Stroke::new(2.2, col),
    ));
}
fn eye_mark(p: &Painter, c: Pos2, s: f32, col: Color32) {
    let pts: Vec<Pos2> = (0..=16)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / 16.0;
            c + vec2(a.cos() * s * 1.3, a.sin() * s * 0.65)
        })
        .collect();
    p.add(egui::Shape::line(pts, Stroke::new(1.4, col)));
    p.circle_filled(c, s * 0.35, col);
}
