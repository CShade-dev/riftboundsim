//! Free-for-all and 2v2 tables: the setup screen (mode, a deck and an AI level per seat), starting the
//! game, and the AI seats' moves while it runs. Seats are in turn order and seat 0 is you (online,
//! each friend sits where the host put them). 2v2 seats alternate teams: you and seat 3 against
//! seats 2 and 4.

use super::decks_ui::{chip, clip_text, dots, status};
use super::*;
use rb_engine::catalog::catalog;
use rb_engine::decks::Deck;
use rb_engine::game::Mode;
use rb_engine::replay::Replay;

/// Who sits in a seat.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Who {
    You,
    Ai,
    Friend { name: String, ready: bool, connected: bool },
}

#[derive(Clone, Debug)]
pub(super) struct Seat {
    pub who: Who,
    /// the library deck (you and the AI seats)
    pub lib: usize,
    /// a friend's registered deck (online)
    pub deck: Option<Deck>,
    pub level: ai::Level,
}

pub(super) struct Table {
    pub mode: Mode,
    pub seats: Vec<Seat>,
    /// 0: random, 1: you go first
    pub first: u8,
    /// the game on screen is this table's
    pub playing: bool,
    pub concede_armed: bool,
    /// the AI's move being worked out: (seat, game position key, answer)
    pub thinking: Option<(usize, u64, std::sync::mpsc::Receiver<Action>)>,
    /// online: the connection and lobby (None for a table against the AI only)
    pub net: Option<super::party_ui::Net>,
}

/// Seat colours: you, then the others by seat; a 2v2 teammate is green.
pub(super) const SEAT_COLS: [Color32; 4] = [ME, OPP, Color32::from_rgb(184, 150, 255), Color32::from_rgb(255, 196, 92)];
pub(super) const ALLY: Color32 = Color32::from_rgb(120, 222, 140);

/// The colour for seat `pi` as seen from `you`.
pub(super) fn seat_col(g: &Game, you: usize, pi: usize) -> Color32 {
    if pi == you {
        ME
    } else if g.mode == Mode::Duo && g.same_team(pi, you) {
        ALLY
    } else {
        SEAT_COLS[(pi + 4 - you) % 4]
    }
}

/// A short name for an AI seat: its legend's champion ("Jinx"), numbered if two share it.
pub(super) fn ai_name(legend: Option<Cid>, taken: &[String]) -> String {
    let base =
        legend.map(|l| def(l).name.split(',').next().unwrap_or("AI").trim().to_string()).unwrap_or_else(|| "AI".into());
    if !taken.contains(&base) {
        return base;
    }
    (2..).map(|k| format!("{base} {k}")).find(|n| !taken.contains(n)).unwrap()
}

impl Table {
    pub fn new(mode: Mode, library: &[LibDeck], yours: usize, seed: u64) -> Table {
        let mut t =
            Table { mode, seats: vec![], first: 0, playing: false, concede_armed: false, thinking: None, net: None };
        t.set_mode(mode, library, yours, seed);
        t
    }
    /// Change the mode: seats are added or dropped; new AI seats get random decks.
    pub fn set_mode(&mut self, mode: Mode, library: &[LibDeck], yours: usize, seed: u64) {
        self.mode = mode;
        if self.seats.is_empty() {
            self.seats.push(Seat { who: Who::You, lib: yours, deck: None, level: ai::Level::Normal });
        }
        let level = self.seats.get(1).map_or(ai::Level::Normal, |s| s.level);
        while self.seats.len() < mode.players() {
            self.seats.push(Seat { who: Who::Ai, lib: 0, deck: None, level });
        }
        self.seats.truncate(mode.players());
        self.reroll(library, seed, false);
    }
    /// Random meta or top decks for the AI seats (all of them, or only the ones that break the table's rules).
    pub fn reroll(&mut self, library: &[LibDeck], seed: u64, all: bool) {
        let pool: Vec<usize> = (0..library.len())
            .filter(|&i| (library[i].meta.is_some() || library[i].top.is_some()) && library[i].playable.is_ok())
            .collect();
        if pool.is_empty() {
            return;
        }
        let mut r = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let mut next = |n: usize| {
            r ^= r << 13;
            r ^= r >> 7;
            r ^= r << 17;
            (r % n as u64) as usize
        };
        for i in 0..self.seats.len() {
            if self.seats[i].who != Who::Ai {
                continue;
            }
            if !all
                && library
                    .get(self.seats[i].lib)
                    .is_some_and(|d| d.playable.is_ok() && (d.meta.is_some() || d.top.is_some()))
                && self.issues(library).iter().all(|x| x.0 != i)
            {
                continue;
            }
            for _ in 0..40 {
                self.seats[i].lib = pool[next(pool.len())];
                // a different legend from everyone else, and legal at this table
                let taken = (0..self.seats.len())
                    .filter(|&j| j != i)
                    .any(|j| self.deck(j, library).and_then(|d| d.legend) == library[self.seats[i].lib].deck.legend);
                if !taken && self.issues(library).iter().all(|x| x.0 != i) {
                    break;
                }
            }
        }
    }
    /// The deck at a seat.
    pub fn deck<'a>(&'a self, i: usize, library: &'a [LibDeck]) -> Option<&'a Deck> {
        let s = self.seats.get(i)?;
        match &s.who {
            Who::Friend { .. } => s.deck.as_ref(),
            _ => library.get(s.lib).map(|d| &d.deck),
        }
    }
    /// Names in seat order: "You", friends by name, AIs by champion.
    pub fn names(&self, library: &[LibDeck], you: usize) -> Vec<String> {
        let mut v: Vec<String> = vec![];
        for (i, s) in self.seats.iter().enumerate() {
            let n = match &s.who {
                _ if i == you => "You".to_string(),
                Who::Friend { name, .. } => name.clone(),
                Who::You => "Host".to_string(),
                Who::Ai => ai_name(self.deck(i, library).and_then(|d| d.legend).and_then(|l| catalog().cid(l)), &v),
            };
            v.push(n);
        }
        v
    }
    /// What stops this table from starting: (seat, why).
    pub fn issues(&self, library: &[LibDeck]) -> Vec<(usize, String)> {
        let mut v = vec![];
        let mut lists = vec![];
        for i in 0..self.seats.len() {
            match self.deck(i, library).map(|d| d.playable()) {
                Some(Ok(l)) => lists.push(l),
                Some(Err(e)) => v.push((i, e)),
                None => v.push((i, "No deck yet".into())),
            }
        }
        if v.is_empty() {
            v.extend(self.mode.seat_issues(&lists));
        }
        v
    }
    pub fn lists(&self, library: &[LibDeck]) -> Result<Vec<DeckList>, String> {
        (0..self.seats.len())
            .map(|i| self.deck(i, library).ok_or_else(|| "No deck".to_string()).and_then(|d| d.playable()))
            .collect()
    }
}

