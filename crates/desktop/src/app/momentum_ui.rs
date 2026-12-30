//! Momentum: the win-chance graph in the replay viewer, and the recap of a finished game (from the
//! end screen or a replay). The numbers come from `rb_engine::momentum`, worked out on a thread
//! when a replay or a recap is opened; the line starts as a quick reading and sharpens. The move
//! review (`review_ui`) follows on the same thread and has the recap's first tab.

use super::replay_ui::{describe, Viewer};
use super::*;
use rb_engine::game::Mode as GameMode;
use rb_engine::grade;
use rb_engine::momentum::{self as mo, Point, Swing, Tally};
use rb_engine::replay::{Input, Replay};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

/// Tries per point.
const TRIES: u32 = if cfg!(test) {
    1
} else if crate::platform::PHONE {
    30
} else {
    60
};
/// Finished graphs kept in memory (a replay opened again shows at once).
const KEEP: usize = 8;

/// Counted once at the start: what each step was, and what each player did.
#[derive(Clone, Default)]
struct Facts {
    /// position -> what led to it
    steps: HashMap<usize, String>,
    tally: [Tally; 2],
}
type Key = (u64, u64, usize);
pub(super) struct Mom {
    key: Key,
    sh: Arc<mo::Shared>,
    facts: Arc<Mutex<Option<Facts>>>,
    /// the move review, and its key moves in words
    pub(super) rv: Arc<grade::Shared>,
    pub(super) words: Arc<Mutex<Option<HashMap<usize, review_ui::Words>>>>,
}
fn key(r: &Replay) -> Key {
    (r.when, r.seed, r.seat)
}
/// 1v1 games against someone: a goldfish never fights back, and tables have more than two sides.
fn has_momentum(r: &Replay) -> bool {
    r.mode == GameMode::Duel && !crate::replays::is_goldfish(r) && !r.inputs.is_empty()
}

fn facts(r: &Replay, states: &[Game]) -> Facts {
    let pos = mo::positions(states);
    let mut steps = HashMap::new();
    for w in pos.windows(2) {
        // the first real move since the last point: the passes after it only let it happen
        let moves = w[0]..w[1].min(r.inputs.len());
        let real = moves.clone().find(|&i| matches!(&r.inputs[i], Input::Act { a, .. } if *a != Action::Pass));
        let Some(i) = real.or(moves.clone().next()) else { continue };
        let ends = matches!(&r.inputs[i], Input::Act { a: Action::EndTurn, .. });
        let since = states[w[0]].log_n;
        let scored =
            states[w[1]].log.iter().find(|l| l.n >= since && l.text.contains(" score")).map(|l| clean(&l.text));
        let text = match scored {
            // a turn change is several things at once: say so, or the line looks wrong
            Some(s) if ends => format!("The turn passed: {s}, then the draw"),
            None if ends => "The turn passed, and the next card was drawn".into(),
            _ => describe(&states[i], &r.inputs[i], true, r.seat),
        };
        steps.insert(w[1], text);
    }
    Facts { steps, tally: mo::tally(states) }
}

/// `p` seen from your seat.
fn mine(p: f32, you: usize) -> f32 {
    if you == 0 {
        p
    } else {
        1.0 - p
    }
}
fn pct(p: f32) -> String {
    format!("{:.0}%", p * 100.0)
}

