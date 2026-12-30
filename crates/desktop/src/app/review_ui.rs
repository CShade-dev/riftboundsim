//! Move review: every decision of a finished game with a label (Brilliant to Blunder), what would
//! have been better, and each player's accuracy. The verdicts come from `rb_engine::grade`, worked
//! out on the momentum graph's thread once the graph is done. Shown on each step of a replay (the
//! step box, the card that acted, the graph) and as the recap's Moves tab.

use super::replay_ui::{card_name, describe, dest_name};
use super::*;
use rb_engine::grade::{self, Depth, Grade, Judged};
use rb_engine::replay::{Input, Replay};
use std::sync::atomic::Ordering;

/// How hard each decision is looked at.
pub(super) fn depth() -> Depth {
    let d = Depth::default();
    if cfg!(test) {
        Depth { keep: 3, pick: 2, check: 2, confirm: 0, solve: 200, ..d }
    } else if crate::platform::PHONE {
        Depth { check: 64, confirm: 48, solve: 8_000, ..d }
    } else {
        d
    }
}

/// A key move in words: what was done, and what was better.
#[derive(Clone, Default)]
pub(super) struct Words {
    pub made: String,
    pub better: String,
    /// that player's own turn number (0: the mulligan)
    pub turn: u32,
}
/// Key moves listed in the recap: what fits on the desktop, and on a phone (its page scrolls).
const KEYS: usize = 5;
const KEYS_PHONE: usize = 8;

pub(super) fn words(r: &Replay, states: &[Game], v: &[Judged]) -> HashMap<usize, Words> {
    keys(v, r.seat.min(1), KEYS_PHONE)
        .into_iter()
        .map(|j| {
            let g = &states[j.at];
            let w = Words {
                made: describe(g, &r.inputs[j.at], true, r.seat),
                better: j.alt.as_ref().filter(|_| j.grade.is_bad()).map(|a| suggest(g, a)).unwrap_or_default(),
                turn: if g.phase == Phase::Mulligan { 0 } else { g.players[g.active].turns },
            };
            (j.at, w)
        })
        .collect()
}
/// The moves worth going back to: the special ones and the costliest mistakes, in the game's order.
fn keys(v: &[Judged], you: usize, n: usize) -> Vec<&Judged> {
    let mut k: Vec<&Judged> = v.iter().filter(|x| x.pi == you && (x.grade.is_bad() || x.grade.is_special())).collect();
    let weight = |x: &Judged| if x.grade.is_special() { 0.3 } else { x.loss };
    k.sort_by(|a, b| weight(b).total_cmp(&weight(a)));
    k.truncate(n);
    k.sort_by_key(|x| x.at);
    k
}

/// A move as advice: "move Jinx to Void Gate".
fn suggest(g: &Game, i: &Input) -> String {
    // "2 Recruit, Jinx": the same name once, with how many
    let names = |v: &[u32]| {
        let mut out: Vec<(&str, usize)> = vec![];
        for n in v.iter().map(|u| g.name_of(*u)) {
            match out.iter_mut().find(|x| x.0 == n) {
                Some(x) => x.1 += 1,
                None => out.push((n, 1)),
            }
        }
        out.iter().map(|(n, k)| if *k > 1 { format!("{n} ×{k}") } else { n.to_string() }).collect::<Vec<_>>().join(", ")
    };
    match i {
        Input::Act { p, a } => match a {
            Action::Play { uid, from_hidden, loc, targets, accelerate, .. } => {
                let hidden = from_hidden.and_then(|i| g.bfs.get(i)).and_then(|b| b.facedown.as_ref());
                let nm = uid
                    .and_then(|u| g.card_in_hand(*p, u).map(|c| def(c.id).name).or_else(|| card_name(g, u)))
                    .or(hidden.map(|f| def(f.card.id).name))
                    .unwrap_or("a card");
                let mut s = format!("play {nm}");
                if from_hidden.is_some() {
                    s += " from hiding";
                }
                if !targets.is_empty() {
                    s += &format!(" on {}", names(targets));
                }
                if let Some(d) = loc {
                    s += &format!(" to {}", dest_name(g, *d));
                }
                if *accelerate {
                    s += ", accelerated";
                }
                s
            }
            Action::Move { uids, dest } => format!("move {} to {}", names(uids), dest_name(g, *dest)),
            Action::Hide { uid, bf } => {
                format!("hide {} at {}", card_name(g, *uid).unwrap_or("a card"), g.bf_name(*bf))
            }
            Action::Ability { src, targets, .. } if targets.is_empty() => format!("use {}", g.name_of(*src)),
            Action::Ability { src, targets, .. } => format!("use {} on {}", g.name_of(*src), names(targets)),
            Action::Mulligan(v) if v.is_empty() => "keep the whole hand".into(),
            Action::Mulligan(v) => format!(
                "send back {}",
                v.iter().map(|u| card_name(g, *u).unwrap_or("a card")).collect::<Vec<_>>().join(" and ")
            ),
            Action::Pass => "pass".into(),
            Action::EndTurn => "end the turn".into(),
            Action::Concede => "concede".into(),
        },
        Input::Ans { p, .. } => {
            // "<question> → You chose <answer>"
            let s = describe(g, i, true, *p);
            s.rsplit_once(" chose ").map_or(s.clone(), |x| format!("choose {}", x.1))
        }
    }
}