impl App {
    pub(super) fn open_table(&mut self, now: f64) {
        let seed = (now * 1000.0) as u64 ^ crate::replays::now_secs();
        if self.table.is_none() {
            self.table = Some(Table::new(Mode::Ffa4, &self.library, self.slots[0], seed));
        }
        if let Some(t) = self.table.as_mut() {
            t.playing = false;
            if t.net.is_none() {
                t.seats[0].lib = self.slots[0];
            }
        }
        self.screen = Screen::Table;
    }
    /// The game on screen is a free-for-all or 2v2 table's.
    pub(super) fn table_game(&self) -> bool {
        self.table.as_ref().is_some_and(|t| t.playing) && self.mtch.is_none() && self.goldfish.is_none()
    }

    pub(super) fn on_table_btn(&mut self, b: Btn, now: f64) {
        let seed = (now * 1000.0) as u64 ^ crate::replays::now_secs();
        if let Some(r) = self.on_party_btn(b, now) {
            return r;
        }
        let you = self.table_you();
        let slot0 = self.slots[0];
        let lib = &self.library;
        let Some(t) = self.table.as_mut() else { return };
        let host_only = t.net.as_ref().is_some_and(|n| !n.hosting());
        match b {
            Btn::TblBack => {
                if t.net.is_some() {
                    return self.on_party_btn_leave(now);
                }
                self.screen = Screen::Menu;
            }
            Btn::TblMode(k) if !host_only => {
                let m = Mode::MULTI[(k as usize).min(2)];
                let yours = t.seats[0].lib;
                t.set_mode(m, lib, yours, seed);
                self.party_sync();
            }
            Btn::TblFirst(k) if !host_only => {
                t.first = k.min(1);
                self.party_sync();
            }
            Btn::TblLevel(s, l) if !host_only => {
                if let Some(x) = t.seats.get_mut(s as usize) {
                    if x.who == Who::Ai {
                        x.level = ai::Level::ALL[(l as usize).min(2)];
                    }
                }
                self.party_sync();
            }
            Btn::TblReroll if !host_only => {
                t.reroll(lib, seed, true);
                self.party_sync();
            }
            Btn::TblDeck(s) => {
                // you pick your own deck; the host picks the AI seats'
                let s = s as usize;
                let mine = you == s;
                let ok = mine || (!host_only && t.seats.get(s).is_some_and(|x| x.who == Who::Ai));
                if ok {
                    let cur = if mine && t.net.as_ref().is_some_and(|n| !n.hosting()) { slot0 } else { t.seats[s].lib };
                    self.deck_for = Some(10 + s);
                    self.deck_sel = cur.min(self.library.len().saturating_sub(1));
                    self.grid_scroll = 0.0;
                    self.screen = Screen::Decks;
                }
            }
            Btn::TblStart => {
                if t.net.as_ref().is_some_and(|n| !n.hosting()) {
                    return;
                }
                if !t.issues(lib).is_empty() {
                    return;
                }
                if t.net.as_ref().is_some_and(|n| !n.all_ready(t)) {
                    return;
                }
                if t.net.is_some() {
                    return self.party_start(now);
                }
                self.launch_table(now, seed);
            }
            _ => {}
        }
    }
    /// A deck chosen in the library for seat `s` (`deck_for` 10+).
    pub(super) fn table_use(&mut self, s: usize, lib: usize, now: f64) {
        let name = self.library.get(lib).map(|d| d.name.clone()).unwrap_or_default();
        let you = self.table_you();
        if let Some(t) = self.table.as_mut() {
            if let Some(x) = t.seats.get_mut(s) {
                if s == you {
                    if t.net.as_ref().is_some_and(|n| !n.hosting()) {
                        self.slots[0] = lib;
                    } else {
                        x.lib = lib;
                        self.slots[0] = lib;
                    }
                } else {
                    x.lib = lib;
                }
            }
        }
        self.toast(
            format!(
                "{name} is now {}.",
                if s == you { "your deck".to_string() } else { format!("seat {}'s deck", s + 1) }
            ),
            ME,
            now,
        );
        self.party_sync();
        self.screen = Screen::Table;
        self.deck_for = None;
    }
    /// Your seat at the table (0 unless you joined a friend's).
    pub(super) fn table_you(&self) -> usize {
        self.table.as_ref().and_then(|t| t.net.as_ref()).map_or(0, |n| n.you)
    }