/// The game in a line.
fn headline(pts: &[Point], you: usize, won: Option<bool>) -> String {
    let open: Vec<&Point> = pts.iter().filter(|x| !x.over).collect();
    let by = |a: &&&Point, b: &&&Point| mine(a.p, you).total_cmp(&mine(b.p, you));
    let (Some(lo), Some(hi)) = (open.iter().min_by(by), open.iter().max_by(by)) else { return String::new() };
    let (l, h) = (mine(lo.p, you), mine(hi.p, you));
    // who led, ignoring wobbles around even
    let mut lead = 0;
    let mut changes = 0;
    for x in &open {
        let s = match mine(x.p, you) {
            v if v > 0.56 => 1,
            v if v < 0.44 => -1,
            _ => 0,
        };
        if s != 0 && s != lead {
            changes += u32::from(lead != 0);
            lead = s;
        }
    }
    let when = |x: &Point| format!("{} turn {}", if x.active == you { "your" } else { "their" }, x.own_turn);
    match won {
        Some(true) if l < 0.3 => format!("You came back from {} on {}.", pct(l), when(lo)),
        Some(true) if changes == 0 => "You led from start to finish.".into(),
        Some(false) if h > 0.7 => format!("You were at {} on {}, then it turned.", pct(h), when(hi)),
        Some(false) if changes == 0 => "They led from start to finish.".into(),
        _ if changes > 0 => format!("The lead changed hands {changes} time{}.", if changes == 1 { "" } else { "s" }),
        _ => format!("Your chances ran between {} and {}.", pct(l), pct(h)),
    }
}

impl App {
    /// Start working out a replay's momentum, unless it's done or under way.
    pub(super) fn start_momentum(&mut self, r: &Replay) {
        if !has_momentum(r) || self.moms.iter().any(|m| m.key == key(r)) {
            return;
        }
        // one at a time: an unfinished one you've left makes way
        self.drop_unfinished_momentum();
        while self.moms.len() >= KEEP {
            self.moms.remove(0);
        }
        let m = Mom {
            key: key(r),
            sh: Default::default(),
            facts: Default::default(),
            rv: Default::default(),
            words: Default::default(),
        };
        let (r, sh, fc, rv, wd) = (r.clone(), m.sh.clone(), m.facts.clone(), m.rv.clone(), m.words.clone());
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
        let threads = cores.saturating_sub(1).clamp(1, if crate::platform::PHONE { 3 } else { 16 });
        std::thread::spawn(move || {
            if let Ok(states) = mo::states_of(&r) {
                *fc.lock().unwrap() = Some(facts(&r, &states));
                mo::run(&states, &r.inputs, TRIES, threads, &sh);
                if !sh.cancel.load(Ordering::Relaxed) {
                    grade::run(&states, &r.inputs, r.seat.min(1), &review_ui::depth(), threads, &rv);
                    let v = rv.judged.lock().unwrap().clone();
                    *wd.lock().unwrap() = Some(review_ui::words(&r, &states, &v));
                }
            } else {
                rv.finished.store(true, Ordering::Relaxed);
                sh.finished.store(true, Ordering::Relaxed);
            }
        });
        self.moms.push(m);
    }
    pub(super) fn drop_unfinished_momentum(&mut self) {
        self.moms.retain(|m| {
            let done = m.sh.finished.load(Ordering::Relaxed) && m.rv.finished.load(Ordering::Relaxed);
            if !done {
                m.sh.cancel.store(true, Ordering::Relaxed);
                m.rv.cancel.store(true, Ordering::Relaxed);
            }
            done
        });
    }
    pub(super) fn mom_of(&self, r: &Replay) -> Option<&Mom> {
        self.moms.iter().find(|m| m.key == key(r))
    }
    /// The replay a recap is about: the one being watched, else the game that just ended here.
    pub(super) fn recap_of(&self) -> Option<&Replay> {
        if self.screen == Screen::Replay {
            self.viewer.as_ref().map(|v| &v.r)
        } else {
            self.last_rep.as_ref()
        }
    }
    /// Is there a recap for the finished game on the board?
    pub(super) fn can_recap(&self, g: &Game) -> bool {
        self.last_rep
            .as_ref()
            .is_some_and(|r| has_momentum(r) && r.turns == g.turn_num && r.inputs.len() == g.rec.inputs().len())
    }
    pub(super) fn viewer_has_momentum(&self) -> bool {
        self.viewer.as_ref().is_some_and(|v| has_momentum(&v.r))
    }
    /// Watching the replay from here is fine unless a friend is on the line (their game moves on).
    fn can_watch_last(&self) -> bool {
        self.screen == Screen::Replay || (self.mp.is_none() && self.table.is_none())
    }
    pub(super) fn set_recap_tab(&mut self, k: u8) {
        self.recap_tab = k;
        self.log_scroll = 0.0;
    }
    pub(super) fn open_recap(&mut self) {
        let Some(r) = self.recap_of().cloned() else { return };
        self.start_momentum(&r);
        self.overlay = if self.overlay == Some(Btn::Recap) { None } else { Some(Btn::Recap) };
        self.log_scroll = 0.0;
    }
    fn points_of(&self, r: &Replay) -> Vec<Point> {
        self.mom_of(r).map(|m| m.sh.points.lock().unwrap().clone()).unwrap_or_default()
    }
    fn swings_of(&self, r: &Replay, pts: &[Point]) -> Vec<Swing> {
        let sure = self.mom_of(r).is_some_and(|m| m.sh.finished.load(Ordering::Relaxed));
        if !sure {
            return vec![];
        }
        let mut v = mo::swings(pts, 3, r.reason.contains("conceded"));
        v.sort_by_key(|s| s.at);
        v
    }
    #[cfg(test)]
    pub(super) fn recap_ready(&self, r: &Replay) -> bool {
        self.mom_of(r).is_some_and(|m| m.sh.finished.load(Ordering::Relaxed))
    }
    /// How far along the numbers are, or None once they're done.
    fn mom_progress(&self, r: &Replay) -> Option<f32> {
        let m = self.mom_of(r)?;
        if m.sh.finished.load(Ordering::Relaxed) {
            return None;
        }
        let of = m.sh.of.load(Ordering::Relaxed).max(1);
        Some(m.sh.done.load(Ordering::Relaxed) as f32 / of as f32)
    }

