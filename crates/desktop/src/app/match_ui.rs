//! Matches: pick your battlefield before each game, play single games or a Best of 3 (no
//! battlefield played twice in a match, the loser of a game chooses who goes first next, and
//! sideboarding between games). The AI makes its own picks on a worker thread from what it knows:
//! your legend, battlefields you've played and cards you've shown.

use super::decks_ui::clip_text;
use super::*;
use rb_engine::catalog::{catalog, CardData};
use rb_engine::decks::Deck;
use rb_engine::matchplay::{self, Swap};
use rb_engine::replay::Replay;
use std::sync::mpsc::{channel, Receiver};

fn cd(i: usize) -> &'static CardData {
    catalog().get(i)
}

/// What the AI decided for the next game: its deck after sideboarding, how many cards it swapped,
/// and its battlefield.
pub(super) struct AiPrep {
    pub deck: Deck,
    pub swaps: usize,
    pub bf: usize,
}

pub(super) struct Match {
    /// ties the match's games together in replays and stats
    pub id: u64,
    pub bo3: bool,
    /// the game being set up or played (1-based)
    pub game_no: u32,
    pub wins: [u32; 2],
    /// per finished game: (winner, your battlefield, AI battlefield)
    pub results: Vec<(usize, usize, usize)>,
    /// decks as registered, and as they are now (after sideboarding)
    pub registered: [Deck; 2],
    pub decks: [Deck; 2],
    pub lib: [usize; 2],
    pub used: [Vec<usize>; 2],
    /// your cards and battlefields the AI has seen
    pub seen: Vec<(usize, u32)>,
    pub seen_bfs: Vec<usize>,
    pub my_pick: Option<usize>,
    /// who goes first this game: None = still to choose (you lost the last game)
    pub first: Option<usize>,
    pub ai_job: Option<Receiver<AiPrep>>,
    pub ai: Option<AiPrep>,
    /// sideboarding: a selected main-deck or sideboard card, waiting for its partner
    pub side_sel: Option<(u8, usize)>,
    pub side_scroll: [f32; 2],
    pub meta_note: Option<String>,
    /// the finished game has been counted
    pub recorded: bool,
    /// a Sealed League match: the opponent's name (its record lives in the league run)
    pub league: Option<String>,
    /// league: your battlefields still to play this match (pool copies, then a blank)
    pub bf_left: Vec<usize>,
}

/// A new match's id: the time in microseconds (unique enough for one person's games).
pub(super) fn match_id() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_micros() as u64).unwrap_or(1)
}

impl Match {
    pub fn decided(&self) -> bool {
        !self.bo3 && !self.results.is_empty() || self.wins.iter().any(|&w| w >= 2)
    }
    /// Battlefields `who` may pick for this game.
    pub fn options(&self, who: usize) -> Vec<usize> {
        // a league match: you play from your pool (seat 0; league games are never online)
        if self.league.is_some() && who == 0 {
            return self.bf_left.clone();
        }
        let all = self.decks[who].bfs.clone();
        if !self.bo3 {
            return all;
        }
        let left: Vec<usize> = all.iter().copied().filter(|b| !self.used[who].contains(b)).collect();
        if left.is_empty() {
            all
        } else {
            left
        }
    }
    pub fn swaps(&self, who: usize) -> Vec<(usize, i32)> {
        rb_engine::theory::changes(&self.registered[who], &self.decks[who])
    }
}

impl App {
    /// Screenshot scenes: `setup` (single game), `setup_bo3` (game 2 after losing game 1),
    /// `sideboard` (between games, with a meta deck and one swap made).
    pub(super) fn scene_match(&mut self, which: &str) {
        self.goldfish = None;
        let (you, foe) = self.seats();
        self.meta.on = false;
        if which != "setup" {
            self.format = 1;
        }
        if which == "sideboard" {
            if let Some(i) = self.library.iter().position(|d| d.meta.is_some() && !d.deck.side.is_empty()) {
                self.slots[you] = i;
            }
        }
        self.start_match(0.0);
        if which == "setup" {
            return;
        }
        let Some(m) = self.mtch.as_mut() else { return };
        if let Some(rx) = m.ai_job.take() {
            if let Ok(p) = rx.recv() {
                m.ai = Some(p);
            }
        }
        let (mb, ab) = (m.decks[you].bfs[0], m.ai.as_ref().map_or(m.decks[foe].bfs[0], |a| a.bf));
        m.my_pick = Some(mb);
        m.recorded = true;
        m.wins[foe] = 1;
        m.results.push((foe, mb, ab));
        m.used[you].push(mb);
        m.used[foe].push(ab);
        m.seen_bfs.push(mb);
        self.next_game(0.0);
        if which == "sideboard" {
            if let Some(m) = self.mtch.as_mut() {
                let (out, inn) = (m.decks[you].main[0].0, m.decks[you].side[0].0);
                if let Some(d) = matchplay::apply_swap(&m.decks[you], Swap { out, inn, k: 1 }) {
                    m.decks[you] = d;
                }
                m.side_sel = Some((0, m.decks[you].main[1].0));
            }
        }
    }
    /// Start a match (single game or Best of 3) from the menu.
    pub(super) fn start_match(&mut self, now: f64) {
        let (you, foe) = self.seats();
        let mut meta_note = None;
        if self.meta.on {
            let seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(7);
            match self.meta_next(seed) {
                Some(i) => {
                    let m = &rb_engine::meta::entries()[self.library[i].meta.unwrap_or(0)];
                    let n = self.meta_decks().len();
                    meta_note = Some(format!(
                        "Meta cycle, round {} ({}/{n}): {} ({})",
                        self.meta.cycle.round,
                        self.meta.cycle.played_this_round(n),
                        m.legend,
                        m.provenance()
                    ));
                }
                None => {
                    self.toast("The meta cycle unlocks once all 20 decks are playable.".into(), OPP, now);
                    return;
                }
            }
        }
        if [0, 1].iter().any(|&k| self.library.get(self.slots[k]).is_none_or(|d| d.playable.is_err())) {
            self.toast("Pick two playable decks first.".into(), OPP, now);
            return;
        }
        let decks = [self.library[self.slots[you]].deck.clone(), self.library[self.slots[foe]].deck.clone()];
        let first = match self.first_pref {
            1 => Some(you),
            2 => Some(foe),
            _ => Some(if ((now * 1000.0) as u64).is_multiple_of(2) { you } else { foe }),
        };
        let m = Match {
            id: match_id(),
            bo3: self.format == 1,
            game_no: 1,
            wins: [0; 2],
            results: vec![],
            registered: decks.clone(),
            decks,
            lib: self.slots,
            used: [vec![], vec![]],
            seen: vec![],
            seen_bfs: vec![],
            my_pick: None,
            first,
            ai_job: None,
            ai: None,
            side_sel: None,
            side_scroll: [0.0; 2],
            meta_note,
            recorded: false,
            league: None,
            bf_left: vec![],
        };
        self.mtch = Some(m);
        self.goldfish = None;
        self.prep_ai(false);
        self.screen = Screen::Setup;
    }

