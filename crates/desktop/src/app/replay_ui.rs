//! Replays. Every game is recorded and saved when it ends or when you leave it (the newest 50 are
//! kept, starred ones past that). The viewer rebuilds every position from the saved inputs and
//! steps through them: one move at a time or a turn at a time, with the log in step.

use super::*;
use crate::replays::{self, Saved};
use rb_engine::catalog::catalog;
use rb_engine::replay::{Input, Replay};

/// The replay list.
pub(super) struct RList {
    pub items: Vec<Saved>,
    pub scroll: f32,
    /// a delete waiting for its second click
    pub armed: Option<usize>,
}

pub(super) struct Viewer {
    pub r: Replay,
    /// every position: [0] the start, [i] after input i
    pub states: Vec<Game>,
    /// set when an input stopped applying (the rules changed since the game was saved)
    pub err: Option<String>,
    /// positions worth stopping at (indices into `states`): passes that changed nothing are skipped
    pub stops: Vec<usize>,
    /// where we are, as an index into `stops`
    pub at: usize,
    /// the first stop of each turn: (that player's turn number, as the log counts it; the player; index into `stops`)
    pub turns: Vec<(u32, usize, usize)>,
    /// autoplay: when the last step was taken
    pub playing: Option<f64>,
    /// show the AI's hand and hidden cards
    pub reveal: bool,
}

/// Seconds between steps when playing.
const PLAY_STEP: f64 = 0.9;

impl Viewer {
    pub fn open(r: Replay) -> Result<Viewer, String> {
        let (states, err) = r.states()?;
        let mut stops = vec![0];
        for i in 1..states.len() {
            let silent = matches!(r.inputs[i - 1], Input::Act { a: Action::Pass, .. })
                && states[i].log_n == states[i - 1].log_n
                && states[i].pending.is_none() == states[i - 1].pending.is_none();
            if !silent || i + 1 == states.len() {
                stops.push(i);
            }
        }
        let mut turns: Vec<(u32, usize, usize)> = vec![];
        let mut seen = 0;
        for (k, &s) in stops.iter().enumerate() {
            let g = &states[s];
            if g.turn_num >= 1 && g.turn_num != seen {
                seen = g.turn_num;
                turns.push((g.players[g.active].turns, g.active, k));
            }
        }
        Ok(Viewer { r, states, err, stops, at: 0, turns, playing: None, reveal: false })
    }
    pub fn game(&self) -> &Game {
        &self.states[self.stops[self.at]]
    }
    /// The position at the previous stop: what this step changed is everything after it.
    pub fn before(&self) -> &Game {
        &self.states[self.stops[self.at.saturating_sub(1)]]
    }
    pub fn last(&self) -> usize {
        self.stops.len() - 1
    }
    pub fn step(&mut self, d: i32) {
        self.at = (self.at as i64 + d as i64).clamp(0, self.last() as i64) as usize;
    }
    /// Which entry of `turns` we're in (None during the mulligan).
    pub fn turn_idx(&self) -> Option<usize> {
        self.turns.iter().rposition(|t| t.2 <= self.at)
    }
    /// Back: to the start of this turn, or the turn before if already there. Forward: the next turn.
    pub fn turn(&mut self, d: i32) {
        let cur = self.turn_idx();
        if d < 0 {
            match cur {
                Some(i) if self.turns[i].2 < self.at => self.at = self.turns[i].2,
                Some(i) if i > 0 => self.at = self.turns[i - 1].2,
                _ => self.at = 0,
            }
        } else {
            let next = cur.map_or(0, |i| i + 1);
            self.at = self.turns.get(next).map_or(self.last(), |t| t.2);
        }
    }
    /// What happened at this step, in a line.
    pub fn describe(&self) -> Option<(usize, String)> {
        if self.at == 0 {
            return None;
        }
        let i = self.stops[self.at] - 1;
        let inp = &self.r.inputs[i];
        Some((inp.player(), describe(&self.states[i], inp, self.reveal, self.r.seat)))
    }
}

fn who(p: usize, you: usize) -> &'static str {
    if p == you {
        "You"
    } else {
        "Opponent"
    }
}
pub(super) fn dest_name(g: &Game, d: Dest) -> String {
    match d {
        Dest::Base => "base".into(),
        Dest::Bf(i) => g.bf_name(i).into(),
    }
}
pub(super) fn card_name(g: &Game, uid: u32) -> Option<&'static str> {
    g.players
        .iter()
        .flat_map(|pl| pl.hand.iter().chain(pl.champion.iter()).chain(pl.deck.iter()).chain(pl.trash.iter()))
        .find(|c| c.uid == uid)
        .map(|c| def(c.id).name)
        .or_else(|| {
            let n = g.name_of(uid);
            (n != "?").then_some(n)
        })
}