    /// A key moment: watch it (from the end screen, the replay opens there; Back returns to the game).
    pub(super) fn go_to_moment(&mut self, k: Option<usize>, now: f64) {
        if !self.can_watch_last() {
            return;
        }
        let Some(r) = self.recap_of().cloned() else { return };
        let at = k.and_then(|k| self.swings_of(&r, &self.points_of(&r)).get(k).map(|s| s.at));
        if self.screen != Screen::Replay {
            self.view_replay(r, now);
            if self.screen != Screen::Replay {
                return;
            }
            self.replay_from_game = true;
        }
        self.overlay = None;
        if let Some(v) = self.viewer.as_mut() {
            v.playing = None;
            if let Some(at) = at {
                v.go_to(at);
            }
        }
    }
    /// Drag along the graph to scrub through the game.
    pub(super) fn scrub(&mut self, ctx: &egui::Context, fr: &Frame) {
        let Some(area) = fr.mom.filter(|_| self.overlay.is_none() && !self.ph.drawer) else { return };
        let (down, from, at) =
            ctx.input(|i| (i.pointer.primary_down(), i.pointer.press_origin(), i.pointer.latest_pos()));
        let (true, Some(from), Some(at)) = (down, from, at) else { return };
        if !area.contains(from) {
            return;
        }
        let Some(r) = self.viewer.as_ref().map(|v| v.r.clone()) else { return };
        let pts = self.points_of(&r);
        if pts.len() < 2 {
            return;
        }
        let f = ((at.x - area.left()) / area.width()).clamp(0.0, 1.0);
        let k = (f * (pts.len() - 1) as f32).round() as usize;
        if let Some(v) = self.viewer.as_mut() {
            v.playing = None;
            v.go_to(pts[k].at);
        }
    }