    /// Start a table game against the AI.
    pub(super) fn launch_table(&mut self, now: f64, seed: u64) {
        let Some(t) = self.table.as_ref() else { return };
        let lists = match t.lists(&self.library) {
            Ok(l) => l,
            Err(e) => {
                self.toast(e, OPP, now);
                return;
            }
        };
        let names = t.names(&self.library, 0);
        let first = if t.first == 1 { Some(0) } else { None };
        let mode = t.mode;
        let levels: Vec<String> =
            t.seats.iter().filter(|s| s.who == Who::Ai).map(|s| s.level.name().to_string()).collect();
        let printings: Vec<Vec<(String, String)>> = (0..t.seats.len())
            .map(|i| {
                t.deck(i, &self.library)
                    .map(|d| d.codes.iter().map(|(&c, p)| (catalog().get(c).key.clone(), p.clone())).collect())
                    .unwrap_or_default()
            })
            .collect();
        let arts: Vec<(Cid, String)> = (0..t.seats.len())
            .flat_map(|i| {
                t.deck(i, &self.library)
                    .map(|d| {
                        d.codes
                            .iter()
                            .filter_map(|(&c, p)| catalog().cid(c).map(|id| (id, p.clone())))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            })
            .collect();
        let nr: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
        let mut g = Game::with_mode(lists.clone(), &nr, seed, first, mode);
        g.rec.start();
        let mut rep = Replay::with_mode(&lists, &nr, seed, first, crate::replays::now_secs(), mode);
        levels.iter().for_each(|_| {});
        let mut lv = levels.clone();
        lv.sort();
        lv.dedup();
        rep.label = format!("{} · {}", mode.name(), lv.join("/"));
        rep.printings = printings;
        crate::art::set_printings(arts);
        if let (Some(old), true) = (self.g.take(), self.live.is_some()) {
            self.save_live(&old, now);
        }
        self.seat = 0;
        self.mtch = None;
        self.goldfish = None;
        self.mp = None;
        self.begin_table_game(g, rep, now);
    }
    /// Put a fresh table game on screen (against the AI, or from the host online).
    pub(super) fn begin_table_game(&mut self, g: Game, rep: Replay, now: f64) {
        let you = self.table_you();
        self.last_log_n = g.log_n;
        self.last_fx = g.fx_n;
        self.toasts.clear();
        self.floats.clear();
        self.ghosts.clear();
        self.pops.clear();
        self.sel = Sel::None;
        self.pick.clear();
        self.prompt_key = None;
        self.score_pulse = vec![0.0; g.players.len()];
        let first = g.first;
        let msg = if first == you {
            "You go first (and skip your first draw).".to_string()
        } else {
            format!("{} goes first.", g.players[first].name)
        };
        self.toast(format!("{} · {msg}", g.mode.long()), GOLD2, now);
        if g.mode == Mode::Duo {
            if let Some(a) = g.ally(you) {
                self.toast(
                    format!(
                        "Your teammate is {}. You share points: first team to {} wins.",
                        g.players[a].name,
                        g.victory()
                    ),
                    ALLY,
                    now,
                );
            }
        }
        self.set_names(&g);
        self.live = Some(rep);
        self.g = Some(g);
        self.thinking = None;
        self.screen = Screen::Game;
        self.last_change = now;
        self.overlay = None;
        if let Some(t) = self.table.as_mut() {
            t.playing = true;
            t.concede_armed = false;
            t.thinking = None;
        }
    }

    /// The AI seats' moves (and auto-passing for you), like `tick` for 1v1.
    pub(super) fn table_tick(&mut self, g: &mut Game, now: f64) {
        let you = self.table_you();
        let since = now - self.last_change;
        // online, only the host runs the AI seats
        let host = self.table.as_ref().is_none_or(|t| t.net.as_ref().is_none_or(|n| n.hosting()));
        let ai_seat = |t: &Table, p: usize| t.seats.get(p).is_some_and(|s| s.who == Who::Ai);
        let Some(t) = self.table.as_ref() else { return };
        let pols: Vec<ai::Policy> =
            (0..4).map(|i| ai::Policy::new(t.seats.get(i).map_or(ai::Level::Normal, |s| s.level))).collect();
        if host {
            if let Some(req) = g.pending_req().cloned() {
                if ai_seat(t, req.player()) && since > 0.45 {
                    let before = g.rec.inputs().len();
                    ai::ai_step_with(g, [&pols[0], &pols[1], &pols[2], &pols[3]]);
                    let new: Vec<rb_engine::replay::Input> = g.rec.inputs()[before..].to_vec();
                    self.party_broadcast(g, &new);
                    self.changed(g, now);
                }
                return;
            }
            if g.phase == Phase::Mulligan {
                if let Some(p) = (0..g.players.len()).find(|&p| !g.mull[p] && !g.out[p] && ai_seat(t, p)) {
                    let a = ai::ai_act_with(g, p, &pols[p]);
                    if g.dispatch(p, a.clone()).is_ok() {
                        self.party_broadcast(g, &[rb_engine::replay::Input::Act { p, a }]);
                    }
                    self.changed(g, now);
                }
                return;
            }
            if let Some(p) = g.priority.filter(|&p| ai_seat(t, p) && !g.out[p]) {
                let delay = if !g.chain.is_empty() {
                    0.55
                } else if g.showdown.is_some() {
                    0.6
                } else {
                    0.8
                };
                if since <= delay {
                    return;
                }
                let key = g.log_n ^ ((p as u64) << 56);
                let job = self.table.as_mut().and_then(|t| t.thinking.take());
                match job {
                    None => {
                        let (tx, rx) = std::sync::mpsc::channel();
                        let (gc, pol) = (g.clone(), pols[p]);
                        std::thread::spawn(move || {
                            let _ = tx.send(ai::ai_act_with(&gc, p, &pol));
                        });
                        if let Some(t) = self.table.as_mut() {
                            t.thinking = Some((p, key, rx));
                        }
                    }
                    Some((sp, k, rx)) => {
                        if k != key || sp != p {
                            return;
                        }
                        let Ok(a) = rx.try_recv() else {
                            if let Some(t) = self.table.as_mut() {
                                t.thinking = Some((sp, k, rx));
                            }
                            return;
                        };
                        let a = if g.dispatch(p, a.clone()).is_ok() {
                            a
                        } else {
                            let fb = if !g.chain.is_empty() || g.showdown.is_some() {
                                Action::Pass
                            } else {
                                Action::EndTurn
                            };
                            let _ = g.dispatch(p, fb.clone());
                            fb
                        };
                        self.party_broadcast(g, &[rb_engine::replay::Input::Act { p, a }]);
                        self.changed(g, now);
                    }
                }
                return;
            }
        }
        // your priority in a chain or showdown with nothing you'd want to do: pass for you
        if g.priority == Some(you)
            && (!g.chain.is_empty() || g.showdown.is_some())
            && !self.should_stop(g)
            && g.pending.is_none()
        {
            let top_other = g.chain.last().is_some_and(|t| t.pi != you);
            if since > if top_other { 0.9 } else { 0.3 } {
                self.table_act(g, Action::Pass, now);
            }
        }
    }
    /// Your move at a table: applied here, or sent to the host online.
    pub(super) fn table_act(&mut self, g: &mut Game, a: Action, now: f64) {
        let you = self.table_you();
        let inp = rb_engine::replay::Input::Act { p: you, a };
        if self.party_propose(g, &inp, now) {
            return;
        }
        match Replay::apply(g, &inp) {
            Ok(()) => {
                self.party_broadcast(g, &[inp]);
            }
            Err(e) => {
                self.sound.play(crate::sound::Sfx::Error);
                self.toast(e, OPP, now);
            }
        }
        self.changed(g, now);
    }

    /// Debug scenes for screenshots: `table` / `table_duo` (the setup screen), `table_ffa3`, `table_ffa4`,
    /// `table_2v2` (a game RB_AT AI moves in, default 120, everyone played by the AI until then).
    pub(super) fn scene_table(&mut self, which: &str) {
        let mode = if which.contains("duo") || which.contains("2v2") {
            Mode::Duo
        } else if which.contains("ffa3") {
            Mode::Ffa3
        } else {
            Mode::Ffa4
        };
        self.table = Some(Table::new(mode, &self.library, self.slots[0], 7));
        self.screen = Screen::Table;
        if which == "table" || which == "table_duo" {
            return;
        }
        if let Some(t) = self.table.as_mut() {
            for s in t.seats.iter_mut().skip(1) {
                s.level = ai::Level::Normal;
            }
        }
        self.launch_table(0.0, 11);
        let at: usize = std::env::var("RB_AT").ok().and_then(|v| v.parse().ok()).unwrap_or(120);
        if let Some(mut g) = self.g.take() {
            let pol = ai::Policy::new(ai::Level::Normal);
            for _ in 0..at {
                if g.winner.is_some() {
                    break;
                }
                if !ai::ai_step_with(&mut g, [&pol]) {
                    break;
                }
            }
            // stop where it's your move, if that comes soon
            for _ in 0..400 {
                if g.winner.is_some()
                    || (g.priority == Some(0)
                        && g.pending.is_none()
                        && g.chain.is_empty()
                        && g.showdown.is_none()
                        && g.step == Step::Main
                        && g.active == 0)
                {
                    break;
                }
                if !ai::ai_step_with(&mut g, [&pol]) {
                    break;
                }
            }
            self.last_log_n = g.log_n;
            self.last_fx = g.fx_n;
            self.score_pulse = vec![-10.0; g.players.len()];
            self.g = Some(g);
        }
    }

    // ------------------------------------------------------------------ the setup screen
    pub(super) fn draw_table(&self, p: &Painter, full: Rect, now: f64, fr: &mut Frame) {
        let Some(t) = &self.table else { return };
        if self.form.phone() {
            return self.draw_table_phone(p, full, now, fr);
        }
        let hov = |h: Hit| self.cur_hover == Some(h);
        let you = self.table_you();
        let net = t.net.as_ref();
        let guest = net.is_some_and(|n| !n.hosting());
        // ---------------- header: on the Play section with the AI; a full-window lobby with friends
        use super::shell::MARGIN;
        let leaving = net.is_some_and(|n| n.leave_armed);
        let sub = match net {
            Some(n) if n.hosting() => "Hosting".to_string(),
            Some(n) => format!("At {}'s table", n.host_name()),
            None => "3–4 players at one table: the AI takes the empty seats".to_string(),
        };
        let bar = if net.is_none() {
            self.page_head(
                p,
                full.left() + MARGIN,
                full.right() - MARGIN,
                full.top(),
                Some(("Play", Btn::TblBack)),
                "Free-for-All & 2v2",
                &sub,
                fr,
            )
            .0
        } else {
            let bar = Rect::from_min_size(full.min, vec2(full.width(), 70.0));
            let back = Rect::from_min_size(bar.min + vec2(20.0, 17.0), vec2(96.0, 36.0));
            button_look(
                p,
                back,
                if leaving { "Leave?" } else { "Leave" },
                if leaving { red() } else { slate() },
                TXT,
                hov(Hit::Btn(Btn::TblBack)),
                true,
                0.0,
            );
            fr.hits.push((back, Hit::Btn(Btn::TblBack), false));
            let tr = text_rot(
                p,
                pos2(back.right() + 22.0, bar.center().y),
                Align2::LEFT_CENTER,
                "Free-for-All & 2v2",
                display(30.0),
                GOLD2,
                0.0,
            );
            text_rot(
                p,
                pos2(tr.right() + 18.0, bar.center().y + 2.0),
                Align2::LEFT_CENTER,
                &clip_text(p, &sub, body(13.0), full.right() - tr.right() - 60.0),
                body(13.0),
                DIM,
                0.0,
            );
            if net.is_some_and(|n| n.hosting()) {
                fr.tip(tr, "Friends join with your code; the AI takes the empty seats");
            }
            self.sound_widget(p, pos2(full.right() - 24.0, full.top() + 22.0), true, fr);
            bar
        };
        let body_r = Rect::from_min_max(
            pos2(full.left() + MARGIN, bar.bottom()),
            pos2(full.right() - MARGIN, full.bottom() - MARGIN),
        );
        let left_w = (body_r.width() * 0.27).clamp(300.0, 380.0);
        let left = Rect::from_min_size(body_r.min, vec2(left_w, body_r.height()));
        let main = Rect::from_min_max(pos2(left.right() + 16.0, body_r.top()), body_r.max);
        // ---------------- left: mode, who goes first, the rules
        panel(p, left, 14.0, LINE);
        let inner = left.shrink(16.0);
        label(p, pos2(inner.left(), inner.top() + 8.0), Align2::LEFT_CENTER, "Mode", 11.0, DIM);
        let mut y = inner.top() + 20.0;
        let k = (full.height() / 900.0).clamp(0.8, 1.0);
        for (i, m) in Mode::MULTI.iter().enumerate() {
            let r = Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), 62.0 * k));
            let b = Btn::TblMode(i as u8);
            let on = t.mode == *m;
            row_box(p, r, on, hov(Hit::Btn(b)) && !guest);
            let (title, line) = match m {
                Mode::Ffa3 => ("FFA · 3 players", "Skirmish · 8 points · one battlefield from each player"),
                Mode::Ffa4 => ("FFA · 4 players", "War · 8 points · the first player's battlefields sit out"),
                _ => ("2v2 · teams", "Magma Chamber · 11 points, shared by teammates"),
            };
            p.text(
                pos2(r.left() + 14.0, r.top() + 20.0 * k),
                Align2::LEFT_CENTER,
                title,
                bold(15.0),
                if on { GOLD2 } else { TXT },
            );
            p.text(
                pos2(r.left() + 14.0, r.top() + 42.0 * k),
                Align2::LEFT_CENTER,
                clip_text(p, line, body(12.0), r.width() - 24.0),
                body(12.0),
                DIM,
            );
            if !guest {
                fr.hits.push((r, Hit::Btn(b), false));
            }
            y = r.bottom() + 8.0;
        }
        y += 10.0;
        label(p, pos2(inner.left(), y + 8.0), Align2::LEFT_CENTER, "Who goes first", 11.0, DIM);
        y += 20.0;
        let fw = (inner.width() - 8.0) / 2.0;
        for (j, lab) in ["Random", "You"].iter().enumerate() {
            let r = Rect::from_min_size(pos2(inner.left() + j as f32 * (fw + 8.0), y), vec2(fw, 30.0));
            let b = Btn::TblFirst(j as u8);
            let txt = if j == 1 && net.is_some() { "Host" } else { lab };
            button_look(
                p,
                r,
                txt,
                if t.first == j as u8 { selected() } else { option() },
                TXT,
                hov(Hit::Btn(b)) && !guest,
                !guest || t.first == j as u8,
                0.0,
            );
            if !guest {
                fr.hits.push((r, Hit::Btn(b), false));
            }
        }
        y += 44.0;
        let rules = match t.mode {
            Mode::Ffa3 => "Each player puts one of their battlefields in, so three are in play. The first player skips their first draw; the last player channels an extra rune on their first turn. Combat is only ever between two players: a battlefield where two others are fighting is closed to the rest. To win by conquering, you need to score every battlefield that turn.",
            Mode::Ffa4 => "The first player's battlefields sit out; the other three put one in each. The first player skips their first draw; the last player channels an extra rune on their first turn. Combat is only ever between two players. To win by conquering, you need to score every battlefield that turn.",
            _ => "Seats alternate teams: you and seat 3 against seats 2 and 4. Teammates share points and each battlefield scores once per team per turn. You can't move onto a battlefield your teammate's units are on, or control their units. Teammates can't play the same legend or bring the same battlefield, and Master Yi, Wuju Bladesman is banned.",
        };
        // the mode's rules as hover help on the mode rows and a "Rules" line
        let rl = text_rot(p, pos2(inner.left(), y + 8.0), Align2::LEFT_CENTER, "Table rules", body(12.5), DIM, 0.0);
        let mut dx = rl.left();
        while dx < rl.right() {
            p.line_segment(
                [pos2(dx, rl.bottom() + 1.0), pos2((dx + 2.0).min(rl.right()), rl.bottom() + 1.0)],
                Stroke::new(1.0, DIM),
            );
            dx += 4.0;
        }
        fr.tip(rl, rules);
        // ---------------- main: the seats
        panel(p, main, 14.0, LINE);
        let mi = main.shrink(16.0);
        let issues = if guest { vec![] } else { t.issues(&self.library) };
        let names = t.names(&self.library, you);
        let foot_h = 70.0;
        let rows = t.seats.len() as f32;
        let rh = ((mi.height() - foot_h - 30.0) / rows - 10.0).clamp(84.0, 132.0);
        label(p, pos2(mi.left(), mi.top() + 8.0), Align2::LEFT_CENTER, "Seats in turn order", 11.0, DIM);
        let mut y = mi.top() + 24.0;
        for (i, s) in t.seats.iter().enumerate() {
            let r = Rect::from_min_size(pos2(mi.left(), y), vec2(mi.width(), rh));
            let col = if i == you {
                ME
            } else if t.mode == Mode::Duo && i % 2 == you % 2 {
                ALLY
            } else {
                SEAT_COLS[(i + 4 - you) % 4]
            };
            row_box(p, r, false, false);
            p.rect_filled(Rect::from_min_size(r.min, vec2(4.0, r.height())), 0.0, col);
            let d = if guest && i == you {
                self.library.get(self.slots[0]).map(|x| &x.deck)
            } else {
                t.deck(i, &self.library)
            };
            // the legend as a card
            let ch = rh - 16.0;
            let cw = ch / 1.4;
            let cr = Rect::from_min_size(pos2(r.left() + 16.0, r.top() + 8.0), vec2(cw, ch));
            match d.and_then(|d| d.legend).and_then(|l| catalog().cid(l)) {
                Some(l) => card_face(p, cr, l, CardLook::default()),
                None => {
                    p.rect_stroke(cr, 3.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
                }
            }
            let tx = cr.right() + 16.0;
            let role = match (&s.who, t.mode) {
                _ if i == you => "You".to_string(),
                (Who::Friend { connected: false, .. }, _) => "Friend · disconnected".into(),
                (Who::Friend { ready, .. }, _) => format!("Friend{}", if *ready { " · ready" } else { "" }),
                (Who::You, _) => "Host".into(),
                (Who::Ai, Mode::Duo) if i % 2 == you % 2 => "AI teammate".into(),
                (Who::Ai, _) => "AI".into(),
            };
            let team = if t.mode == Mode::Duo {
                format!(" · Team {}", if i % 2 == 0 { "A" } else { "B" })
            } else {
                String::new()
            };
            label(
                p,
                pos2(tx, r.top() + 16.0),
                Align2::LEFT_CENTER,
                &format!("Seat {} · {role}{team}", i + 1),
                10.5,
                col,
            );
            let nm = if i == you {
                d.map(|d| d.name.clone()).unwrap_or_default()
            } else {
                format!("{} · {}", names[i], d.map(|d| d.name.clone()).unwrap_or_else(|| "no deck yet".into()))
            };
            let right_w = if s.who == Who::Ai { 380.0 } else { 170.0 };
            let tw = r.right() - tx - right_w;
            text_rot(
                p,
                pos2(tx, r.top() + 38.0),
                Align2::LEFT_CENTER,
                &clip_text(p, &nm, bold(15.0), tw),
                bold(15.0),
                TXT,
                0.0,
            );
            if let Some(dk) = d {
                let ident = dk.identity();
                dots(p, pos2(tx + 6.0, r.top() + 60.0), &ident, 4.0);
                let lname =
                    dk.legend.and_then(|l| catalog().cid(l)).map(|l| def(l).name.to_string()).unwrap_or_default();
                text_rot(
                    p,
                    pos2(tx + 8.0 + ident.len().max(1) as f32 * 14.0, r.top() + 60.0),
                    Align2::LEFT_CENTER,
                    &clip_text(p, &lname, body(12.0), tw - 40.0),
                    body(12.0),
                    DIM,
                    0.0,
                );
            }
            let why: Vec<&String> = issues.iter().filter(|x| x.0 == i).map(|x| &x.1).collect();
            if let Some(w) = why.first().filter(|_| !guest) {
                text_rot(
                    p,
                    pos2(tx, r.top() + 82.0),
                    Align2::LEFT_CENTER,
                    &clip_text(p, w, body(12.0), tw),
                    body(12.0),
                    WARN,
                    0.0,
                );
            } else if !guest && !matches!(s.who, Who::Friend { .. }) {
                if let Some(ld) = self.library.get(s.lib) {
                    let (st, sc) = status(ld);
                    chip(p, pos2(tx, r.top() + 82.0), &st, sc);
                }
            }
            // the deck and level controls on the right
            let mut bx = r.right() - 14.0;
            let can_deck = i == you || (!guest && s.who == Who::Ai);
            let db = Rect::from_min_size(pos2(bx - 140.0, r.center().y - 17.0), vec2(140.0, 34.0));
            if can_deck {
                button_look(p, db, "CHANGE DECK", slate(), TXT, hov(Hit::Btn(Btn::TblDeck(i as u8))), true, 0.0);
                fr.hits.push((db, Hit::Btn(Btn::TblDeck(i as u8)), false));
            }
            bx = db.left() - 12.0;
            if s.who == Who::Ai {
                for (j, lv) in ai::Level::ALL.iter().enumerate().rev() {
                    let lr = Rect::from_min_size(pos2(bx - 70.0, r.center().y - 15.0), vec2(70.0, 30.0));
                    let b = Btn::TblLevel(i as u8, j as u8);
                    let on = s.level == *lv;
                    button_look(
                        p,
                        lr,
                        lv.name(),
                        if on { selected() } else { option() },
                        TXT,
                        hov(Hit::Btn(b)) && !guest,
                        !guest || on,
                        0.0,
                    );
                    if !guest {
                        fr.hits.push((lr, Hit::Btn(b), false));
                    }
                    bx = lr.left() - 6.0;
                }
            }
            y = r.bottom() + 10.0;
        }
        // ---------------- footer: online, random decks, start
        let fy = mi.bottom() - 52.0;
        let ok = issues.is_empty() && !guest && net.is_none_or(|n| n.all_ready(t));
        let sr = Rect::from_min_size(pos2(mi.right() - 240.0, fy), vec2(240.0, 52.0));
        button_look(
            p,
            sr,
            if guest { "WAITING FOR HOST" } else { "START" },
            accent(),
            ON_ACCENT,
            hov(Hit::Btn(Btn::TblStart)),
            ok,
            0.0,
        );
        if ok {
            fr.hits.push((sr, Hit::Btn(Btn::TblStart), false));
        }
        let mut bx = sr.left() - 12.0;
        if !guest {
            let rr = Rect::from_min_size(pos2(bx - 170.0, fy), vec2(170.0, 52.0));
            button_look(p, rr, "RANDOM AI DECKS", slate(), TXT, hov(Hit::Btn(Btn::TblReroll)), true, 0.0);
            fr.hits.push((rr, Hit::Btn(Btn::TblReroll), false));
            bx = rr.left() - 12.0;
        }
        self.draw_party_footer(p, Rect::from_min_max(pos2(mi.left(), fy), pos2(bx, mi.bottom())), now, fr);
        if !issues.is_empty() && !guest {
            text_rot(
                p,
                pos2(mi.right(), fy - 14.0),
                Align2::RIGHT_CENTER,
                &clip_text(p, &format!("Seat {}: {}", issues[0].0 + 1, issues[0].1), body(13.0), mi.width()),
                body(13.0),
                WARN,
                0.0,
            );
        } else if let Some(n) = net.filter(|n| !n.all_ready(t)) {
            text_rot(p, pos2(mi.right(), fy - 14.0), Align2::RIGHT_CENTER, &n.waiting_note(t), body(13.0), DIM, 0.0);
        }
        self.draw_notices(p, full, now);
    }
}