/// One input in words, read against the position it was made in.
pub(super) fn describe(prev: &Game, inp: &Input, reveal: bool, you: usize) -> String {
    match inp {
        Input::Act { p, a } => {
            let w = who(*p, you);
            match a {
                Action::Concede => format!("{w} conceded"),
                Action::Mulligan(v) => {
                    if v.is_empty() {
                        format!("{w} kept the opening hand")
                    } else {
                        format!("{w} set aside {} card{} (mulligan)", v.len(), if v.len() == 1 { "" } else { "s" })
                    }
                }
                Action::Play { uid, from_hidden, loc, .. } => {
                    let nm = uid
                        .and_then(|u| prev.card_in_hand(*p, u).map(|c| def(c.id).name).or_else(|| card_name(prev, u)))
                        .or_else(|| {
                            from_hidden
                                .and_then(|i| prev.bfs.get(i))
                                .and_then(|b| b.facedown.as_ref())
                                .map(|f| def(f.card.id).name)
                        })
                        .unwrap_or("a card");
                    format!(
                        "{w} played {nm}{}{}",
                        if from_hidden.is_some() { " from hiding" } else { "" },
                        loc.map(|d| format!(" to {}", dest_name(prev, d))).unwrap_or_default()
                    )
                }
                Action::Hide { uid, bf } => format!(
                    "{w} hid {} at {}",
                    if *p == you || reveal { card_name(prev, *uid).unwrap_or("a card") } else { "a card" },
                    prev.bf_name(*bf)
                ),
                Action::Move { uids, dest } => format!(
                    "{w} moved {} to {}",
                    uids.iter().map(|u| prev.name_of(*u)).collect::<Vec<_>>().join(", "),
                    dest_name(prev, *dest)
                ),
                Action::Ability { src, .. } => format!("{w} used {}", prev.name_of(*src)),
                Action::Pass => format!("{w} passed"),
                Action::EndTurn => format!("{w} ended the turn"),
            }
        }
        Input::Ans { p, a } => {
            let req = prev.pending_req();
            let pick = |u: u32| -> String {
                if let Some(Req::PickCard { options, cards, .. }) = req {
                    if let Some(k) = options.iter().position(|o| *o == u) {
                        return def(cards[k]).name.to_string();
                    }
                }
                card_name(prev, u).unwrap_or("?").to_string()
            };
            let ans = match a {
                Ans::Bool(b) => {
                    if *b {
                        "yes".into()
                    } else {
                        "no".into()
                    }
                }
                Ans::Uid(Some(u)) => pick(*u),
                Ans::Uid(None) => "nothing".into(),
                Ans::Cards(v) => {
                    if v.is_empty() {
                        "no cards".into()
                    } else {
                        v.iter().map(|u| pick(*u)).collect::<Vec<_>>().join(", ")
                    }
                }
                Ans::Mode(i) => match req {
                    Some(Req::Mode { options, .. }) => options.get(*i).cloned().unwrap_or_default(),
                    _ => format!("option {}", i + 1),
                },
                Ans::Assign(v) => format!(
                    "damage: {}",
                    v.iter().map(|(u, n)| format!("{n} to {}", prev.name_of(*u))).collect::<Vec<_>>().join(", ")
                ),
                Ans::Loc(d) => dest_name(prev, *d),
            };
            let q = req.map(|r| r.prompt().trim_end_matches(['.', ':', '?']).to_string()).unwrap_or_default();
            if q.is_empty() {
                format!("{} chose {ans}", who(*p, you))
            } else {
                format!("{q} → {} chose {ans}", who(*p, you))
            }
        }
    }
}

/// "3 min ago", "yesterday", "12 days ago".
fn ago(when: u64, now: u64) -> String {
    let s = now.saturating_sub(when);
    match s {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", s / 60),
        3600..=86_399 => format!("{} h ago", s / 3600),
        86_400..=172_799 => "yesterday".into(),
        172_800..=2_591_999 => format!("{} days ago", s / 86_400),
        _ => date(when),
    }
}
/// "Nov 24, 2025" (UTC) from Unix seconds.
pub(super) fn date(secs: u64) -> String {
    // days to civil date (Howard Hinnant's algorithm)
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{} {d}, {y}", M[(m - 1) as usize])
}

impl App {
    // ------------------------------------------------------------------ saving
    /// Save the recorded game once it's over, or as soon as you leave it.
    pub(super) fn poll_live(&mut self, now: f64) {
        if self.live.is_none() {
            return;
        }
        let Some(g) = self.g.take() else { return };
        if g.winner.is_some() || self.screen != Screen::Game {
            self.save_live(&g, now);
        }
        self.g = Some(g);
    }
    /// Save the game so far without ending its recording: the iPhone does this whenever the app
    /// leaves the foreground (it may be closed from there), and the game carries on recording when
    /// you come back, to be saved again, finished, under the same name.
    pub(super) fn snapshot_live(&self, g: &Game) {
        let Some(r) = self.live.as_ref() else { return };
        let mut r = r.clone();
        r.finish(g);
        if r.inputs.is_empty() {
            return;
        }
        let _ = replays::save(&r);
    }
    pub(super) fn save_live(&mut self, g: &Game, now: f64) {
        let Some(mut r) = self.live.take() else { return };
        r.finish(g);
        if r.inputs.is_empty() {
            return;
        }
        if let Err(e) = replays::save(&r) {
            self.toast(format!("Couldn't save the replay: {e}"), OPP, now);
        }
        crate::stats::record(&r);
        self.last_rep = Some(r);
    }

    // ------------------------------------------------------------------ list
    pub(super) fn open_replays(&mut self) {
        let keep = self.rlist.as_ref().map_or(0.0, |l| l.scroll);
        self.rlist = Some(RList { items: replays::list(), scroll: keep, armed: None });
        self.viewer = None;
        self.overlay = None;
        self.sel = Sel::None;
        if self.mp.is_none() {
            self.seat = 0;
        }
        self.screen = Screen::Replays;
    }
    fn watch(&mut self, i: usize, now: f64) {
        let Some(r) = self.rlist.as_ref().and_then(|l| l.items.get(i)).map(|s| s.r.clone()) else { return };
        self.view_replay(r, now);
    }
    pub(super) fn view_replay(&mut self, r: Replay, now: f64) {
        self.start_momentum(&r);
        self.replay_from_game = false;
        match Viewer::open(r) {
            Err(e) => self.toast(format!("This replay can't be opened: {e}"), OPP, now),
            Ok(v) => {
                let cat = catalog();
                crate::art::set_printings(
                    v.r.printings
                        .iter()
                        .flatten()
                        .filter_map(|(k, c)| cat.by_code(k).and_then(|i| cat.cid(i)).map(|id| (id, c.clone())))
                        .collect::<Vec<_>>(),
                );
                let start = v.states[0].clone();
                self.set_names(&start);
                if let Some(e) = &v.err {
                    self.toast(format!("{e}. The replay stops there."), WARN, now);
                }
                // watch from the side you played (seat 1 if you joined a friend's game)
                self.seat = v.r.seat.min(1);
                self.viewer = Some(v);
                self.sel = Sel::None;
                self.overlay = None;
                self.drag = None;
                self.toasts.clear();
                self.floats.clear();
                self.ghosts.clear();
                self.pops.clear();
                self.spot = None;
                self.banner = None;
                self.screen = Screen::Replay;
            }
        }
    }