    /// The graph in `r`: your chances over the game, blue above even, red below. `at`: the position
    /// shown now. Returns your chance there.
    fn draw_graph(
        &self,
        p: &Painter,
        r: Rect,
        pts: &[Point],
        you: usize,
        at: Option<usize>,
        marks: &[Swing],
        dots: &[(usize, Color32)],
        big: bool,
    ) -> Option<f32> {
        p.rect_filled(r, 4.0, Color32::from_rgb(14, 16, 19));
        let mid = r.center().y;
        let n = pts.len();
        if n < 2 {
            p.line_segment([pos2(r.left(), mid), pos2(r.right(), mid)], Stroke::new(1.0, LINE));
            return None;
        }
        let half = r.height() / 2.0 - 3.0;
        let xy = |k: usize| {
            pos2(r.left() + r.width() * k as f32 / (n - 1) as f32, mid - (mine(pts[k].p, you) - 0.5) * 2.0 * half)
        };
        // turns: a faint line where each begins, its number under the big graph's top edge
        let mut last_x = f32::MIN;
        for k in 1..n {
            if pts[k].turn != pts[k - 1].turn {
                let x = xy(k).x;
                p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(1.0, alpha(LINE, 0.55)));
                if big && x - last_x > 20.0 && !pts[k].over {
                    let c = if pts[k].active == you { ME } else { OPP };
                    let t = pts[k].own_turn.to_string();
                    p.text(pos2(x + 3.0, r.bottom() - 7.0), Align2::LEFT_CENTER, t, bold(10.0), alpha(c, 0.8));
                    last_x = x;
                }
            }
        }
        // the filled line, split where it crosses even
        let mut mesh = egui::Mesh::default();
        let mut line: Vec<(Pos2, Pos2, Color32)> = vec![];
        let mut seg = |a: Pos2, b: Pos2| {
            let col = if a.y + b.y <= mid * 2.0 { ME } else { OPP };
            let i = mesh.vertices.len() as u32;
            for q in [a, b] {
                let k = ((q.y - mid).abs() / half).min(1.0);
                mesh.colored_vertex(q, alpha(col, 0.12 + 0.4 * k));
            }
            for q in [b, a] {
                mesh.colored_vertex(pos2(q.x, mid), alpha(col, 0.06));
            }
            mesh.add_triangle(i, i + 1, i + 2);
            mesh.add_triangle(i, i + 2, i + 3);
            line.push((a, b, col));
        };
        for k in 1..n {
            let (a, b) = (xy(k - 1), xy(k));
            if (a.y - mid) * (b.y - mid) < 0.0 {
                let t = (mid - a.y) / (b.y - a.y);
                let c = pos2(a.x + (b.x - a.x) * t, mid);
                seg(a, c);
                seg(c, b);
            } else {
                seg(a, b);
            }
        }
        p.add(egui::Shape::mesh(mesh));
        p.line_segment([pos2(r.left(), mid), pos2(r.right(), mid)], Stroke::new(1.0, alpha(DIM, 0.5)));
        for (a, b, c) in line {
            p.line_segment([a, b], Stroke::new(if big { 2.4 } else { 1.8 }, c));
        }
        if big {
            label(p, pos2(r.left() + 8.0, r.top() + 11.0), Align2::LEFT_CENTER, "You ahead", 9.5, alpha(ME, 0.9));
            label(p, pos2(r.left() + 8.0, r.bottom() - 21.0), Align2::LEFT_CENTER, "Them ahead", 9.5, alpha(OPP, 0.9));
        }
        for (j, s) in marks.iter().enumerate() {
            let Some(k) = pts.iter().position(|x| x.at == s.at) else { continue };
            let c = xy(k);
            if big {
                moment_dot(p, pos2(c.x, c.y.clamp(r.top() + 11.0, r.bottom() - 11.0)), j);
            } else {
                p.circle_filled(c, 3.4, GOLD2);
                p.circle_stroke(c, 3.4, Stroke::new(1.0, BG0));
            }
        }
        for &(to, col) in dots {
            let Some(k) = pts.iter().position(|x| x.at >= to) else { continue };
            let s = if big { 4.6 } else { 3.2 };
            p.circle_filled(xy(k), s + 1.2, BG0);
            p.circle_filled(xy(k), s, col);
        }
        let k = pts.iter().rposition(|x| Some(x.at) <= at).filter(|_| at.is_some())?;
        let c = xy(k);
        p.line_segment([pos2(c.x, r.top()), pos2(c.x, r.bottom())], Stroke::new(1.4, GOLD2));
        p.circle_filled(c, 4.0, Color32::WHITE);
        Some(mine(pts[k].p, you))
    }

    /// The replay's graph in a strip, with where you are on it; drag it to scrub.
    pub(super) fn draw_replay_momentum(&self, p: &Painter, r: Rect, fr: &mut Frame) -> Option<f32> {
        let v = self.viewer.as_ref()?;
        let pts = self.points_of(&v.r);
        let you = self.seats().0;
        let at = v.stops[v.at];
        let dots = self.key_dots(&v.r);
        // once the moves are graded they mark the line; until then the swings do
        let marks = if dots.is_empty() { self.swings_of(&v.r, &pts) } else { vec![] };
        let now = self.draw_graph(p, r, &pts, you, Some(at), &marks, &dots, false);
        if let Some(f) = self.mom_progress(&v.r) {
            // still sharpening: a thin bar along the foot
            let w = r.width() * f;
            p.rect_filled(Rect::from_min_size(pos2(r.left(), r.bottom() - 2.0), vec2(w, 2.0)), 0.0, alpha(GOLD, 0.8));
        }
        fr.mom = Some(r);
        now
    }

    // ------------------------------------------------------------------ the recap
    pub(super) fn draw_recap(&self, p: &Painter, full: Rect, fr: &mut Frame) {
        let Some(r) = self.recap_of() else { return };
        let you = r.seat.min(1);
        let pts = self.points_of(r);
        let marks = self.swings_of(r, &pts);
        let facts = self.mom_of(r).and_then(|m| m.facts.lock().unwrap().clone()).unwrap_or_default();
        let won = r.winner.map(|w| w == you);
        let prog = self.mom_progress(r);
        let head = match prog {
            Some(f) => format!("Playing the game on from every point… {:.0}%", f * 100.0),
            None => headline(&pts, you, won),
        };
        let score = match won {
            Some(w) => format!(
                "{} {}–{}",
                if w { "Won" } else { "Lost" },
                r.points.get(you).copied().unwrap_or(0),
                r.points.get(1 - you).copied().unwrap_or(0)
            ),
            None => "Unfinished".into(),
        };
        let moves = self.recap_tab == 0;
        let dots = if moves { self.key_dots(r) } else { vec![] };
        let shown: &[Swing] = if moves { &[] } else { &marks };
        let tabs = [("Moves", Btn::RecapTab(0), true), ("Swings", Btn::RecapTab(1), true)];
        let foot = format!("Win chances with both hands known: from each point the AI plays the game out {TRIES} times, with the cards still to come shuffled. A guide, not a verdict on your play.");
        let foot = if moves { review_ui::REVIEW_NOTE.to_string() } else { foot };
        let foe =
            if self.mp.is_some() || r.humans.as_ref().is_some_and(|h| h.iter().all(|x| *x)) { "Friend" } else { "AI" };
        let watch = self.can_watch_last();
        if self.form.phone() {
            p.rect_filled(full, 0.0, alpha(Color32::BLACK, 0.7));
            fr.hits.push((Rect::NOTHING, Hit::Btn(Btn::Cancel), true));
            let b = full.shrink(6.0);
            panel(p, b, 12.0, GOLD_DK);
            let t = text_rot(p, b.min + vec2(16.0, 26.0), Align2::LEFT_CENTER, "Recap", display(20.0), GOLD2, 0.0);
            let sc = if won == Some(true) { OK } else { OPP };
            text_rot(p, pos2(t.right() + 12.0, b.top() + 27.0), Align2::LEFT_CENTER, &score, bold(14.0), sc, 0.0);
            let cb = Rect::from_min_size(pos2(b.right() - 96.0, b.top() + 8.0), vec2(86.0, 36.0));
            self.modal_btn(p, cb, "Close", Btn::CloseOverlay, slate(), true, fr);
            let body_r =
                Rect::from_min_max(pos2(b.left() + 12.0, b.top() + 52.0), pos2(b.right() - 12.0, b.bottom() - 8.0));
            let wide = self.form == phone::Form::Wide;
            let cw = if wide { (body_r.width() - 14.0) / 2.0 } else { body_r.width() };
            let off = self.log_scroll.min(self.scroll_max.get());
            let cp = p.with_clip_rect(body_r);
            let h0 = fr.hits.len();
            let (x, mut y) = (body_r.left(), body_r.top() - off);
            y += text_wrap(&cp, pos2(x, y), cw, &head, bold(14.0), TXT, 0.0, pos2(x, y)) + 8.0;
            let gh = if wide { 96.0 } else { 120.0 };
            self.draw_graph(&cp, Rect::from_min_size(pos2(x, y), vec2(cw, gh)), &pts, you, None, shown, &dots, true);
            y += gh + 6.0;
            let h1 = fr.hits.len();
            y = self.page_tabs(&cp, pos2(x, y), cw, &tabs, usize::from(!moves), fr) + 10.0;
            for h in &mut fr.hits[h1..] {
                h.2 = true;
            }
            let (mx, my) = if wide { (x + cw + 14.0, body_r.top() - off) } else { (x, y) };
            // upright, the accuracy comes first
            let my = if moves && !wide { self.draw_accuracy(&cp, pos2(x, y), cw, r, foe, fr) + 12.0 } else { my };
            let mut y2 = if moves {
                self.draw_keys(&cp, pos2(mx, my), cw, r, watch, fr) + 6.0
            } else {
                self.draw_moments(&cp, pos2(mx, my), cw, &marks, &facts, you, prog.is_some(), watch, fr) + 6.0
            };
            if watch && self.screen != Screen::Replay {
                let wr = Rect::from_min_size(pos2(mx, y2), vec2(cw, 40.0));
                self.modal_btn(&cp, wr, "Watch the Replay", Btn::RecapWatch, slate(), true, fr);
                y2 += 50.0;
            }
            let ty = if wide { y } else { y2 };
            let mut end = if !moves {
                draw_tally(&cp, pos2(x, ty), cw, &facts.tally, you, foe)
            } else if wide {
                self.draw_accuracy(&cp, pos2(x, ty), cw, r, foe, fr)
            } else {
                ty
            };
            end = end.max(y2) + 6.0;
            end += text_wrap(&cp, pos2(x, end), body_r.width(), &foot, body(11.0), DIM, 0.0, pos2(x, end)) + 8.0;
            for h in &mut fr.hits[h0..] {
                h.0 = if h.0.intersects(body_r) { h.0.intersect(body_r) } else { Rect::NOTHING };
            }
            self.scroll_max.set((end + off - body_r.bottom()).max(0.0));
            return;
        }
        let b = self.modal_frame(p, full, 1000.0, 664.0, "Game Recap", "", fr);
        self.scroll_max.set(0.0);
        let sc = if won == Some(true) { OK } else { OPP };
        text_rot(p, pos2(b.right() - 28.0, b.top() + 38.0), Align2::RIGHT_CENTER, &score, bold(17.0), sc, 0.0);
        let (x, w) = (b.left() + 28.0, b.width() - 56.0);
        let mut y = b.top() + 74.0;
        text_rot(p, pos2(x, y + 8.0), Align2::LEFT_CENTER, &head, bold(17.0), TXT, 0.0);
        y += 28.0;
        self.draw_graph(p, Rect::from_min_size(pos2(x, y), vec2(w, 150.0)), &pts, you, None, shown, &dots, true);
        y += 154.0;
        let h1 = fr.hits.len();
        y = self.page_tabs(p, pos2(x, y), w, &tabs, usize::from(!moves), fr) + 12.0;
        for h in &mut fr.hits[h1..] {
            h.2 = true;
        }
        let tw = 330.0;
        if moves {
            self.draw_keys(p, pos2(x, y), w - tw - 28.0, r, watch, fr);
            self.draw_accuracy(p, pos2(x + w - tw, y), tw, r, foe, fr);
        } else {
            self.draw_moments(p, pos2(x, y), w - tw - 28.0, &marks, &facts, you, prog.is_some(), watch, fr);
            draw_tally(p, pos2(x + w - tw, y), tw, &facts.tally, you, foe);
        }
        let by = b.bottom() - 60.0;
        text_wrap(p, pos2(x, by), w - 360.0, &foot, body(12.0), DIM, 0.0, pos2(x, by));
        let mut bx = b.right() - 28.0 - 140.0;
        self.modal_btn(
            p,
            Rect::from_min_size(pos2(bx, by), vec2(140.0, 42.0)),
            "Close",
            Btn::CloseOverlay,
            slate(),
            true,
            fr,
        );
        if watch && self.screen != Screen::Replay {
            bx -= 182.0;
            let wr = Rect::from_min_size(pos2(bx, by), vec2(172.0, 42.0));
            self.modal_btn(p, wr, "Watch the Replay", Btn::RecapWatch, slate(), true, fr);
        }
    }

    /// The biggest swings as rows; a click watches one. Returns the y under them.
    fn draw_moments(
        &self,
        p: &Painter,
        at: Pos2,
        w: f32,
        marks: &[Swing],
        facts: &Facts,
        you: usize,
        busy: bool,
        watch: bool,
        fr: &mut Frame,
    ) -> f32 {
        label(p, pos2(at.x, at.y + 8.0), Align2::LEFT_CENTER, "Biggest swings", 10.5, GOLD2);
        let mut y = at.y + 22.0;
        if marks.is_empty() {
            let t = if busy { "Shown when the numbers are in." } else { "No single turn swung this one." };
            text_rot(p, pos2(at.x, y + 12.0), Align2::LEFT_CENTER, t, body(13.0), DIM, 0.0);
            return y + 30.0;
        }
        for (j, s) in marks.iter().enumerate() {
            let r = Rect::from_min_size(pos2(at.x, y), vec2(w, 54.0));
            let b = Btn::RMoment(j as u8);
            row_box(p, r, false, watch && self.cur_hover == Some(Hit::Btn(b)));
            moment_dot(p, pos2(r.left() + 20.0, r.center().y), j);
            let (a, z) = (mine(s.from, you), mine(s.to, you));
            let tx = r.left() + 40.0;
            let whose = if s.active == you { "Your" } else { "Their" };
            let col = if z >= a { ME } else { OPP };
            let tr = text_rot(
                p,
                pos2(tx, r.top() + 17.0),
                Align2::LEFT_CENTER,
                &format!("{whose} turn {}", s.own_turn),
                bold(14.0),
                TXT,
                0.0,
            );
            text_rot(
                p,
                pos2(tr.right() + 12.0, r.top() + 17.0),
                Align2::LEFT_CENTER,
                &format!("{} → {}", pct(a), pct(z)),
                bold(14.0),
                col,
                0.0,
            );
            let step = facts.steps.get(&s.at).cloned().unwrap_or_default();
            text_rot(
                p,
                pos2(tx, r.top() + 37.0),
                Align2::LEFT_CENTER,
                &clip_text(p, &clean(&step), body(12.5), r.right() - tx - 10.0),
                body(12.5),
                DIM,
                0.0,
            );
            if watch {
                fr.hits.push((r, Hit::Btn(b), true));
                fr.tip(r, "Watch this moment");
            }
            y += 60.0;
        }
        y
    }
}