fn colour(g: Grade) -> Color32 {
    match g {
        Grade::Brilliant => Color32::from_rgb(38, 201, 195),
        Grade::Great => Color32::from_rgb(104, 160, 214),
        Grade::Best => Color32::from_rgb(126, 200, 92),
        Grade::Excellent => Color32::from_rgb(142, 184, 110),
        Grade::Good => Color32::from_rgb(140, 160, 128),
        Grade::Inaccuracy => Color32::from_rgb(242, 204, 82),
        Grade::Mistake => Color32::from_rgb(224, 150, 100),
        Grade::Miss => Color32::from_rgb(240, 120, 130),
        Grade::Blunder => Color32::from_rgb(236, 74, 66),
        Grade::Forced => Color32::from_rgb(150, 146, 138),
    }
}
/// The grade's badge: its sign on its colour (every sign differs, so colour isn't the only cue).
pub(super) fn badge_of(p: &Painter, c: Pos2, r: f32, g: Grade) {
    let col = colour(g);
    let ink = Color32::from_rgb(16, 18, 20);
    p.circle_filled(c + vec2(0.0, r * 0.12), r * 1.06, alpha(Color32::BLACK, 0.45));
    p.circle_filled(c, r, col);
    let sign = match g {
        Grade::Brilliant => "!!",
        Grade::Great => "!",
        Grade::Best => "★",
        Grade::Excellent => "✓",
        Grade::Good => {
            p.circle_filled(c, r * 0.3, ink);
            return;
        }
        Grade::Inaccuracy => "?!",
        Grade::Mistake => "?",
        Grade::Miss => "✗",
        Grade::Blunder => "??",
        Grade::Forced => "→",
    };
    p.text(c, Align2::CENTER_CENTER, sign, bold(r * 1.3), ink);
}
/// "−14%" of win chance.
fn cost(j: &Judged) -> String {
    format!("−{:.0}%", (j.loss * 100.0).max(1.0))
}
fn acc(v: Option<f32>) -> String {
    v.map_or("–".into(), |x| format!("{x:.0}"))
}

impl App {
    fn n_keys(&self) -> usize {
        if self.form.phone() {
            KEYS_PHONE
        } else {
            KEYS
        }
    }
    fn judged_of(&self, r: &Replay) -> Vec<Judged> {
        self.mom_of(r).map(|m| m.rv.judged.lock().unwrap().clone()).unwrap_or_default()
    }
    /// How far along the review is; None once it's done (or there's none).
    fn review_progress(&self, r: &Replay) -> Option<f32> {
        let m = self.mom_of(r)?;
        if m.rv.finished.load(Ordering::Relaxed) {
            return None;
        }
        let of = m.rv.of.load(Ordering::Relaxed);
        Some(if of == 0 { 0.0 } else { m.rv.done.load(Ordering::Relaxed) as f32 / of as f32 })
    }
    #[cfg(test)]
    pub(super) fn review_ready(&self, r: &Replay) -> bool {
        self.mom_of(r).is_some_and(|m| m.rv.finished.load(Ordering::Relaxed))
    }