    pub(super) fn draw_replays(&self, p: &Painter, full: Rect, now: f64, fr: &mut Frame) {
        let Some(l) = &self.rlist else { return };
        if self.form.phone() {
            return self.draw_replays_phone(p, full, fr);
        }
        let hov = |h: Hit| self.cur_hover == Some(h);
        use super::shell::MARGIN;
        let w = (full.width() - MARGIN * 2.0).min(1180.0);
        let x0 = full.center().x - w / 2.0;
        let starred = l.items.iter().filter(|s| s.r.starred).count();
        let sub = if l.items.is_empty() {
            String::new()
        } else if starred > 0 {
            format!("{} saved · {starred} starred", l.items.len())
        } else {
            format!("{} saved · the newest {} are kept", l.items.len(), replays::KEEP)
        };
        let (row, tend) = self.page_head(p, x0, x0 + w, full.top(), None, "Replays", &sub, fr);
        fr.tip(
            Rect::from_min_max(row.min, pos2(tend, row.bottom())),
            format!(
                "Every game is saved. The newest {} are kept (and {} goldfish games); star one to keep it longer.",
                replays::KEEP,
                replays::KEEP_GOLDFISH
            ),
        );
        let panel_r = Rect::from_min_max(pos2(x0, row.bottom()), pos2(x0 + w, full.bottom() - MARGIN));
        if l.items.is_empty() {
            self.empty_state(
                p,
                panel_r,
                "No replays yet",
                "Every game is saved when it ends. Watch it back move by move, with either hand shown.",
                Some(("Go to Play", Btn::Nav(0))),
                fr,
            );
            return;
        }
        panel(p, panel_r, 3.0, LINE);
        let list = panel_r.shrink2(vec2(20.0, 18.0));
        fr.bscroll.push((list, 0, f32::MAX));
        let pc = p.with_clip_rect(list);
        let rh = 66.0;
        let gap = 8.0;
        let secs = replays::now_secs();
        for (i, s) in l.items.iter().enumerate() {
            let y = list.top() + i as f32 * (rh + gap) - l.scroll;
            if y + rh < list.top() || y > list.bottom() {
                continue;
            }
            let r = Rect::from_min_size(pos2(list.left(), y), vec2(list.width(), rh));
            let vis = r.intersect(list);
            let row_hov = hov(Hit::Btn(Btn::RWatch(i)));
            row_box(&pc, r, false, row_hov);
            fr.hits.push((vis, Hit::Btn(Btn::RWatch(i)), false));
            // star
            let st = Rect::from_center_size(pos2(r.left() + 30.0, r.center().y), vec2(34.0, 34.0));
            let sh = hov(Hit::Btn(Btn::RStar(i)));
            star(
                &pc,
                st.center(),
                11.0,
                if s.r.starred {
                    GOLD2
                } else if sh {
                    GOLD
                } else {
                    alpha(DIM, 0.45)
                },
                s.r.starred,
            );
            if st.intersects(list) {
                fr.hits.push((st.intersect(list), Hit::Btn(Btn::RStar(i)), false));
            }
            // legends
            let leg = |k: usize| -> Option<Cid> {
                s.r.decks.get(k).and_then(|d| catalog().by_code(&d.legend)).and_then(|i| catalog().cid(i))
            };
            // (from the side it was played: yours first; a table's other seats after)
            let n = s.r.decks.len().max(2);
            let me = s.r.seat.min(n - 1);
            let them = if me == 0 { 1 } else { 0 };
            let seats: Vec<usize> = std::iter::once(me).chain((1..n).map(|j| (me + j) % n)).collect();
            let mut x = r.left() + 60.0;
            for k in seats.iter().copied() {
                let tr = Rect::from_min_size(pos2(x, r.top() + 9.0), vec2(34.0, 48.0));
                if let Some(id) = leg(k) {
                    thumb(&pc, tr, id, false);
                }
                x += if n > 2 { 30.0 } else { 40.0 };
            }
            let names = |k: usize| leg(k).map(|id| def(id).name).unwrap_or("?");
            let vs = if n > 2 {
                format!("{} · {} players", s.r.mode.name(), n)
            } else {
                format!("{}  vs  {}", names(me), names(them))
            };
            let name_w = r.width() * 0.36;
            text_rot(
                &pc,
                pos2(x + 6.0, r.top() + 22.0),
                Align2::LEFT_CENTER,
                &clip_text(&pc, &vs, bold(15.0), name_w),
                bold(15.0),
                TXT,
                0.0,
            );
            text_rot(
                &pc,
                pos2(x + 6.0, r.top() + 44.0),
                Align2::LEFT_CENTER,
                &clip_text(&pc, &format!("{}  ·  {}", s.r.label, ago(s.r.when, secs)), body(13.0), name_w),
                body(13.0),
                DIM,
                0.0,
            );
            // result
            let won = |w: usize| w == s.r.seat || (s.r.mode == rb_engine::game::Mode::Duo && w % 2 == s.r.seat % 2);
            let (res, col) = match s.r.winner {
                Some(w) if won(w) => ("WON", OK),
                Some(_) => ("LOST", OPP),
                None => ("UNFINISHED", DIM),
            };
            let rx = x + 12.0 + name_w;
            let chip = Rect::from_min_size(pos2(rx, r.center().y - 13.0), vec2(104.0, 26.0));
            pc.rect_filled(chip, 2.0, BG0);
            pc.rect_stroke(chip, 2.0, Stroke::new(1.2, col), egui::StrokeKind::Inside);
            pc.text(chip.center(), Align2::CENTER_CENTER, res, bold(12.0), col);
            text_rot(
                &pc,
                pos2(chip.right() + 16.0, r.center().y),
                Align2::LEFT_CENTER,
                &if n > 2 {
                    format!(
                        "{}  ·  {} turns",
                        seats
                            .iter()
                            .map(|&k| s.r.points.get(k).copied().unwrap_or(0).to_string())
                            .collect::<Vec<_>>()
                            .join("–"),
                        s.r.turns
                    )
                } else {
                    format!(
                        "{}–{}  ·  {} turns",
                        s.r.points.get(me).copied().unwrap_or(0),
                        s.r.points.get(them).copied().unwrap_or(0),
                        s.r.turns
                    )
                },
                body(13.5),
                TXT,
                0.0,
            );
            // actions
            let dl = Rect::from_min_size(pos2(r.right() - 48.0, r.center().y - 17.0), vec2(36.0, 34.0));
            let armed = l.armed == Some(i);
            button_look(
                &pc,
                dl,
                if armed { "?" } else { "×" },
                if armed { red() } else { slate() },
                if armed { TXT } else { DIM },
                hov(Hit::Btn(Btn::RDel(i))),
                true,
                0.0,
            );
            if dl.intersects(list) {
                fr.hits.push((dl.intersect(list), Hit::Btn(Btn::RDel(i)), false));
            }
            let wb = Rect::from_min_size(pos2(dl.left() - 112.0, r.center().y - 17.0), vec2(104.0, 34.0));
            button_look(
                &pc,
                wb,
                if armed { "Delete it?" } else { "Watch" },
                if armed {
                    slate()
                } else if row_hov {
                    accent()
                } else {
                    slate()
                },
                if row_hov && !armed { ON_ACCENT } else { TXT },
                false,
                true,
                0.0,
            );
            if armed {
                fr.hits.push((wb.intersect(list), Hit::Btn(Btn::RDel(i)), false));
            }
        }
        let total = l.items.len() as f32 * (rh + gap) - gap;
        if total > list.height() {
            let f = list.height() / total;
            let off = l.scroll / total;
            let tr = Rect::from_min_size(
                pos2(list.right() + 8.0, list.top() + off * list.height()),
                vec2(3.0, list.height() * f),
            );
            p.rect_filled(tr, 1.5, alpha(GOLD_DK, 0.8));
        }
        let _ = now;
    }