/// A numbered gold dot: a key moment on the graph and beside its row.
fn moment_dot(p: &Painter, c: Pos2, j: usize) {
    p.circle_filled(c, 10.0, Color32::from_rgb(24, 24, 26));
    p.circle_stroke(c, 10.0, Stroke::new(1.6, GOLD));
    p.text(c, Align2::CENTER_CENTER, (j + 1).to_string(), bold(12.0), GOLD2);
}

fn draw_tally(p: &Painter, at: Pos2, w: f32, t: &[Tally; 2], you: usize, foe: &str) -> f32 {
    let (a, b) = (&t[you], &t[1 - you]);
    label(p, pos2(at.x, at.y + 8.0), Align2::LEFT_CENTER, "By the numbers", 10.5, GOLD2);
    let (c1, c2) = (at.x + w - 74.0, at.x + w - 22.0);
    p.text(pos2(c1, at.y + 8.0), Align2::CENTER_CENTER, "You", bold(12.0), ME);
    p.text(pos2(c2, at.y + 8.0), Align2::CENTER_CENTER, foe, bold(12.0), OPP);
    let mut rows = vec![
        ("Points from conquering", a.conquers, b.conquers),
        ("Points from holding", a.holds, b.holds),
        ("Cards played", a.played, b.played),
        ("Cards drawn", a.drawn, b.drawn),
        ("Units lost", a.lost, b.lost),
    ];
    if a.other_points + b.other_points > 0 {
        rows.insert(2, ("Points from cards", a.other_points, b.other_points));
    }
    let mut y = at.y + 20.0;
    for (k, (lab, x, z)) in rows.iter().enumerate() {
        let r = Rect::from_min_size(pos2(at.x, y), vec2(w, 24.0));
        if k % 2 == 0 {
            p.rect_filled(r, 3.0, alpha(Color32::WHITE, 0.03));
        }
        text_rot(p, pos2(r.left() + 6.0, r.center().y), Align2::LEFT_CENTER, lab, body(13.0), TXT, 0.0);
        p.text(pos2(c1, r.center().y), Align2::CENTER_CENTER, x.to_string(), bold(13.0), TXT);
        p.text(pos2(c2, r.center().y), Align2::CENTER_CENTER, z.to_string(), bold(13.0), TXT);
        y += 24.0;
    }
    y
}