    /// Replace the review with one verdict against pass-like advice.
    #[cfg(test)]
    pub(super) fn set_verdict(&self, r: &Replay, at: usize, grade: Grade, loss: f32) {
        let alt = Some(Input::Act { p: 0, a: Action::Pass });
        *self.mom_of(r).unwrap().rv.judged.lock().unwrap() =
            vec![Judged { at, pi: 0, grade, played: 0.4, other: 0.7, loss, alt, worlds: 1 }];
    }
    /// The verdict on the step shown in the replay (of the inputs it covers, the one that cost most).
    pub(super) fn step_verdict(&self) -> Option<Judged> {
        let v = self.viewer.as_ref().filter(|v| v.at > 0)?;
        let m = self.mom_of(&v.r)?;
        let (a, b) = (v.stops[v.at - 1], v.stops[v.at]);
        let js = m.rv.judged.lock().unwrap();
        // (a pass there was no way round needs no label)
        let bare =
            |j: &Judged| j.grade == Grade::Forced && matches!(v.r.inputs[j.at], Input::Act { a: Action::Pass, .. });
        js.iter().filter(|j| (a..b).contains(&j.at) && !bare(j)).max_by(|x, y| x.loss.total_cmp(&y.loss)).cloned()
    }
    /// What was better at the step shown, in words. The other side's hand stays hidden until shown.
    pub(super) fn step_better(&self, j: &Judged) -> Option<String> {
        let v = self.viewer.as_ref()?;
        if !j.grade.is_bad() {
            return None;
        }
        if j.pi != self.seats().0 && !v.reveal {
            return Some("Show their hand to see what was better".into());
        }
        Some(format!("Better: {}", suggest(&v.states[j.at], j.alt.as_ref()?)))
    }
    /// Your next move worth a look after the step shown, going round to the first (its input).
    fn next_key(&self) -> Option<usize> {
        let v = self.viewer.as_ref()?;
        let here = v.stops[v.at];
        let js = self.judged_of(&v.r);
        let you = self.seats().0;
        let k: Vec<usize> =
            js.iter().filter(|x| x.pi == you && (x.grade.is_bad() || x.grade.is_special())).map(|x| x.at).collect();
        k.iter().find(|&&a| a + 1 > here).or(k.first()).copied()
    }
    pub(super) fn go_to_next_key(&mut self) {
        let Some(at) = self.next_key() else { return };
        self.sel = Sel::None;
        if let Some(v) = self.viewer.as_mut() {
            v.playing = None;
            v.go_to(at + 1);
        }
    }
    /// Screenshots: RB_KEY=n goes to your n-th key move once the review is in.
    pub(super) fn scene_key(&mut self) {
        static LEFT: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
        static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let n = *LEFT.get_or_init(|| std::env::var("RB_KEY").ok().and_then(|x| x.parse().ok()));
        let (Some(n), Some(v)) = (n, self.viewer.as_mut()) else { return };
        let r = v.r.clone();
        if !DONE.load(Ordering::Relaxed) && self.review_progress(&r).is_none_or(|f| f > 0.75) {
            DONE.store(true, Ordering::Relaxed);
            for _ in 0..n {
                self.go_to_next_key();
            }
        }
    }
    /// Key move `k` of the recap's list, in the replay.
    pub(super) fn go_to_key(&mut self, k: usize, now: f64) {
        let Some(r) = self.recap_of().cloned() else { return };
        let js = self.judged_of(&r);
        let Some(at) = keys(&js, r.seat.min(1), self.n_keys()).get(k).map(|j| j.at) else { return };
        self.go_to_moment(None, now);
        if self.screen == Screen::Replay {
            if let Some(v) = self.viewer.as_mut() {
                v.go_to(at + 1);
            }
        }
    }