    /// The replay list on a phone: a row per game, tap it to watch; the star keeps it, × deletes it.
    fn draw_replays_phone(&self, p: &Painter, full: Rect, fr: &mut Frame) {
        use super::phone::{pg, PAD};
        let Some(l) = &self.rlist else { return };
        let hov = |h: Hit| self.cur_hover == Some(h);
        let (_row, bd) = self.ph_head(p, full, None, "Replays", fr);
        if l.items.is_empty() {
            self.empty_state(
                p,
                bd.shrink2(vec2(PAD, 12.0)),
                "No replays yet",
                "Every game is saved when it ends. Watch it back move by move, with either hand shown.",
                Some(("Go to Play", Btn::Nav(0))),
                fr,
            );
            return;
        }
        let x0 = bd.left() + PAD;
        let x1 = bd.right() - PAD;
        let wide = self.form == super::phone::Form::Wide;
        let secs = replays::now_secs();
        let starred = l.items.iter().filter(|s| s.r.starred).count();
        self.ph_scroll(p, bd, pg::REPLAYS, fr, |p, mut y, fr| {
            y += 6.0;
            let sub = if starred > 0 {
                format!("{} saved · {starred} starred", l.items.len())
            } else {
                format!("{} saved · the newest {} are kept", l.items.len(), replays::KEEP)
            };
            text_rot(p, pos2(x0, y + 10.0), Align2::LEFT_CENTER, &sub, body(12.5), DIM, 0.0);
            y += 26.0;
            let cols = if wide { 2 } else { 1 };
            let cw = (x1 - x0 - 8.0 * (cols as f32 - 1.0)) / cols as f32;
            let rh = 84.0;
            for (i, s) in l.items.iter().enumerate() {
                let r = Rect::from_min_size(
                    pos2(x0 + (i % cols) as f32 * (cw + 8.0), y + (i / cols) as f32 * (rh + 8.0)),
                    vec2(cw, rh),
                );
                let row_hov = hov(Hit::Btn(Btn::RWatch(i)));
                row_box(p, r, false, row_hov);
                fr.hits.push((r, Hit::Btn(Btn::RWatch(i)), false));
                let leg = |k: usize| -> Option<Cid> {
                    s.r.decks.get(k).and_then(|d| catalog().by_code(&d.legend)).and_then(|i| catalog().cid(i))
                };
                let n = s.r.decks.len().max(2);
                let me = s.r.seat.min(n - 1);
                let them = if me == 0 { 1 } else { 0 };
                let seats: Vec<usize> = std::iter::once(me).chain((1..n).map(|j| (me + j) % n)).collect();
                let mut x = r.left() + 10.0;
                for k in seats.iter().copied().take(4) {
                    let tr = Rect::from_min_size(pos2(x, r.top() + 10.0), vec2(36.0, 50.0));
                    if let Some(id) = leg(k) {
                        thumb(p, tr, id, false);
                    }
                    x += if n > 2 { 22.0 } else { 30.0 };
                }
                x += 18.0;
                let names = |k: usize| leg(k).map(|id| def(id).name).unwrap_or("?");
                let vs = if n > 2 {
                    format!("{} · {} players", s.r.mode.name(), n)
                } else {
                    format!("{} vs {}", names(me), names(them))
                };
                let tw = r.right() - x - 52.0;
                text_rot(
                    p,
                    pos2(x, r.top() + 20.0),
                    Align2::LEFT_CENTER,
                    &clip_text(p, &vs, bold(14.5), tw),
                    bold(14.5),
                    TXT,
                    0.0,
                );
                text_rot(
                    p,
                    pos2(x, r.top() + 40.0),
                    Align2::LEFT_CENTER,
                    &clip_text(p, &format!("{} · {}", s.r.label, ago(s.r.when, secs)), body(12.0), tw),
                    body(12.0),
                    DIM,
                    0.0,
                );
                let won = |w: usize| w == s.r.seat || (s.r.mode == rb_engine::game::Mode::Duo && w % 2 == s.r.seat % 2);
                let (res, col) = match s.r.winner {
                    Some(w) if won(w) => ("WON", OK),
                    Some(_) => ("LOST", OPP),
                    None => ("UNFINISHED", DIM),
                };
                let rw = p.layout_no_wrap(res.to_string(), bold(11.0), col).size().x + 14.0;
                let chip = Rect::from_min_size(pos2(x, r.top() + 54.0), vec2(rw, 22.0));
                p.rect_filled(chip, 2.0, BG0);
                p.rect_stroke(chip, 2.0, Stroke::new(1.2, col), egui::StrokeKind::Inside);
                p.text(chip.center(), Align2::CENTER_CENTER, res, bold(11.0), col);
                let score = if n > 2 {
                    format!(
                        "{} · {} turns",
                        seats
                            .iter()
                            .map(|&k| s.r.points.get(k).copied().unwrap_or(0).to_string())
                            .collect::<Vec<_>>()
                            .join("–"),
                        s.r.turns
                    )
                } else {
                    format!(
                        "{}–{} · {} turns",
                        s.r.points.get(me).copied().unwrap_or(0),
                        s.r.points.get(them).copied().unwrap_or(0),
                        s.r.turns
                    )
                };
                text_rot(
                    p,
                    pos2(chip.right() + 10.0, chip.center().y),
                    Align2::LEFT_CENTER,
                    &score,
                    body(12.5),
                    TXT,
                    0.0,
                );
                // star and delete, stacked at the right
                let st = Rect::from_min_size(pos2(r.right() - 46.0, r.top() + 2.0), vec2(44.0, 40.0));
                star(
                    p,
                    st.center(),
                    11.0,
                    if s.r.starred {
                        GOLD2
                    } else if hov(Hit::Btn(Btn::RStar(i))) {
                        GOLD
                    } else {
                        alpha(DIM, 0.5)
                    },
                    s.r.starred,
                );
                fr.hits.push((st, Hit::Btn(Btn::RStar(i)), false));
                let armed = l.armed == Some(i);
                let dl = Rect::from_min_size(pos2(r.right() - 44.0, r.bottom() - 40.0), vec2(36.0, 32.0));
                button_look(
                    p,
                    dl,
                    if armed { "?" } else { "×" },
                    if armed { red() } else { slate() },
                    if armed { TXT } else { DIM },
                    hov(Hit::Btn(Btn::RDel(i))),
                    true,
                    0.0,
                );
                fr.hits.push((dl, Hit::Btn(Btn::RDel(i)), false));
                if armed {
                    text_rot(
                        p,
                        pos2(dl.left() - 8.0, dl.center().y),
                        Align2::RIGHT_CENTER,
                        "Tap ? to delete",
                        bold(11.5),
                        OPP,
                        0.0,
                    );
                }
            }
            y + l.items.len().div_ceil(cols) as f32 * (rh + 8.0) + 6.0
        });
    }