// ---------------------------------------------------------------------- the table on a phone
impl App {
    /// Free-for-All & 2v2 setup on a phone: mode, who goes first and the rules, then a card per seat
    /// with its deck and AI level, then playing online; Start (or Ready) pinned at the foot.
    fn draw_table_phone(&self, p: &Painter, full: Rect, now: f64, fr: &mut Frame) {
        use super::phone::{pg, PAD};
        let Some(t) = &self.table else { return };
        let hov = |h: Hit| self.cur_hover == Some(h);
        let you = self.table_you();
        let net = t.net.as_ref();
        let guest = net.is_some_and(|n| !n.hosting());
        let leaving = net.is_some_and(|n| n.leave_armed);
        let (row, bd) = self.ph_head(p, full, if net.is_none() { Some(Btn::TblBack) } else { None }, "FFA & 2v2", fr);
        if net.is_some() {
            self.ph_action(
                p,
                row,
                row.right() - PAD,
                if leaving { "Leave?" } else { "Leave" },
                Btn::TblBack,
                if leaving { red() } else { slate() },
                fr,
            );
        }
        let x0 = bd.left() + PAD;
        let x1 = bd.right() - PAD;
        let issues = if guest { vec![] } else { t.issues(&self.library) };
        let page = match net {
            Some(n) if !n.hosting() => self.ph_footer(
                p,
                bd,
                if n.ready { "Not Ready" } else { "Ready" },
                Btn::TblReady,
                if n.ready { slate() } else { accent() },
                n.connected,
                fr,
            ),
            _ => {
                let ok = issues.is_empty() && net.is_none_or(|n| n.all_ready(t));
                self.ph_footer(p, bd, "Start", Btn::TblStart, accent(), ok, fr)
            }
        };
        let names = t.names(&self.library, you);
        let wide = self.form == super::phone::Form::Wide;
        self.ph_scroll(p, page, pg::TABLE, fr, |p, mut y, fr| {
            y += 6.0;
            let sub = match net { Some(n) if n.hosting() => "Hosting: friends join with your code".to_string(), Some(n) => format!("At {}'s table", n.host_name()), None => "3–4 players at one table: the AI takes the empty seats".to_string() };
            y += text_wrap(p, pos2(x0, y), x1 - x0, &sub, body(12.5), DIM, 0.0, pos2(x0, y)) + 10.0;
            // mode
            label(p, pos2(x0, y + 6.0), Align2::LEFT_CENTER, "Mode", 10.5, DIM);
            y += 18.0;
            let cols = if wide { 3 } else { 1 };
            let mw = (x1 - x0 - 8.0 * (cols as f32 - 1.0)) / cols as f32;
            for (i, m) in Mode::MULTI.iter().enumerate() {
                let r = Rect::from_min_size(pos2(x0 + (i % cols) as f32 * (mw + 8.0), y + (i / cols) as f32 * 62.0), vec2(mw, 56.0));
                let b = Btn::TblMode(i as u8);
                let on = t.mode == *m;
                row_box(p, r, on, hov(Hit::Btn(b)) && !guest);
                let (title, line) = match m {
                    Mode::Ffa3 => ("FFA · 3 players", "Skirmish · 8 points · one battlefield each"),
                    Mode::Ffa4 => ("FFA · 4 players", "War · 8 points · first player's battlefields sit out"),
                    _ => ("2v2 · teams", "Magma Chamber · 11 points, shared by teammates"),
                };
                p.text(pos2(r.left() + 12.0, r.top() + 18.0), Align2::LEFT_CENTER, title, bold(14.5), if on { GOLD2 } else { TXT });
                p.text(pos2(r.left() + 12.0, r.top() + 38.0), Align2::LEFT_CENTER, clip_text(p, line, body(12.0), r.width() - 20.0), body(12.0), DIM);
                if !guest { fr.hits.push((r, Hit::Btn(b), false)); }
            }
            y += Mode::MULTI.len().div_ceil(cols) as f32 * 62.0 + 6.0;
            // who goes first
            let first_labs = ["Random".to_string(), if net.is_some() { "Host".to_string() } else { "You".to_string() }];
            y = self.ph_options(p, x0, x1, y, "Who goes first", &first_labs, t.first as usize, &[Btn::TblFirst(0), Btn::TblFirst(1)], "", None, fr);
            if guest { fr.hits.retain(|h| !matches!(h.1, Hit::Btn(Btn::TblFirst(_)))); }
            let rules = match t.mode {
                Mode::Ffa3 => "Each player puts one of their battlefields in, so three are in play. The first player skips their first draw; the last player channels an extra rune on their first turn. Combat is only ever between two players: a battlefield where two others are fighting is closed to the rest. To win by conquering, you need to score every battlefield that turn.",
                Mode::Ffa4 => "The first player's battlefields sit out; the other three put one in each. The first player skips their first draw; the last player channels an extra rune on their first turn. Combat is only ever between two players. To win by conquering, you need to score every battlefield that turn.",
                _ => "Seats alternate teams: you and seat 3 against seats 2 and 4. Teammates share points and each battlefield scores once per team per turn. You can't move onto a battlefield your teammate's units are on, or control their units. Teammates can't play the same legend or bring the same battlefield, and Master Yi, Wuju Bladesman is banned.",
            };
            label(p, pos2(x0, y + 6.0), Align2::LEFT_CENTER, "Table rules", 10.5, DIM);
            y += 20.0;
            y += text_wrap(p, pos2(x0, y), x1 - x0, rules, body(12.5), TXT, 0.0, pos2(x0, y)) + 14.0;
            // the seats
            label(p, pos2(x0, y + 6.0), Align2::LEFT_CENTER, "Seats in turn order", 10.5, DIM);
            y += 20.0;
            for (i, s) in t.seats.iter().enumerate() {
                let ai = s.who == Who::Ai;
                let can_deck = i == you || (!guest && ai);
                let ctl = can_deck || ai;
                let r = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, if ctl { 134.0 } else { 92.0 }));
                let col = if i == you { ME } else if t.mode == Mode::Duo && i % 2 == you % 2 { ALLY } else { SEAT_COLS[(i + 4 - you) % 4] };
                row_box(p, r, false, false);
                p.rect_filled(Rect::from_min_size(r.min, vec2(4.0, r.height())), 0.0, col);
                let d = if guest && i == you { self.library.get(self.slots[0]).map(|x| &x.deck) } else { t.deck(i, &self.library) };
                let cr = Rect::from_min_size(pos2(r.left() + 14.0, r.top() + 10.0), vec2(52.0, 73.0));
                match d.and_then(|d| d.legend).and_then(|l| catalog().cid(l)) { Some(l) => card_face(p, cr, l, CardLook::default()), None => { p.rect_stroke(cr, 3.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside); } }
                let tx = cr.right() + 12.0; let tw = r.right() - tx - 10.0;
                let role = match (&s.who, t.mode) {
                    _ if i == you => "You".to_string(),
                    (Who::Friend { connected: false, .. }, _) => "Friend · disconnected".into(),
                    (Who::Friend { ready, .. }, _) => format!("Friend{}", if *ready { " · ready" } else { "" }),
                    (Who::You, _) => "Host".into(),
                    (Who::Ai, Mode::Duo) if i % 2 == you % 2 => "AI teammate".into(),
                    (Who::Ai, _) => "AI".into(),
                };
                let team = if t.mode == Mode::Duo { format!(" · Team {}", if i % 2 == 0 { "A" } else { "B" }) } else { String::new() };
                label(p, pos2(tx, r.top() + 16.0), Align2::LEFT_CENTER, &format!("Seat {} · {role}{team}", i + 1), 10.0, col);
                let nm = if i == you { d.map(|d| d.name.clone()).unwrap_or_default() } else { format!("{} · {}", names[i], d.map(|d| d.name.clone()).unwrap_or_else(|| "no deck yet".into())) };
                text_rot(p, pos2(tx, r.top() + 36.0), Align2::LEFT_CENTER, &clip_text(p, &nm, bold(14.0), tw), bold(14.0), TXT, 0.0);
                if let Some(dk) = d {
                    let ident = dk.identity();
                    dots(p, pos2(tx + 6.0, r.top() + 56.0), &ident, 4.0);
                    let lname = dk.legend.and_then(|l| catalog().cid(l)).map(|l| def(l).name.to_string()).unwrap_or_default();
                    text_rot(p, pos2(tx + 8.0 + ident.len().max(1) as f32 * 14.0, r.top() + 56.0), Align2::LEFT_CENTER, &clip_text(p, &lname, body(12.0), tw - 40.0), body(12.0), DIM, 0.0);
                }
                let why: Vec<&String> = issues.iter().filter(|x| x.0 == i).map(|x| &x.1).collect();
                if let Some(w) = why.first().filter(|_| !guest) { text_rot(p, pos2(tx, r.top() + 76.0), Align2::LEFT_CENTER, &clip_text(p, w, body(12.0), tw), body(12.0), WARN, 0.0); }
                else if !guest && !matches!(s.who, Who::Friend { .. }) { if let Some(ld) = self.library.get(s.lib) { let (st, sc) = status(ld); chip(p, pos2(tx, r.top() + 76.0), &st, sc); } }
                if ctl {
                    let by = r.bottom() - 44.0;
                    let mut bx = r.left() + 14.0;
                    let right = r.right() - 10.0;
                    if ai {
                        let lw = ((right - bx - if can_deck { 120.0 } else { 0.0 }) / 3.0 - 6.0).max(40.0);
                        for (j, lv) in ai::Level::ALL.iter().enumerate() {
                            let lr = Rect::from_min_size(pos2(bx, by), vec2(lw, 36.0));
                            let b = Btn::TblLevel(i as u8, j as u8);
                            let on = s.level == *lv;
                            button_look(p, lr, lv.name(), if on { selected() } else { option() }, TXT, hov(Hit::Btn(b)) && !guest, !guest || on, 0.0);
                            if !guest { fr.hits.push((lr, Hit::Btn(b), false)); }
                            bx = lr.right() + 6.0;
                        }
                    }
                    if can_deck {
                        let db = Rect::from_min_max(pos2(if ai { right - 114.0 } else { bx }, by), pos2(right, by + 36.0));
                        button_look(p, db, "Change Deck", slate(), TXT, hov(Hit::Btn(Btn::TblDeck(i as u8))), true, 0.0);
                        fr.hits.push((db, Hit::Btn(Btn::TblDeck(i as u8)), false));
                    }
                }
                y = r.bottom() + 8.0;
            }
            // random decks, online
            if !guest { y = self.ph_button(p, x0, x1, y + 4.0, "Random AI Decks", Btn::TblReroll, slate(), true, fr); }
            match net {
                None => {
                    y = self.ph_button(p, x0, x1, y, "Host Online", Btn::TblHost, slate(), true, fr);
                    y += text_wrap(p, pos2(x0, y), x1 - x0, "Friends join with your code from Play a Friend. The AI keeps the seats nobody takes.", body(12.0), DIM, 0.0, pos2(x0, y)) + 8.0;
                }
                Some(n) if n.hosting() => {
                    let has = n.code.is_some();
                    let msg = match (&n.failed, &n.code) { (Some(f), _) => f.clone(), (None, Some(_)) => "Friends paste the code under Play a Friend → Join.".into(), _ => "Getting a code…".into() };
                    y += text_wrap(p, pos2(x0, y), x1 - x0, &msg, body(12.5), if n.failed.is_some() { OPP } else { DIM }, 0.0, pos2(x0, y)) + 6.0;
                    y = self.ph_button(p, x0, x1, y, if has { "Copy Code" } else { "Starting…" }, Btn::TblCopyCode, slate(), has, fr);
                }
                Some(n) => {
                    let msg = if let Some(f) = &n.failed { f.clone() } else if !n.connected { "Reconnecting to the host…".into() } else if n.ready { format!("Ready. {} starts the game.", n.host_name) } else { "Pick your deck, then say you're ready.".into() };
                    y += text_wrap(p, pos2(x0, y), x1 - x0, &msg, body(12.5), DIM, 0.0, pos2(x0, y)) + 6.0;
                }
            }
            if !issues.is_empty() && !guest { y += text_wrap(p, pos2(x0, y), x1 - x0, &format!("Seat {}: {}", issues[0].0 + 1, issues[0].1), body(12.5), WARN, 0.0, pos2(x0, y)) + 6.0; }
            else if let Some(n) = net.filter(|n| !n.all_ready(t)) { y += text_wrap(p, pos2(x0, y), x1 - x0, &n.waiting_note(t), body(12.5), DIM, 0.0, pos2(x0, y)) + 6.0; }
            y + 8.0
        });
        self.draw_notices(p, full, now);
    }
}