    /// The replay panel's verdict line: badge, label, what it cost. Returns its height.
    pub(super) fn draw_verdict(&self, p: &Painter, at: Pos2, w: f32, size: f32, fr: &mut Frame) -> f32 {
        let Some(v) = &self.viewer else { return 0.0 };
        let r = size * 0.72;
        let cy = at.y + r;
        let Some(j) = self.step_verdict() else {
            if let Some(f) = self.review_progress(&v.r) {
                let t = format!("Grading moves… {:.0}%", f * 100.0);
                text_rot(p, pos2(at.x, cy), Align2::LEFT_CENTER, &t, body(size - 1.0), DIM, 0.0);
            }
            return r * 2.0;
        };
        badge_of(p, pos2(at.x + r, cy), r, j.grade);
        let t = text_rot(
            p,
            pos2(at.x + r * 2.0 + 8.0, cy),
            Align2::LEFT_CENTER,
            j.grade.name(),
            bold(size),
            colour(j.grade),
            0.0,
        );
        if j.grade.is_bad() {
            text_rot(p, pos2(t.right() + 8.0, cy), Align2::LEFT_CENTER, &cost(&j), bold(size - 1.0), TXT, 0.0);
        }
        fr.tip(Rect::from_min_size(at, vec2(w, r * 2.0)), tip(j.grade));
        r * 2.0
    }
    /// The badge on the card that acted in the step shown.
    pub(super) fn draw_step_badge(&self, p: &Painter, fr: &Frame) {
        if self.screen != Screen::Replay || self.overlay.is_some() {
            return;
        }
        let Some((v, j)) = self.viewer.as_ref().zip(self.step_verdict()) else { return };
        let uid = match &v.r.inputs[j.at] {
            Input::Act { a: Action::Move { uids, .. }, .. } => uids.first().copied(),
            Input::Act { a: Action::Play { uid, .. }, .. } => *uid,
            Input::Act { a: Action::Ability { src, .. }, .. } => Some(*src),
            _ => None,
        };
        let Some(r) = uid.filter(|_| j.grade != Grade::Forced).and_then(|u| fr.rects.get(&u)) else { return };
        let s = (r.width().min(r.height()) * 0.17).clamp(8.0, 14.0);
        badge_of(p, r.right_top() + vec2(-s * 0.5, s * 0.5), s, j.grade);
    }
    /// The key moves as (position after the move, colour), for the graph.
    pub(super) fn key_dots(&self, r: &Replay) -> Vec<(usize, Color32)> {
        let js = self.judged_of(r);
        keys(&js, r.seat.min(1), KEYS_PHONE).into_iter().map(|j| (j.at + 1, colour(j.grade))).collect()
    }
    /// The button to your next key move; false (nothing drawn) when there's none yet.
    pub(super) fn draw_next_key(&self, p: &Painter, r: Rect, fr: &mut Frame) -> bool {
        if self.next_key().is_none() {
            return false;
        }
        let b = Btn::RvNext;
        button_look(p, r, "Next Key Move", slate(), TXT, self.cur_hover == Some(Hit::Btn(b)), true, 0.0);
        fr.hits.push((r, Hit::Btn(b), false));
        fr.tip(r, "Your next mistake or standout move (M)");
        true
    }

    /// The recap's Moves tab, left part: your key moves. Returns the y under them.
    pub(super) fn draw_keys(&self, p: &Painter, at: Pos2, w: f32, r: &Replay, watch: bool, fr: &mut Frame) -> f32 {
        label(p, pos2(at.x, at.y + 8.0), Align2::LEFT_CENTER, "Your key moves", 10.5, GOLD2);
        let mut y = at.y + 22.0;
        let js = self.judged_of(r);
        let words = self.mom_of(r).and_then(|m| m.words.lock().unwrap().clone());
        // (the words follow the last verdict by a moment)
        let busy = self.review_progress(r).or(words.is_none().then_some(1.0));
        let words = words.unwrap_or_default();
        let ks = keys(&js, r.seat.min(1), self.n_keys());
        if busy.is_some() || ks.is_empty() {
            let t = match busy {
                Some(f) => format!("Grading every move… {:.0}%", f * 100.0),
                None => "Nothing stood out: no mistakes, no brilliancies.".into(),
            };
            text_rot(p, pos2(at.x, y + 12.0), Align2::LEFT_CENTER, &t, body(13.0), DIM, 0.0);
            return y + 30.0;
        }
        for (k, j) in ks.iter().enumerate() {
            let row = Rect::from_min_size(pos2(at.x, y), vec2(w, 42.0));
            let b = Btn::RvMove(k as u8);
            row_box(p, row, false, watch && self.cur_hover == Some(Hit::Btn(b)));
            badge_of(p, pos2(row.left() + 20.0, row.center().y), 11.0, j.grade);
            let wd = words.get(&j.at).cloned().unwrap_or_default();
            let tx = row.left() + 40.0;
            let when = if wd.turn == 0 { "Mulligan".to_string() } else { format!("Turn {}", wd.turn) };
            let end = if j.grade.is_bad() { cost(j) } else { j.grade.name().into() };
            let er = text_rot(
                p,
                pos2(row.right() - 10.0, row.top() + 13.0),
                Align2::RIGHT_CENTER,
                &end,
                bold(13.0),
                colour(j.grade),
                0.0,
            );
            let made = format!("{when}: {}", clean(&wd.made));
            let better = if wd.better.is_empty() {
                format!("Everything else was at least {:.0}% worse", ((j.played - j.other) * 100.0).max(1.0))
            } else {
                format!("Better: {}", clean(&wd.better))
            };
            for (dy, t, f, c, x1) in
                [(13.0, made, bold(13.0), TXT, er.left()), (30.0, better, body(12.5), DIM, row.right())]
            {
                let t = clip_text(p, &t, f.clone(), x1 - tx - 10.0);
                text_rot(p, pos2(tx, row.top() + dy), Align2::LEFT_CENTER, &t, f, c, 0.0);
            }
            if watch {
                fr.hits.push((row, Hit::Btn(b), true));
                fr.tip(row, "Watch this move");
            }
            y += 46.0;
        }
        y
    }