    pub(super) fn replays_input(
        &mut self,
        ctx: &egui::Context,
        resp: &egui::Response,
        pointer: Option<Pos2>,
        fr: &Frame,
        now: f64,
    ) {
        let top = |pos: Pos2| -> Option<Hit> { super::phone::pick(pos, &fr.hits) };
        if let (Some(pos), Some(l)) = (pointer, self.rlist.as_mut()) {
            let dy = ctx.input(|i| i.smooth_scroll_delta.y);
            if dy != 0.0 {
                if let Some((r, _, _)) = fr.bscroll.first() {
                    if r.contains(pos) {
                        let max = (l.items.len() as f32 * 74.0 - 8.0 - r.height()).max(0.0);
                        l.scroll = (l.scroll - dy).clamp(0.0, max);
                    }
                }
            }
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.screen = Screen::Menu;
            self.rlist = None;
            return;
        }
        if resp.clicked() {
            if let Some(pos) = pointer {
                if let Some(Hit::Btn(b)) = top(pos) {
                    self.on_replay_btn(b, now);
                }
            }
        }
    }

    /// Screenshot scenes: `replays`, `replay` (RB_AT=move, RB_REVEAL=1), `replay_pile`, `replay_log`.
    pub(super) fn scene_replay(&mut self, s: &str) {
        let (_, foe) = self.seats();
        self.open_replays();
        if s == "replays" {
            return;
        }
        self.watch(0, 0.0);
        if let Some(v) = self.viewer.as_mut() {
            v.at = std::env::var("RB_AT").ok().and_then(|x| x.parse().ok()).unwrap_or(v.last() / 2).min(v.last());
            v.reveal = std::env::var("RB_REVEAL").is_ok();
        }
        if let Some(k) = std::env::var("RB_RECAP_TAB").ok().and_then(|x| x.parse().ok()) {
            self.recap_tab = k;
        }
        if s == "replay_recap" {
            self.open_recap();
        }
        if s == "replay_pile" {
            self.overlay = Some(Btn::Pile(foe as u8, 0));
        }
        if s == "replay_log" {
            self.overlay = Some(Btn::Log);
        }
    }

    // ------------------------------------------------------------------ viewer
    pub(super) fn replay_input(
        &mut self,
        ctx: &egui::Context,
        resp: &egui::Response,
        pointer: Option<Pos2>,
        fr: &Frame,
        now: f64,
    ) {
        let top = |pos: Pos2| -> Option<Hit> { super::phone::pick(pos, &fr.hits) };
        if resp.clicked() {
            if let Some(pos) = pointer {
                match top(pos) {
                    Some(Hit::Btn(b)) => self.on_replay_btn(b, now),
                    Some(h) => {
                        if let Some(id) = self.viewer.as_ref().and_then(|v| self.hit_card(v.game(), h, v.reveal)) {
                            self.sel = Sel::Inspect(id, None);
                        }
                    }
                    None => {
                        if self.overlay.is_none() {
                            self.sel = Sel::None;
                        }
                    }
                }
            }
        }
        if resp.secondary_clicked() {
            self.sel = Sel::None;
        }
        if self.overlay.is_some() {
            let dy = ctx.input(|i| i.smooth_scroll_delta.y);
            self.overlay_scroll(dy);
        }
        let keys = ctx.input(|i| {
            [
                Key::ArrowLeft,
                Key::ArrowRight,
                Key::ArrowUp,
                Key::ArrowDown,
                Key::Home,
                Key::End,
                Key::Space,
                Key::Escape,
                Key::PageUp,
                Key::PageDown,
                Key::M,
            ]
            .map(|k| i.key_pressed(k))
        });
        if keys[7] {
            if self.overlay.is_some() {
                self.overlay = None;
            } else {
                self.on_replay_btn(Btn::RBack, now);
                return;
            }
        }
        self.scrub(ctx, fr);
        self.scene_key();
        let acts = [
            (0, Btn::RStep(-1)),
            (1, Btn::RStep(1)),
            (2, Btn::RTurn(-1)),
            (3, Btn::RTurn(1)),
            (8, Btn::RTurn(-1)),
            (9, Btn::RTurn(1)),
            (4, Btn::RHome),
            (5, Btn::REnd),
            (6, Btn::RPlay),
            (10, Btn::RvNext),
        ];
        for (k, b) in acts {
            if keys[k] {
                self.on_replay_btn(b, now);
            }
        }
        if let Some(v) = self.viewer.as_mut() {
            if let Some(t) = v.playing {
                if now - t >= PLAY_STEP {
                    if v.at < v.last() {
                        v.step(1);
                        v.playing = Some(now);
                    } else {
                        v.playing = None;
                    }
                }
            }
        }
    }