    /// The AI's decisions for the next game, on a worker thread: sideboard (between games), then
    /// pick a battlefield. Only your legend, played battlefields and shown cards go in.
    fn prep_ai(&mut self, sideboard: bool) {
        let (you, foe) = self.seats();
        let Some(m) = self.mtch.as_mut() else { return };
        let (deck, opts, legend, seen, seen_bfs) =
            (m.decks[foe].clone(), m.options(foe), m.decks[you].legend, m.seen.clone(), m.seen_bfs.clone());
        let seed = (std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1))
            ^ m.game_no as u64;
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).saturating_sub(1).max(1);
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let model = legend.and_then(|l| matchplay::opponent_model(l, &seen, &seen_bfs));
            let (deck, made) = match (&model, sideboard && !deck.side.is_empty()) {
                (Some(o), true) => matchplay::sideboard(&deck, o, 20, 3, seed, threads),
                _ => (deck, vec![]),
            };
            let bf = match (deck.playable(), &model) {
                (Ok(list), Some(o)) if opts.len() > 1 => {
                    let ids: Vec<Cid> = opts.iter().filter_map(|&b| catalog().cid(b)).collect();
                    matchplay::pick_battlefield(&list, &ids, o, 16, seed ^ 0xBF, threads).0.idx()
                }
                _ => opts[(seed as usize) % opts.len().max(1)],
            };
            let _ = tx.send(AiPrep { deck, swaps: made.iter().map(|s| s.k as usize).sum(), bf });
        });
        m.ai_job = Some(rx);
        m.ai = None;
    }

    /// Pick up the AI's decisions; count a finished game once.
    pub(super) fn poll_match(&mut self) {
        let (you, foe) = self.seats();
        let Some(m) = self.mtch.as_mut() else { return };
        if let Some(rx) = &m.ai_job {
            if let Ok(p) = rx.try_recv() {
                m.decks[foe] = p.deck.clone();
                m.ai = Some(p);
                m.ai_job = None;
            }
        }
        let _ = you;
        let Some(g) = self.g.take() else { return };
        self.record_game(&g);
        self.g = Some(g);
    }
    /// Count the finished game on screen once (also called with the game in hand, before Next game).
    pub(super) fn record_game(&mut self, g: &Game) {
        let (you, foe) = self.seats();
        let Some(m) = self.mtch.as_mut() else { return };
        if self.screen != Screen::Game || m.recorded {
            return;
        }
        let Some(w) = g.winner else { return };
        if std::env::var("DBG_MP").is_ok() {
            eprintln!("DBG seat {} records game {} winner {w} (inputs {})", self.seat, m.game_no, g.rec.inputs().len());
        }
        m.recorded = true;
        m.wins[w] += 1;
        let (mb, ab) = (m.my_pick.unwrap_or(0), m.ai.as_ref().map_or(0, |a| a.bf));
        m.results.push((w, mb, ab));
        m.used[you].push(mb);
        m.used[foe].push(ab);
        if !m.seen_bfs.contains(&mb) {
            m.seen_bfs.push(mb);
        }
        matchplay::merge_seen(&mut m.seen, &matchplay::shown_cards(g, you));
        if m.league.is_some() {
            self.league_record(w == you, mb, ab, 0.0);
        }
    }

    /// After a game of a Best of 3: sideboard (if you have one), then set up the next game.
    pub(super) fn next_game(&mut self, now: f64) {
        // a finished game is always counted before moving on
        self.poll_match();
        // a league match goes back to the league between games (rebuild, then pick a battlefield)
        if self.mtch.as_ref().is_some_and(|m| m.league.is_some()) {
            let going = self.lg.run.as_ref().and_then(|l| l.current.as_ref()).is_some_and(|c| !c.games.is_empty());
            let prizes = self.lg.run.as_ref().map_or(0, |l| l.prizes);
            self.league_after_game(now);
            // straight on to the next game's battlefield pick, unless the match is over
            if going && prizes == 0 {
                self.league_play(now);
            }
            return;
        }
        let (you, foe) = self.seats();
        let friend = self.mp.is_some();
        let Some(m) = self.mtch.as_mut() else {
            return if friend { self.on_mp_btn(Btn::MpLobby, now) } else { self.start_match(now) };
        };
        if m.decided() {
            return if friend { self.on_mp_btn(Btn::MpLobby, now) } else { self.start_match(now) };
        }
        let last = m.results.last().map(|r| r.0);
        m.game_no += 1;
        m.my_pick = None;
        m.recorded = false;
        m.side_sel = None;
        // 407.4: the loser of the previous game chooses; the AI chooses to go first when it lost
        m.first = match last {
            _ if friend => None,
            Some(w) if w == you => Some(foe),
            Some(_) => None,
            None => Some(you),
        };
        let o = m.options(you);
        if o.len() == 1 {
            m.my_pick = Some(o[0]);
        }
        let has_side = !m.decks[you].side.is_empty();
        if friend {
            m.ai = None;
            m.ai_job = None;
            if let Some(mp) = self.mp.as_mut() {
                mp.leave_armed = false;
            }
            if !has_side {
                self.mp_send_deck();
            }
        } else {
            self.prep_ai(true);
        }
        self.screen = if has_side { Screen::Sideboard } else { Screen::Setup };
    }

    /// Pick a random battlefield for you, wait for the AI, and start (autoplay and tests).
    pub(super) fn quick_launch(&mut self, now: f64) {
        let (you, foe) = self.seats();
        let Some(m) = self.mtch.as_mut() else { return };
        let o = m.options(you);
        if m.my_pick.is_none() && !o.is_empty() {
            m.my_pick = Some(o[((now * 1000.0) as usize + m.game_no as usize) % o.len()]);
        }
        if m.first.is_none() {
            m.first = Some(you);
        }
        if let Some(rx) = m.ai_job.take() {
            if let Ok(p) = rx.recv() {
                m.decks[foe] = p.deck.clone();
                m.ai = Some(p);
            }
        }
        self.launch(now);
    }

    /// Start the game once both battlefields and the first player are settled.
    fn launch(&mut self, now: f64) {
        let (you, foe) = self.seats();
        let Some(m) = self.mtch.as_mut() else { return };
        let (Some(mine), Some(ai), Some(first)) = (m.my_pick, m.ai.as_ref().map(|a| a.bf), m.first) else { return };
        let league = m.league.is_some();
        let lists = if league {
            match (rb_engine::sealed::to_list(&m.decks[you], mine), rb_engine::sealed::to_list(&m.decks[foe], ai)) {
                (Ok(a), Ok(b)) => {
                    let mut l = [a.clone(), b.clone()];
                    l[you] = a;
                    l[foe] = b;
                    l
                }
                (Err(e), _) | (_, Err(e)) => {
                    self.toast(format!("Can't start: {e}"), OPP, now);
                    return;
                }
            }
        } else {
            let (Ok(dl), Ok(al)) = (m.decks[you].playable(), m.decks[foe].playable()) else {
                self.toast("A deck isn't playable after sideboarding.".into(), OPP, now);
                return;
            };
            let (Some(mb), Some(ab)) = (catalog().cid(mine), catalog().cid(ai)) else { return };
            [matchplay::with_bf(&dl, mb), matchplay::with_bf(&al, ab)]
        };
        let seed = (now * 1000.0) as u64
            ^ std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(7);
        let mut g = Game::with_decks(lists.clone(), ["You", "Opponent"], seed, Some(first));
        // record it: every game is saved as a replay when it ends or is left
        g.rec.start();
        let mut rep = Replay::new(&lists, ["You", "Opponent"], seed, Some(first), crate::replays::now_secs());
        rep.match_id = m.id;
        rep.label = if league {
            format!(
                "Sealed League · match {}, game {}",
                self.lg.run.as_ref().map_or(1, |l| l.history.len() + 1),
                m.game_no
            )
        } else {
            format!(
                "{} · {}{}",
                self.level.name(),
                if m.bo3 { format!("Best of 3, game {}", m.game_no) } else { "Single game".into() },
                if self.meta.on { " · meta cycle" } else { "" }
            )
        };
        let lib = m.lib;
        let cat = catalog();
        // league decks aren't library decks: their cards use the base printings
        let codes = |k: usize| if league { Default::default() } else { self.library[lib[k]].deck.codes.clone() };
        rep.printings =
            [0, 1].map(|k| codes(k).iter().map(|(&i, c)| (cat.get(i).key.clone(), c.clone())).collect()).to_vec();
        let note = if m.game_no == 1 { m.meta_note.clone() } else { None };
        let head = if m.bo3 {
            format!("Game {} · you {}–{} AI · ", m.game_no, m.wins[you], m.wins[foe])
        } else {
            String::new()
        };
        crate::art::set_printings([0, 1].iter().flat_map(|&k| {
            codes(k).iter().filter_map(|(&i, c)| cat.cid(i).map(|id| (id, c.clone()))).collect::<Vec<_>>()
        }));
        self.last_log_n = g.log_n;
        self.last_fx = g.fx_n;
        self.toasts.clear();
        self.floats.clear();
        self.ghosts.clear();
        self.pops.clear();
        self.sel = Sel::None;
        self.pick.clear();
        self.prompt_key = None;
        self.toast(format!("{head}Battlefields: yours {} · the AI's {}", cd(mine).full, cd(ai).full), GOLD2, now);
        self.toast(
            if g.first == you {
                "You go first.".into()
            } else {
                "Opponent goes first. You channel an extra rune on turn 1.".into()
            },
            ME,
            now,
        );
        if let Some(n) = note {
            self.toast(n, OPP, now);
        }
        // a game left on screen unsaved (launching straight over it): save it first
        if let (Some(old), true) = (self.g.take(), self.live.is_some()) {
            self.save_live(&old, now);
        }
        self.set_names(&g);
        self.live = Some(rep);
        self.g = Some(g);
        self.thinking = None;
        self.screen = Screen::Game;
        self.last_change = now;
        self.overlay = None;
        self.goldfish = None;
    }

    pub(super) fn on_match_btn(&mut self, b: Btn, now: f64) {
        let (you, foe) = self.seats();
        if let (Some(mp), Some(m)) = (self.mp.as_ref(), self.mtch.as_ref()) {
            let sent = mp.sent_for == Some(m.game_no);
            match b {
                Btn::BfPick(_) | Btn::BfRandom | Btn::GoFirst(_) if sent => return,
                Btn::SetupStart => {
                    if !sent {
                        self.mp_ready_game(now);
                    }
                    return;
                }
                Btn::SideDone => return self.mp_side_done(),
                Btn::MatchQuit => return self.on_mp_btn(Btn::MpLeave, now),
                _ => {}
            }
        }
        match b {
            Btn::Format(f) => self.format = f,
            Btn::BfPick(i) => {
                if let Some(m) = self.mtch.as_mut() {
                    if m.options(you).contains(&i) {
                        m.my_pick = Some(i);
                    }
                }
            }
            Btn::BfRandom => {
                if let Some(m) = self.mtch.as_mut() {
                    let o = m.options(you);
                    if !o.is_empty() {
                        m.my_pick = Some(o[((now * 1000.0) as usize) % o.len()]);
                    }
                }
            }
            Btn::GoFirst(k) => {
                if let Some(m) = self.mtch.as_mut() {
                    m.first = Some(if k == 0 { you } else { foe });
                }
            }
            Btn::SetupStart => self.launch(now),
            Btn::MatchQuit if self.mtch.as_ref().is_some_and(|m| m.league.is_some()) => self.league_after_game(now),
            Btn::MatchQuit => {
                self.mtch = None;
                self.screen = Screen::Menu;
            }
            Btn::NextGame => self.next_game(now),
            Btn::SideCard(zone, i) => {
                if let Some(m) = self.mtch.as_mut() {
                    match m.side_sel {
                        Some((z, j)) if z != zone => {
                            let (out, inn) = if zone == 1 { (j, i) } else { (i, j) };
                            match matchplay::apply_swap(&m.decks[you], Swap { out, inn, k: 1 }) {
                                Some(d) if !d.validate().iter().any(|x| x.error) => {
                                    m.decks[you] = d;
                                    m.side_sel = None;
                                }
                                Some(d) => {
                                    let e =
                                        d.validate().into_iter().find(|x| x.error).map(|x| x.msg).unwrap_or_default();
                                    m.side_sel = None;
                                    self.toast(format!("Can't swap: {e}"), WARN, now);
                                }
                                None => m.side_sel = None,
                            }
                        }
                        Some((z, j)) if z == zone && j == i => m.side_sel = None,
                        _ => m.side_sel = Some((zone, i)),
                    }
                }
            }
            Btn::SideReset => {
                if let Some(m) = self.mtch.as_mut() {
                    m.decks[you] = m.registered[you].clone();
                    m.side_sel = None;
                }
            }
            Btn::SideDone => self.screen = Screen::Setup,
            _ => {}
        }
    }

    // ------------------------------------------------------------------ drawing
    pub(super) fn match_title(&self, m: &Match) -> String {
        let (you, foe) = self.seats();
        if let Some(o) = &m.league {
            return format!(
                "League match {} · game {} · You {} – {} {o}",
                self.lg.run.as_ref().map_or(1, |l| l.history.len() + 1),
                m.game_no,
                m.wins[you],
                m.wins[foe]
            );
        }
        if m.bo3 {
            format!("Game {} of 3 · You {} – {} {}", m.game_no, m.wins[you], m.wins[foe], self.foe_name())
        } else if self.mp.is_some() {
            format!("Single game against {}", self.foe_name())
        } else {
            "Single game".into()
        }
    }

    /// Before each game: pick your battlefield; if you lost the last game, choose who goes first.
    pub(super) fn draw_setup(&self, p: &Painter, full: Rect, now: f64, fr: &mut Frame) {
        if self.form.phone() {
            return self.draw_setup_phone(p, full, now, fr);
        }
        let (you, foe) = self.seats();
        let Some(m) = &self.mtch else { return };
        let hov = |h: Hit| self.cur_hover == Some(h);
        let bar = Rect::from_min_size(full.min, vec2(full.width(), 70.0));
        let back = Rect::from_min_size(bar.min + vec2(20.0, 17.0), vec2(96.0, 36.0));
        let friend = self.mp.as_ref();
        let foe_name = self.foe_name();
        let sent = friend.is_some_and(|x| x.sent_for == Some(m.game_no));
        let armed = friend.is_some_and(|x| x.leave_armed);
        button_look(
            p,
            back,
            if friend.is_some() {
                if armed {
                    "LEAVE?"
                } else {
                    "LEAVE"
                }
            } else if m.bo3 && m.game_no > 1 {
                "QUIT"
            } else {
                "BACK"
            },
            if armed { red() } else { slate() },
            TXT,
            hov(Hit::Btn(Btn::MatchQuit)),
            true,
            0.0,
        );
        fr.hits.push((back, Hit::Btn(Btn::MatchQuit), false));
        let tr = text_rot(
            p,
            pos2(back.right() + 22.0, bar.center().y),
            Align2::LEFT_CENTER,
            "Choose your battlefield",
            display(30.0),
            GOLD2,
            0.0,
        );
        self.chat_btn(
            p,
            Rect::from_min_size(pos2(bar.right() - 20.0 - 140.0, bar.top() + 15.0), vec2(140.0, 40.0)),
            fr,
        );
        text_rot(
            p,
            pos2(tr.right() + 18.0, bar.center().y + 2.0),
            Align2::LEFT_CENTER,
            &self.match_title(m),
            bold(15.0),
            TXT,
            0.0,
        );
        let w = (full.width() - 96.0).min(1180.0);
        let x0 = full.center().x - w / 2.0;
        // ---------------- your battlefields
        let top = bar.bottom() + 16.0;
        let tall = if m.league.is_some() && m.decks[you].bfs.len() > 5 { 0.6 } else { 0.5 };
        // (a taller grid for a Sealed pool, still leaving the lower panels room for their buttons)
        let yours_h = if tall > 0.5 {
            (full.height() * tall).clamp(300.0, 560.0).min((full.height() - 360.0).max(300.0))
        } else {
            (full.height() * 0.5).clamp(300.0, 430.0)
        };
        let yours = Rect::from_min_size(pos2(x0, top), vec2(w, yours_h));
        frame(p, yours, true);
        let lr =
            label(p, pos2(yours.left() + 24.0, yours.top() + 24.0), Align2::LEFT_CENTER, "Your battlefields", 11.0, ME);
        let rule = if m.league.is_some() {
            "Sealed: any battlefield from your pool, or a blank. Each copy plays once per match; blanks are always there."
        } else if m.bo3 {
            "Best of 3: each of your battlefields can be played once per match. Your opponent picks at the same time without seeing yours."
        } else {
            "Your opponent picks at the same time without seeing yours."
        };
        fr.tip(lr, rule);
        let opts = m.options(you);
        let bfs = &m.decks[you].bfs;
        let n = bfs.len().max(1) as f32;
        let area = Rect::from_min_max(
            pos2(yours.left() + 24.0, yours.top() + 66.0),
            pos2(yours.right() - 24.0, yours.bottom() - 20.0),
        );
        let gap = 24.0;
        // the card, then its rules text in full underneath (a card face can't fit it at this size);
        // a Sealed pool can hold many: two rows then, and the text stays on the card (hover reads it)
        // the number of rows that gives the biggest cards
        let size = |rows: f32| {
            let per = (n / rows).ceil();
            let th = if rows > 1.0 { 0.0 } else { 74.0 };
            ((area.width() - gap * (per - 1.0)) / per).min(((area.height() - gap * (rows - 1.0)) / rows - th) * 1.4)
        };
        let rows = if n <= 5.0 {
            1.0
        } else {
            [2.0, 3.0, 4.0].into_iter().max_by(|a, b| size(*a).partial_cmp(&size(*b)).unwrap()).unwrap()
        };
        let per = (n / rows).ceil();
        let text_h = if rows > 1.0 { 0.0 } else { 74.0 };
        let cw = size(rows);
        let ch = cw / 1.4;
        for (k, &b) in bfs.iter().enumerate() {
            let (row, col) = ((k as f32 / per).floor(), k as f32 % per);
            let in_row = per.min(n - row * per);
            let x = area.center().x - (cw * in_row + gap * (in_row - 1.0)) / 2.0;
            let r = Rect::from_min_size(pos2(x + col * (cw + gap), area.top() + row * (ch + gap)), vec2(cw, ch));
            let ok = opts.contains(&b) && !sent;
            let on = m.my_pick == Some(b);
            let h = ok && hov(Hit::Btn(Btn::BfPick(b)));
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
            let played = m.results.iter().position(|x| x.1 == b);
            if let Some(g) = played {
                p.rect_filled(r.shrink(2.0), 8.0, alpha(BG0, 0.5));
                // over the rules box, so the name stays readable
                // (wide and tall enough to cover the rules strip, so no stray words show around it)
                let br = Rect::from_center_size(
                    pos2(r.center().x, r.top() + ch * 0.8),
                    vec2(r.width() - 12.0, (ch * 0.2).max(30.0)),
                );
                p.rect_filled(br, 2.0, BG0);
                p.rect_stroke(br, 2.0, Stroke::new(1.0, GOLD_DK), egui::StrokeKind::Inside);
                label(
                    p,
                    br.center(),
                    Align2::CENTER_CENTER,
                    &if br.width() < 150.0 { format!("Game {}", g + 1) } else { format!("Played in game {}", g + 1) },
                    11.0,
                    DIM,
                );
            }
            if on {
                let br = Rect::from_center_size(pos2(r.center().x, r.top() + 4.0), vec2(110.0, 24.0));
                p.rect_filled(br, 2.0, GOLD);
                label(p, br.center(), Align2::CENTER_CENTER, "Your pick", 10.5, ON_ACCENT);
            }
            let txt = if b == rb_engine::sealed::blank_bf() {
                "No abilities: nothing here for either player.".to_string()
            } else {
                cd(b).pretty_text()
            };
            if text_h > 0.0 {
                text_wrap(
                    p,
                    pos2(r.left() + 4.0, r.bottom() + 10.0),
                    r.width() - 8.0,
                    &txt,
                    body(13.0),
                    if ok { TXT } else { alpha(DIM, 0.6) },
                    0.0,
                    r.center(),
                );
            } else {
                fr.tip(r, format!("{}: {txt}", cd(b).full));
            }
            if ok {
                fr.hits.push((
                    Rect::from_min_max(r.min, pos2(r.right(), r.bottom() + text_h)),
                    Hit::Btn(Btn::BfPick(b)),
                    false,
                ));
            }
        }
        // ---------------- opponent + first player + start
        let lower = Rect::from_min_max(pos2(x0, yours.bottom() + 20.0), pos2(x0 + w, full.bottom() - 24.0));
        let half = (lower.width() - 20.0) / 2.0;
        let opp = Rect::from_min_size(lower.min, vec2(half, lower.height()));
        let act = Rect::from_min_max(pos2(opp.right() + 20.0, lower.top()), lower.max);
        panel(p, opp, 12.0, LINE);
        label(
            p,
            pos2(opp.left() + 20.0, opp.top() + 22.0),
            Align2::LEFT_CENTER,
            if friend.is_some() || m.league.is_some() { &foe_name } else { "Opponent" },
            11.0,
            OPP,
        );
        let al = m.decks[foe].legend.map(|l| cd(l).full.clone()).unwrap_or_else(|| {
            if m.league.is_some() {
                "No Legend".into()
            } else {
                String::new()
            }
        });
        // its legend, as on the menu
        let lh = (opp.height() - 40.0).min(170.0);
        let lw = lh / 1.4;
        let lr = Rect::from_min_size(pos2(opp.right() - 20.0 - lw, opp.top() + 20.0), vec2(lw, lh));
        if let Some(l) = m.decks[foe].legend {
            cat_face_code(p, lr, cd(l), &cd(l).key, CardLook::default());
        }
        let opp = Rect::from_min_max(opp.min, pos2(lr.left() - 12.0, opp.bottom()));
        text_rot(
            p,
            pos2(opp.left() + 20.0, opp.top() + 48.0),
            Align2::LEFT_CENTER,
            &clip_text(p, &al, display(22.0), opp.width() - 40.0),
            display(22.0),
            GOLD2,
            0.0,
        );
        let (st, sc) = match (&m.ai, m.game_no > 1 && !m.decks[foe].side.is_empty()) {
            (None, true) => ("Sideboarding and choosing a battlefield…".to_string(), WARN),
            (None, false) => ("Choosing a battlefield…".to_string(), WARN),
            (Some(_), _) if friend.is_some() => ("Battlefield chosen".into(), OK),
            (Some(a), _) => (
                if m.game_no > 1 && a.swaps > 0 {
                    format!("Swapped {} card{} · battlefield chosen", a.swaps, if a.swaps == 1 { "" } else { "s" })
                } else {
                    "Battlefield chosen".into()
                },
                OK,
            ),
        };
        let dots = if m.ai.is_none() { [".", "..", "..."][((now * 2.0) as usize) % 3] } else { "" };
        let st = if dots.is_empty() { st } else { st.trim_end_matches('…').to_string() };
        text_wrap(
            p,
            pos2(opp.left() + 20.0, opp.top() + 74.0),
            opp.width() - 40.0,
            &format!("{st}{dots}"),
            body(13.5),
            sc,
            0.0,
            opp.center(),
        );
        let shown: Vec<String> =
            m.results.iter().enumerate().map(|(g, r)| format!("G{}: {}", g + 1, cd(r.2).full)).collect();
        if !shown.is_empty() {
            text_wrap(
                p,
                pos2(opp.left() + 20.0, opp.bottom() - 40.0),
                opp.width() - 40.0,
                &format!("Played so far · {}", shown.join(" · ")),
                body(12.0),
                DIM,
                0.0,
                opp.center(),
            );
        }
        // who goes first
        panel(p, act, 12.0, LINE);
        label(p, pos2(act.left() + 20.0, act.top() + 22.0), Align2::LEFT_CENTER, "Who goes first", 11.0, DIM);
        let lost_last = m.bo3 && m.results.last().is_some_and(|r| r.0 == foe);
        if lost_last {
            text_rot(
                p,
                pos2(act.left() + 20.0, act.top() + 46.0),
                Align2::LEFT_CENTER,
                "You lost the last game: you choose",
                body(13.0),
                TXT,
                0.0,
            );
            for (k, lab) in ["GO FIRST", "GO SECOND"].iter().enumerate() {
                let r = Rect::from_min_size(
                    pos2(act.left() + 20.0 + k as f32 * 150.0, act.top() + 62.0),
                    vec2(140.0, 34.0),
                );
                let on = m.first == Some(if k == 0 { you } else { foe });
                button_look(
                    p,
                    r,
                    lab,
                    if on { selected() } else { slate() },
                    TXT,
                    !sent && hov(Hit::Btn(Btn::GoFirst(k as u8))),
                    !sent || on,
                    0.0,
                );
                if !sent {
                    fr.hits.push((r, Hit::Btn(Btn::GoFirst(k as u8)), false));
                }
            }
        } else if friend.is_some() {
            let who = match (m.first, m.game_no) {
                (_, 1) => "A coin flip decides when the game starts.".to_string(),
                (Some(f), _) => format!(
                    "{foe_name} lost the last game and chose for {} to go first.",
                    if f == you { "you" } else { "themselves" }
                ),
                (None, _) => format!("{foe_name} lost the last game, so they choose."),
            };
            text_wrap(
                p,
                pos2(act.left() + 20.0, act.top() + 46.0),
                act.width() - 40.0,
                &who,
                body(13.5),
                TXT,
                0.0,
                act.center(),
            );
        } else {
            let who = match (m.first, m.game_no, m.bo3) {
                (Some(f), 1, _) => format!(
                    "{} go{} first{}",
                    if f == you { "You" } else { "The AI" },
                    if f == you { "" } else { "es" },
                    if self.first_pref == 0 { " (random)" } else { "" }
                ),
                (Some(f), _, _) => format!(
                    "The AI lost the last game and chose for {} to go first.",
                    if f == you { "you" } else { "itself" }
                ),
                _ => String::new(),
            };
            text_wrap(
                p,
                pos2(act.left() + 20.0, act.top() + 46.0),
                act.width() - 40.0,
                &who,
                body(13.5),
                TXT,
                0.0,
                act.center(),
            );
        }
        let ready = if friend.is_some() {
            !sent && m.my_pick.is_some() && (!lost_last || m.first.is_some())
        } else {
            m.my_pick.is_some() && m.ai.is_some() && m.first.is_some()
        };
        let sr = Rect::from_min_size(pos2(act.right() - 20.0 - 220.0, act.bottom() - 20.0 - 52.0), vec2(220.0, 52.0));
        button_look(
            p,
            sr,
            if friend.is_none() {
                "START GAME"
            } else if sent {
                "READY ✓"
            } else {
                "READY"
            },
            accent(),
            ON_ACCENT,
            hov(Hit::Btn(Btn::SetupStart)),
            ready,
            0.0,
        );
        if ready {
            fr.hits.push((sr, Hit::Btn(Btn::SetupStart), false));
        }
        let rr = Rect::from_min_size(pos2(sr.left() - 12.0 - 150.0, sr.top()), vec2(150.0, 52.0));
        let can_rand = opts.len() > 1 && !sent;
        button_look(p, rr, "RANDOM PICK", slate(), TXT, hov(Hit::Btn(Btn::BfRandom)), can_rand, 0.0);
        if can_rand {
            fr.hits.push((rr, Hit::Btn(Btn::BfRandom), false));
        }
        let wait = format!("Waiting for {foe_name}…");
        let why = if m.my_pick.is_none() {
            "Pick a battlefield."
        } else if lost_last && m.first.is_none() {
            "Choose who goes first."
        } else if friend.is_some() && !sent {
            ""
        } else if m.ai.is_none() || friend.is_some() {
            if friend.is_some() {
                &wait
            } else {
                "Waiting for the AI…"
            }
        } else {
            ""
        };
        // above the buttons, where it has the panel's full width at any window size
        if !why.is_empty() {
            text_rot(
                p,
                pos2(act.right() - 20.0, sr.top() - 16.0),
                Align2::RIGHT_CENTER,
                &clip_text(p, why, body(13.0), act.width() - 40.0),
                body(13.0),
                WARN,
                0.0,
            );
        }
        self.draw_notices(p, full, now);
    }

    /// Between games of a Best of 3: swap sideboard cards in 1-for-1.
    pub(super) fn draw_sideboard(&self, p: &Painter, full: Rect, now: f64, fr: &mut Frame) {
        if self.form.phone() {
            return self.draw_sideboard_phone(p, full, now, fr);
        }
        let (you, foe) = self.seats();
        let Some(m) = &self.mtch else { return };
        let hov = |h: Hit| self.cur_hover == Some(h);
        let bar = Rect::from_min_size(full.min, vec2(full.width(), 70.0));
        let back = Rect::from_min_size(bar.min + vec2(20.0, 17.0), vec2(96.0, 36.0));
        let friend = self.mp.as_ref();
        let foe_name = self.foe_name();
        let armed = friend.is_some_and(|x| x.leave_armed);
        button_look(
            p,
            back,
            if friend.is_some() {
                if armed {
                    "LEAVE?"
                } else {
                    "LEAVE"
                }
            } else {
                "QUIT"
            },
            if armed { red() } else { slate() },
            TXT,
            hov(Hit::Btn(Btn::MatchQuit)),
            true,
            0.0,
        );
        fr.hits.push((back, Hit::Btn(Btn::MatchQuit), false));
        let tr = text_rot(
            p,
            pos2(back.right() + 22.0, bar.center().y),
            Align2::LEFT_CENTER,
            "Sideboarding",
            display(30.0),
            GOLD2,
            0.0,
        );
        text_rot(
            p,
            pos2(tr.right() + 18.0, bar.center().y + 2.0),
            Align2::LEFT_CENTER,
            &format!("before game {} · You {} – {} {foe_name}", m.game_no, m.wins[you], m.wins[foe]),
            bold(15.0),
            TXT,
            0.0,
        );
        let done = Rect::from_min_size(pos2(bar.right() - 20.0 - 190.0, bar.top() + 15.0), vec2(190.0, 40.0));
        button_look(p, done, "CONTINUE", accent(), ON_ACCENT, hov(Hit::Btn(Btn::SideDone)), true, 0.0);
        fr.hits.push((done, Hit::Btn(Btn::SideDone), false));
        let reset = Rect::from_min_size(pos2(done.left() - 12.0 - 140.0, done.top()), vec2(140.0, 40.0));
        self.chat_btn(p, Rect::from_min_size(pos2(reset.left() - 12.0 - 140.0, done.top()), vec2(140.0, 40.0)), fr);
        let changed = !m.swaps(you).is_empty();
        button_look(p, reset, "RESET", slate(), TXT, hov(Hit::Btn(Btn::SideReset)), changed, 0.0);
        if changed {
            fr.hits.push((reset, Hit::Btn(Btn::SideReset), false));
        }
        let body_r =
            Rect::from_min_max(pos2(full.left() + 16.0, bar.bottom()), pos2(full.right() - 16.0, full.bottom() - 16.0));
        let pw = (body_r.width() * 0.26).clamp(220.0, 330.0);
        let lw = (body_r.width() - pw - 32.0) / 2.0;
        let main_r = Rect::from_min_size(body_r.min, vec2(lw, body_r.height()));
        let side_r = Rect::from_min_size(pos2(main_r.right() + 16.0, body_r.top()), vec2(lw, body_r.height()));
        let prev_r = Rect::from_min_max(pos2(side_r.right() + 16.0, body_r.top()), body_r.max);
        let d = &m.decks[you];
        let mut preview: Option<usize> = m.side_sel.map(|x| x.1);
        for (zone, r, title, list) in [
            (0u8, main_r, format!("Main deck · {}", d.main_count()), &d.main),
            (1u8, side_r, format!("Sideboard · {}", d.side.iter().map(|x| x.1).sum::<u32>()), &d.side),
        ] {
            panel(p, r, 12.0, LINE);
            label(
                p,
                pos2(r.left() + 16.0, r.top() + 20.0),
                Align2::LEFT_CENTER,
                &title,
                11.0,
                if zone == 0 { ME } else { WARN },
            );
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
            let inner =
                Rect::from_min_max(pos2(r.left() + 12.0, r.top() + 36.0), pos2(r.right() - 12.0, r.bottom() - 12.0));
            let rh = ((inner.height()) / rows.len().max(1) as f32).clamp(20.0, 30.0);
            let lp = p.with_clip_rect(inner.intersect(p.clip_rect()));
            let total = rows.len() as f32 * rh;
            let mx = (total - inner.height()).max(0.0);
            let sc = m.side_scroll[zone as usize].min(mx);
            if zone == 0 {
                if let Some(c) = d.champion {
                    p.text(
                        pos2(r.right() - 16.0, r.top() + 20.0),
                        Align2::RIGHT_CENTER,
                        clip_text(p, &format!("+ Chosen Champion {}", cd(c).full), body(11.5), r.width() - 160.0),
                        body(11.5),
                        DIM,
                    );
                }
            }
            for (k, &(c, n)) in rows.iter().enumerate() {
                let row = Rect::from_min_size(
                    pos2(inner.left(), inner.top() + k as f32 * rh - sc),
                    vec2(inner.width(), rh - 3.0),
                );
                if row.bottom() < inner.top() || row.top() > inner.bottom() {
                    continue;
                }
                let on = m.side_sel == Some((zone, c));
                let h = hov(Hit::Btn(Btn::SideCard(zone, c)));
                if h && preview.is_none() {
                    preview = Some(c);
                }
                row_box(&lp, row, on, h);
                let fs = if rh < 24.0 { 12.0 } else { 13.5 };
                lp.text(pos2(row.left() + 12.0, row.center().y), Align2::LEFT_CENTER, n.to_string(), bold(fs), GOLD2);
                lp.text(
                    pos2(row.left() + 32.0, row.center().y),
                    Align2::LEFT_CENTER,
                    clip_text(p, &cd(c).full, body(fs), row.width() - 80.0),
                    body(fs),
                    TXT,
                );
                if let Some(e) = cd(c).energy {
                    lp.text(
                        pos2(row.right() - 10.0, row.center().y),
                        Align2::RIGHT_CENTER,
                        e.to_string(),
                        body(fs - 1.0),
                        DIM,
                    );
                }
                if inner.contains(row.center()) {
                    fr.hits.push((row.intersect(inner), Hit::Btn(Btn::SideCard(zone, c)), false));
                }
            }
            fr.bscroll.push((inner, zone as usize, mx));
        }
        // preview + help + what changed
        panel(p, prev_r, 12.0, LINE);
        let pin = prev_r.shrink(16.0);
        let help = match m.side_sel {
            Some((0, c)) => format!("Out: {} · pick one to bring in", cd(c).full),
            Some((_, c)) => format!("In: {} · pick one to take out", cd(c).full),
            None => "Click a card in each list to swap".into(),
        };
        let hh = text_wrap(
            p,
            pin.min,
            pin.width(),
            &help,
            body(13.0),
            if m.side_sel.is_some() { WARN } else { DIM },
            0.0,
            pin.center(),
        );
        let mut y = pin.top() + hh + 12.0;
        if let Some(c) = preview {
            let used = card_reader_cat(
                p,
                Rect::from_min_size(
                    pos2(pin.left(), y),
                    vec2(pin.width(), (pin.bottom() - y - 120.0).clamp(220.0, 420.0)),
                ),
                c,
                None,
                rb_engine::catalog::catalog().cid(c),
                None,
            );
            y += used + 14.0;
        }
        let sw = m.swaps(you);
        if !sw.is_empty() {
            let ins: Vec<String> =
                sw.iter().filter(|x| x.1 > 0).map(|(c, n)| format!("+{n} {}", cd(*c).full)).collect();
            let outs: Vec<String> =
                sw.iter().filter(|x| x.1 < 0).map(|(c, n)| format!("−{} {}", -n, cd(*c).full)).collect();
            let h = text_wrap(
                p,
                pos2(pin.left(), y),
                pin.width(),
                &format!("In: {}", ins.join(", ")),
                body(12.5),
                OK,
                0.0,
                pin.center(),
            );
            y += h + 4.0;
            let h = text_wrap(
                p,
                pos2(pin.left(), y),
                pin.width(),
                &format!("Out: {}", outs.join(", ")),
                body(12.5),
                OPP,
                0.0,
                pin.center(),
            );
            y += h + 8.0;
        }
        let theirs_in = friend.is_some_and(|x| x.their_side.as_ref().is_some_and(|s| s.0 == m.game_no));
        let ai = match &m.ai {
            _ if friend.is_some() => {
                if theirs_in {
                    format!("{foe_name} is done sideboarding.")
                } else {
                    format!("{foe_name} is sideboarding…")
                }
            }
            None => "The AI is sideboarding…".to_string(),
            Some(a) if a.swaps > 0 => {
                format!("The AI swapped {} card{}.", a.swaps, if a.swaps == 1 { "" } else { "s" })
            }
            Some(_) => "The AI kept its list.".into(),
        };
        text_wrap(
            p,
            pos2(pin.left(), y.max(pin.bottom() - 40.0)),
            pin.width(),
            &ai,
            body(12.5),
            DIM,
            0.0,
            pin.center(),
        );
        self.draw_notices(p, full, now);
    }
}