    /// The Moves tab's other part: each side's accuracy and how many of each label. Returns the y under it.
    pub(super) fn draw_accuracy(&self, p: &Painter, at: Pos2, w: f32, r: &Replay, foe: &str, fr: &mut Frame) -> f32 {
        let you = r.seat.min(1);
        let js = self.judged_of(r);
        let ready = self.review_progress(r).is_none();
        let (c1, c2) = (at.x + w - 86.0, at.x + w - 28.0);
        label(p, pos2(at.x, at.y + 8.0), Align2::LEFT_CENTER, "Accuracy", 10.5, GOLD2);
        p.text(pos2(c1, at.y + 8.0), Align2::CENTER_CENTER, "You", bold(12.0), ME);
        p.text(pos2(c2, at.y + 8.0), Align2::CENTER_CENTER, foe, bold(12.0), OPP);
        let y = at.y + 32.0;
        for (c, pi) in [(c1, you), (c2, 1 - you)] {
            let t = if ready { acc(grade::accuracy(&js, pi)) } else { "–".into() };
            p.text(pos2(c, y), Align2::CENTER_CENTER, t, figure(22.0), TXT);
        }
        text_rot(p, pos2(at.x, y), Align2::LEFT_CENTER, "Out of 100", body(12.5), DIM, 0.0);
        let mut y = y + 18.0;
        for (k, g) in Grade::ALL.into_iter().filter(|g| *g != Grade::Forced).enumerate() {
            let row = Rect::from_min_size(pos2(at.x, y), vec2(w, 22.0));
            if k % 2 == 0 {
                p.rect_filled(row, 3.0, alpha(Color32::WHITE, 0.03));
            }
            badge_of(p, pos2(row.left() + 12.0, row.center().y), 8.0, g);
            text_rot(p, pos2(row.left() + 28.0, row.center().y), Align2::LEFT_CENTER, g.name(), body(13.0), TXT, 0.0);
            for (c, pi) in [(c1, you), (c2, 1 - you)] {
                let n = grade::count(&js, pi, g);
                let col = if n == 0 { alpha(DIM, 0.6) } else { TXT };
                p.text(pos2(c, row.center().y), Align2::CENTER_CENTER, n.to_string(), bold(13.0), col);
            }
            fr.tip(row, tip(g));
            y += 22.0;
        }
        y
    }
}

/// What a label means, for the hover tips.
fn tip(g: Grade) -> &'static str {
    match g {
        Grade::Brilliant => "Gave something up on the spot, and it was clearly the best move",
        Grade::Great => "The one good move, and not the obvious one",
        Grade::Best => "Nothing better was found",
        Grade::Excellent => "Up to 2% of win chance short of the best",
        Grade::Good => "2–5% of win chance short of the best",
        Grade::Inaccuracy => "Cost 5–10% of win chance",
        Grade::Mistake => "Cost 10–20% of win chance",
        Grade::Miss => "Passed up a winning chance, with the game still open",
        Grade::Blunder => "Cost 20% of win chance or more",
        Grade::Forced => "The only thing to do; not counted",
    }
}

pub(super) const REVIEW_NOTE: &str = "Each move is judged on what its player could know: hidden cards are guessed, then the AI plays it out from there. It's a guide. The AI can miss a plan you had, most of all with hidden cards.";

#[cfg(test)]
mod tests {
    use super::*;
    fn j(at: usize, pi: usize, grade: Grade, loss: f32) -> Judged {
        Judged { at, pi, grade, played: 0.5, other: 0.5, loss, alt: None, worlds: 1 }
    }
    #[test]
    fn key_moves_are_yours_the_costliest_and_in_order() {
        let mut v: Vec<Judged> = (0..12).map(|k| j(k, 0, Grade::Mistake, 0.1 + k as f32 / 100.0)).collect();
        v.push(j(12, 1, Grade::Blunder, 0.6));
        v.push(j(13, 0, Grade::Brilliant, 0.0));
        v.push(j(14, 0, Grade::Best, 0.0));
        let k: Vec<usize> = keys(&v, 0, 8).iter().map(|x| x.at).collect();
        assert_eq!(k, [5, 6, 7, 8, 9, 10, 11, 13]);
        assert_eq!(keys(&v, 1, 8).len(), 1);
    }
}