impl Viewer {
    /// The stop at (or just after) a position.
    pub(super) fn go_to(&mut self, at: usize) {
        self.at = self.stops.iter().position(|&s| s >= at).unwrap_or(self.last());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn headlines_say_what_the_line_did() {
        let g = Game::with_decks(
            [rb_engine::cards::DeckId::Jinx.list(), rb_engine::cards::DeckId::Viktor.list()],
            ["You", "Opponent"],
            1,
            Some(0),
        );
        let line = |v: &[f32]| -> Vec<Point> {
            v.iter().enumerate().map(|(i, &p)| Point { p, own_turn: i as u32 + 1, ..Point::new(i, &g) }).collect()
        };
        let up = line(&[0.5, 0.2, 0.4, 0.8]);
        assert_eq!(headline(&up, 0, Some(true)), "You came back from 20% on your turn 2.");
        // the same game from the other chair
        assert_eq!(headline(&up, 1, Some(false)), "You were at 80% on their turn 2, then it turned.");
        assert_eq!(headline(&line(&[0.5, 0.6, 0.9]), 0, Some(true)), "You led from start to finish.");
        assert_eq!(headline(&line(&[0.6, 0.4, 0.6, 0.5]), 0, Some(true)), "The lead changed hands 2 times.");
        assert_eq!(headline(&[], 0, None), "");
    }
}