    pub(super) fn on_replay_btn(&mut self, b: Btn, now: f64) {
        let step = matches!(b, Btn::RStep(_) | Btn::RTurn(_) | Btn::RHome | Btn::REnd | Btn::RJump(_));
        if step {
            self.sel = Sel::None;
        }
        // opened from a finished game's recap: every way out goes back to that game's end screen
        if self.replay_from_game && matches!(b, Btn::RBack | Btn::Menu | Btn::ToMenu) {
            self.replay_from_game = false;
            self.viewer = None;
            self.overlay = Some(Btn::Recap);
            self.sel = Sel::None;
            self.seat = 0;
            self.screen = Screen::Game;
            return;
        }
        match b {
            Btn::Recap => self.open_recap(),
            Btn::RMoment(k) => self.go_to_moment(Some(k as usize), now),
            Btn::RecapWatch => self.go_to_moment(None, now),
            Btn::RecapTab(k) => self.set_recap_tab(k),
            Btn::RvMove(k) => self.go_to_key(k as usize, now),
            Btn::RvNext => self.go_to_next_key(),
            Btn::Replays => self.open_replays(),
            Btn::RBack => {
                if self.screen == Screen::Replay {
                    self.open_replays()
                } else {
                    self.screen = Screen::Menu;
                    self.rlist = None;
                    if self.mp.is_none() {
                        self.seat = 0;
                    }
                }
            }
            Btn::RWatch(i) => {
                if self.rlist.as_ref().is_some_and(|l| l.armed.is_some()) {
                    if let Some(l) = self.rlist.as_mut() {
                        l.armed = None;
                    }
                } else {
                    self.watch(i, now)
                }
            }
            Btn::RStar(i) => {
                let Some(l) = self.rlist.as_mut() else { return };
                l.armed = None;
                if let Some(s) = l.items.get_mut(i) {
                    let on = !s.r.starred;
                    match replays::set_star(&s.path, on) {
                        Ok(()) => s.r.starred = on,
                        Err(e) => {
                            let m = format!("Couldn't star it: {e}");
                            self.toast(m, OPP, now);
                        }
                    }
                }
            }
            Btn::RDel(i) => {
                let Some(l) = self.rlist.as_mut() else { return };
                if l.armed != Some(i) {
                    l.armed = Some(i);
                    return;
                }
                l.armed = None;
                if let Some(s) = l.items.get(i) {
                    match replays::delete(&s.path) {
                        Ok(()) => {
                            l.items.remove(i);
                        }
                        Err(e) => {
                            let m = format!("Couldn't delete it: {e}");
                            self.toast(m, OPP, now);
                        }
                    }
                }
            }
            Btn::RStep(d) => {
                if let Some(v) = self.viewer.as_mut() {
                    v.playing = None;
                    v.step(d as i32);
                }
            }
            Btn::RTurn(d) => {
                if let Some(v) = self.viewer.as_mut() {
                    v.playing = None;
                    v.turn(d as i32);
                }
            }
            Btn::RHome => {
                if let Some(v) = self.viewer.as_mut() {
                    v.playing = None;
                    v.at = 0;
                }
            }
            Btn::REnd => {
                if let Some(v) = self.viewer.as_mut() {
                    v.playing = None;
                    v.at = v.last();
                }
            }
            Btn::RJump(k) => {
                if let Some(v) = self.viewer.as_mut() {
                    v.playing = None;
                    if let Some(t) = v.turns.get(k) {
                        v.at = t.2;
                    }
                }
            }
            Btn::RPlay => {
                if let Some(v) = self.viewer.as_mut() {
                    if v.playing.is_some() {
                        v.playing = None;
                    } else {
                        if v.at == v.last() {
                            v.at = 0;
                        }
                        v.playing = Some(now);
                    }
                }
            }
            Btn::RReveal => {
                if let Some(v) = self.viewer.as_mut() {
                    v.reveal = !v.reveal;
                }
            }
            Btn::Log | Btn::Help | Btn::Pile(..) => {
                self.overlay = if self.overlay == Some(b) { None } else { Some(b) };
                self.log_scroll = 0.0;
            }
            Btn::CloseOverlay => self.overlay = None,
            Btn::Menu | Btn::ToMenu => {
                self.screen = Screen::Menu;
                self.viewer = None;
                self.overlay = None;
                if self.mp.is_none() {
                    self.seat = 0;
                }
            }
            _ => {}
        }
    }

    /// The sidebar while watching: the card under the mouse, the step, the controls, the turns and the log so far.
    pub(super) fn draw_replay_side(&self, p: &Painter, side: Rect, g: &Game, now: f64, fr: &mut Frame) {
        let (you, foe) = self.seats();
        let Some(v) = &self.viewer else { return };
        let hov = |h: Hit| self.cur_hover == Some(h);
        p.rect_filled(side, 0.0, Color32::from_rgb(12, 13, 15));
        p.line_segment([side.left_top(), side.left_bottom()], Stroke::new(1.0, GOLD_DK));
        let pad = 16.0;
        let w = side.width() - pad * 2.0;
        let x = side.left() + pad;
        let mom = self.viewer_has_momentum();
        // a short window: the graph gives up some height, the keys' reminder goes
        let short = mom && side.height() < 830.0;
        // inspector
        let cr = Rect::from_min_size(
            side.min + vec2(pad, pad),
            vec2(w, (side.height() * if mom { 0.34 } else { 0.44 }).clamp(if mom { 220.0 } else { 240.0 }, 420.0)),
        );
        let used = match self.inspect_target(g) {
            Some((id, uid)) => {
                let lv = uid.and_then(|u| live_of(g, u));
                card_reader(p, cr, id, lv.as_ref())
            }
            None => {
                let er = Rect::from_min_size(cr.min, vec2(w, 110.0));
                p.rect_stroke(er, 6.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
                p.text(er.center(), Align2::CENTER_CENTER, "Hover a card", body(14.0), DIM);
                110.0
            }
        };
        let mut y = cr.top() + used + 12.0;
        // where we are
        label(p, pos2(x, y + 8.0), Align2::LEFT_CENTER, "Replay", 10.0, GOLD2);
        text_rot(
            p,
            pos2(x + w, y + 8.0),
            Align2::RIGHT_CENTER,
            &format!("move {} of {}", v.at, v.last()),
            body(12.0),
            DIM,
            0.0,
        );
        y += 22.0;
        let (pos_txt, pos_col) = if let Some(w) = g.winner.filter(|_| g.players.len() > 2) {
            (
                if g.same_team(w, you) { "You won".to_string() } else { format!("{} won", g.players[w].name) },
                if g.same_team(w, you) { OK } else { OPP },
            )
        } else if g.players.len() > 2 && g.phase != Phase::Mulligan {
            (
                if g.active == you {
                    format!("Your turn {}", g.players[you].turns)
                } else {
                    format!("{}'s turn {}", g.players[g.active].name, g.players[g.active].turns)
                },
                super::table_ui::seat_col(g, you, g.active),
            )
        } else if g.winner.is_some() {
            (
                if g.winner == Some(you) {
                    format!("You won {}–{}", g.players[you].points, g.players[foe].points)
                } else {
                    format!("Opponent won {}–{}", g.players[foe].points, g.players[you].points)
                },
                if g.winner == Some(you) { OK } else { OPP },
            )
        } else if g.phase == Phase::Mulligan {
            ("Mulligan".into(), GOLD2)
        } else {
            (
                format!("{} turn {}", if g.active == you { "Your" } else { "Opponent's" }, g.players[g.active].turns),
                if g.active == you { ME } else { OPP },
            )
        };
        text_rot(p, pos2(x, y + 9.0), Align2::LEFT_CENTER, &pos_txt, bold(16.0), pos_col, 0.0);
        y += 26.0;
        // this step
        let (sp, stxt) = v.describe().unwrap_or((you, "The opening hands. Step forward to watch the game.".into()));
        let gal = p.layout(clean(&stxt), body(13.5), TXT, w - 22.0);
        // its grade and what was better
        let better = self.step_verdict().and_then(|j| self.step_better(&j));
        let bgal = better.map(|t| p.layout(clean(&t), body(13.0), DIM, w - 22.0));
        let gh = gal.size().y;
        let vh = if mom { 26.0 } else { 0.0 };
        let bh = gh + 16.0 + vh + bgal.as_ref().map_or(0.0, |b| b.size().y + 3.0);
        let br = Rect::from_min_size(pos2(x, y), vec2(w, bh));
        p.rect_filled(br, 2.0, Color32::from_rgb(21, 23, 26));
        p.rect_filled(
            Rect::from_min_size(br.min, vec2(3.0, bh)),
            0.0,
            if v.at == 0 {
                GOLD_DK
            } else if sp == you {
                ME
            } else {
                OPP
            },
        );
        p.galley(br.min + vec2(14.0, 8.0), gal, TXT);
        if mom {
            self.draw_verdict(p, br.min + vec2(14.0, 13.0 + gh), w - 130.0, 14.0, fr);
            let nb = Rect::from_min_size(pos2(br.right() - 116.0, br.top() + 11.0 + gh), vec2(110.0, 24.0));
            self.draw_next_key(p, nb, fr);
        }
        if let Some(b) = bgal {
            p.galley(br.min + vec2(14.0, 11.0 + gh + vh), b, DIM);
        }
        y += bh + 10.0;
        if let Some(e) = &v.err {
            if v.at == v.last() {
                let h = text_wrap(
                    p,
                    pos2(x, y),
                    w,
                    &format!("{e}. Later moves can't be shown."),
                    body(12.5),
                    WARN,
                    0.0,
                    side.center(),
                );
                y += h + 8.0;
            }
        }
        // momentum: your win chance over the game (drag it to scrub), and here
        if mom {
            label(p, pos2(x, y + 8.0), Align2::LEFT_CENTER, "Momentum", 10.0, GOLD2);
            let rb = Rect::from_min_size(pos2(x + w - 74.0, y - 4.0), vec2(74.0, 24.0));
            button_look(p, rb, "Recap", ghost(), TXT, hov(Hit::Btn(Btn::Recap)), true, 0.0);
            fr.hits.push((rb, Hit::Btn(Btn::Recap), false));
            let gr = Rect::from_min_size(pos2(x, y + 24.0), vec2(w, if short { 50.0 } else { 72.0 }));
            fr.tip(gr, "Your win chance at each point, both hands known. Drag to scrub.");
            if let Some(v) = self.draw_replay_momentum(p, gr, fr) {
                let t = format!("{:.0}% to win", v * 100.0);
                let c = if v >= 0.5 { ME } else { OPP };
                text_rot(p, pos2(rb.left() - 10.0, y + 8.0), Align2::RIGHT_CENTER, &t, bold(13.0), c, 0.0);
            }
            y += if short { 82.0 } else { 106.0 };
        }
        // controls
        let bw = (w - 8.0) / 2.0;
        let btn = |fr: &mut Frame, r: Rect, lab: &str, b: Btn, on: bool, enabled: bool| {
            button_look(
                p,
                r,
                lab,
                if on { selected() } else { slate() },
                if enabled { TXT } else { DIM },
                hov(Hit::Btn(b)),
                enabled,
                0.0,
            );
            if enabled {
                fr.hits.push((r, Hit::Btn(b), false));
            }
        };
        let row = |y: f32, j: f32| Rect::from_min_size(pos2(x + j * (bw + 8.0), y), vec2(bw, 32.0));
        btn(fr, row(y, 0.0), "←  Back", Btn::RStep(-1), false, v.at > 0);
        btn(fr, row(y, 1.0), "Next  →", Btn::RStep(1), false, v.at < v.last());
        y += 38.0;
        btn(fr, row(y, 0.0), "←  Turn", Btn::RTurn(-1), false, v.at > 0);
        btn(fr, row(y, 1.0), "Turn  →", Btn::RTurn(1), false, v.at < v.last());
        y += 38.0;
        btn(fr, row(y, 0.0), if v.playing.is_some() { "Pause" } else { "Play" }, Btn::RPlay, v.playing.is_some(), true);
        btn(
            fr,
            row(y, 1.0),
            &format!("{}Opponent's hand", if v.reveal { "✓ " } else { "" }),
            Btn::RReveal,
            v.reveal,
            true,
        );
        y += 36.0;
        if !short {
            text_rot(
                p,
                pos2(x + w / 2.0, y + 6.0),
                Align2::CENTER_CENTER,
                "← → move  ·  ↑ ↓ turn  ·  Space play  ·  M key move",
                body(11.0),
                alpha(DIM, 0.75),
                0.0,
            );
            y += 20.0;
        }
        // turns
        if !v.turns.is_empty() {
            label(p, pos2(x, y + 6.0), Align2::LEFT_CENTER, "Turns", 10.0, DIM);
            y += 16.0;
            let cw = 28.0;
            let ch = 22.0;
            let g4 = 4.0;
            let per = ((w + g4) / (cw + g4)).floor().max(1.0) as usize;
            let cur = v.turn_idx();
            for (k, t) in v.turns.iter().enumerate() {
                let r = Rect::from_min_size(
                    pos2(x + (k % per) as f32 * (cw + g4), y + (k / per) as f32 * (ch + g4)),
                    vec2(cw, ch),
                );
                let on = cur == Some(k);
                let col = if t.1 == you { ME } else { OPP };
                p.rect_filled(
                    r,
                    2.0,
                    if on {
                        alpha(col, 0.9)
                    } else if hov(Hit::Btn(Btn::RJump(k))) {
                        Color32::from_rgb(35, 37, 44)
                    } else {
                        Color32::from_rgb(21, 23, 26)
                    },
                );
                p.rect_stroke(
                    r,
                    2.0,
                    Stroke::new(1.0, alpha(col, if on { 1.0 } else { 0.55 })),
                    egui::StrokeKind::Inside,
                );
                p.text(r.center(), Align2::CENTER_CENTER, t.0.to_string(), bold(11.5), if on { BG0 } else { col });
                fr.hits.push((r, Hit::Btn(Btn::RJump(k)), false));
            }
            y += v.turns.len().div_ceil(per) as f32 * (ch + g4) + 6.0;
        }
        // the log up to here: this step's lines are lit
        let bottom = side.bottom() - 66.0;
        if bottom - y > 60.0 {
            label(p, pos2(x, y + 6.0), Align2::LEFT_CENTER, "Log", 10.0, DIM);
            let clip = Rect::from_min_max(pos2(x, y + 16.0), pos2(x + w, bottom));
            self.log_rows(p, clip, &g.log, 0.0, (v.at > 0).then(|| v.before().log_n), 12.5, 30.0, fr, false);
        }
        let outs: &[(&str, Btn)] = if self.replay_from_game {
            &[("Log", Btn::Log), ("Back to the Game", Btn::RBack)]
        } else {
            &[("Log", Btn::Log), ("Replays", Btn::RBack), ("Menu", Btn::Menu)]
        };
        let n = outs.len() as f32;
        let bw3 = (w - 8.0 * (n - 1.0)) / n;
        for (j, (lab, b)) in outs.iter().enumerate() {
            let r = Rect::from_min_size(pos2(x + j as f32 * (bw3 + 8.0), side.bottom() - 52.0), vec2(bw3, 34.0));
            button_look(p, r, lab, slate(), TXT, hov(Hit::Btn(*b)), true, 0.0);
            fr.hits.push((r, Hit::Btn(*b), false));
        }
        let _ = now;
    }

    /// Log lines in `clip`, newest at the bottom, `scroll` pixels back from the end. Lines about a
    /// card get its thumbnail; hovering a line shows the card. Lines from `lit` on are highlighted.
    pub(super) fn log_rows(
        &self,
        p: &Painter,
        clip: Rect,
        log: &[LogEntry],
        scroll: f32,
        lit: Option<u64>,
        size: f32,
        th: f32,
        fr: &mut Frame,
        modal: bool,
    ) {
        let (you, _) = self.seats();
        let pc = p.with_clip_rect(clip.intersect(p.clip_rect()));
        let tw = th * 0.72;
        let mut y = clip.bottom() + scroll;
        for l in log.iter().rev() {
            if y < clip.top() {
                break;
            }
            let turn_line = l.text.starts_with('—');
            let col = if turn_line {
                GOLD2
            } else {
                match l.pi {
                    Some(q) if q == you => Color32::from_rgb(153, 246, 228),
                    Some(_) => Color32::from_rgb(254, 202, 202),
                    None => DIM,
                }
            };
            let card = if turn_line { None } else { self.card_in(&l.text) };
            let tx = clip.left() + tw + 8.0;
            let gal = pc.layout(clean(&l.text), body(size), col, clip.right() - tx - 4.0);
            let h = if turn_line { gal.size().y + 4.0 } else { gal.size().y.max(th) };
            y -= h + 5.0;
            let row = Rect::from_min_size(pos2(clip.left(), y), vec2(clip.width(), h + 2.0));
            if row.bottom() < clip.top() || row.top() > clip.bottom() + 1.0 {
                continue;
            }
            let peek = card.map(Hit::Peek);
            let hot = peek.is_some() && self.cur_hover == peek;
            if lit.is_some_and(|n| l.n >= n) {
                pc.rect_filled(row.expand2(vec2(2.0, 1.0)), 2.0, alpha(WARN, 0.12));
            } else if hot {
                pc.rect_filled(row.expand2(vec2(2.0, 1.0)), 2.0, Color32::from_rgb(29, 31, 36));
            }
            if turn_line {
                pc.galley(pos2(clip.left(), y + 2.0), gal, col);
                continue;
            }
            if let Some(c) = card {
                thumb(&pc, Rect::from_min_size(pos2(clip.left(), y + (h - th) / 2.0), vec2(tw, th)), c, hot);
            }
            pc.galley(pos2(tx, y + (h - gal.size().y) / 2.0), gal, col);
            if let Some(hp) = peek {
                let vis = row.intersect(clip);
                if vis.height() > 2.0 {
                    fr.hits.push((vis, hp, modal));
                }
            }
        }
    }

    /// The card behind a hit on the board, for the inspector. `reveal` also shows the AI's hidden cards.
    pub(super) fn hit_card(&self, g: &Game, h: Hit, reveal: bool) -> Option<Cid> {
        let (you, _) = self.seats();
        match h {
            Hit::Unit(u) => g.unit(u).map(|x| x.id),
            Hit::Gear(u) => g.gear(u).map(|x| x.id),
            Hit::Hand(u) => g.card_in_hand(you, u).map(|c| c.id),
            Hit::Bf(i) => g.bfs.get(i).map(|b| b.id),
            Hit::Legend(pi) => Some(g.players[pi].legend.id),
            Hit::Fd(i) => {
                g.bfs.get(i).and_then(|b| b.facedown.as_ref()).filter(|f| f.owner == you || reveal).map(|f| f.card.id)
            }
            Hit::Chain(j) => {
                g.chain
                    .get(j)
                    .and_then(|it| if let ChainKind::Spell { card, .. } = &it.kind { Some(card.id) } else { None })
            }
            Hit::Peek(c) => Some(c),
            _ => None,
        }
    }
}

/// A five-pointed star, filled or outlined.
fn star(p: &Painter, c: Pos2, r: f32, col: Color32, filled: bool) {
    let pts: Vec<Pos2> = (0..10)
        .map(|i| {
            let a = std::f32::consts::PI * i as f32 / 5.0 - std::f32::consts::FRAC_PI_2;
            let rr = if i % 2 == 0 { r } else { r * 0.45 };
            c + vec2(a.cos(), a.sin()) * rr
        })
        .collect();
    if filled {
        // fan from the centre: the outline isn't convex
        for i in 0..10 {
            p.add(egui::Shape::convex_polygon(vec![c, pts[i], pts[(i + 1) % 10]], col, Stroke::NONE));
        }
    } else {
        p.add(egui::Shape::closed_line(pts, Stroke::new(1.5, col)));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates_read_right() {
        assert_eq!(super::date(0), "Jan 1, 1970");
        assert_eq!(super::date(1_764_000_000), "Nov 24, 2025");
        assert_eq!(super::date(1_709_164_800), "Feb 29, 2024");
        assert_eq!(super::ago(100, 100 + 7200), "2 h ago");
    }
}
