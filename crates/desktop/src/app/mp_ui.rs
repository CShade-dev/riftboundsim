//! Playing a friend. One app hosts (seat 0), the other joins (seat 1); see `link.rs` for the connection.
//!
//! Both apps run the same game. The host puts every move in order: its own moves it applies and
//! sends; the guest's moves it receives as proposals, checks with the rules engine, applies and
//! sends back. Each move carries a digest of the position after it; if the guest's copy ever
//! disagrees (or the guest reconnects), the host sends the game's start and every move so far and
//! the guest rebuilds it. This is trust-based: both apps hold the whole game, and only the screen
//! keeps your hand hidden.
//!
//! The match (battlefield picks, who goes first, sideboarding, Best of 3) reuses the AI match flow;
//! the other player's picks arrive as messages instead of from the AI.

use super::decks_ui::clip_text;
use super::match_ui::{AiPrep, Match};
use super::*;
use crate::link::{self, Ev, Link, Msg, Reach, WireDeck};
use rb_engine::catalog::catalog;
use rb_engine::decks::Deck;
use rb_engine::matchplay;
use rb_engine::replay::{Input, RDeck, Replay};

pub(super) struct Mp {
    pub link: Link,
    pub host: bool,
    pub code: Option<String>,
    pub peer: Option<String>,
    pub connected: bool,
    /// the connection gave up (or never got going): the reason
    pub failed: Option<String>,
    /// lost for now: the reason (the guest is retrying, the host waiting)
    pub lost: Option<String>,
    // ---- lobby
    pub my_deck: usize,
    pub my_ready: bool,
    pub their_ready: bool,
    pub bo3: bool,
    pub their_deck: Option<WireDeck>,
    // ---- the game in progress
    /// the Start message of the current game
    pub start: Option<Msg>,
    /// guest: a move is on its way to the host
    pub awaiting: bool,
    pub resyncs: u32,
    /// host: the last finished game (match and game number, Start, moves, who conceded), kept after leaving it
    /// so a guest that dropped before the end can still catch up
    pub last: Option<(u32, u32, Msg, Vec<Input>, Option<usize>)>,
    /// matches begun (the host numbers them; the guest ignores a repeated Begin)
    pub matches: u32,
    /// who conceded the game in progress
    pub conceded: Option<usize>,
    /// your own last concession, sent again on every reconnect until it's surely through (the
    /// other side ignores it unless it's for the game it's on)
    pub sent_concede: Option<Msg>,
    // ---- the other player's choices for the next game
    pub their_pick: Option<(u32, String)>,
    pub their_first: Option<(u32, usize)>,
    pub their_side: Option<(u32, WireDeck)>,
    /// the game whose sideboarded deck from them is in the match
    pub side_in: Option<u32>,
    /// this game's pick (and first-player choice) are sent
    pub sent_for: Option<u32>,
    pub side_sent_for: Option<u32>,
    // ---- chat
    pub chat: Vec<(usize, String)>,
    pub draft: String,
    pub unread: u32,
    /// leaving needs a second click
    pub leave_armed: bool,
}

/// Quick chat: (button, message).
const QUICK: [(&str, &str); 4] =
    [("GL HF", "Good luck, have fun!"), ("Thinking…", "Thinking…"), ("Nice play!", "Nice play!"), ("GG", "GG")];

// ------------------------------------------------------------------------- decks on the wire
fn key(i: usize) -> String {
    catalog().get(i).key.clone()
}
fn idx(k: &str) -> Result<usize, String> {
    catalog().by_code(k).ok_or_else(|| format!("unknown card {k}"))
}
pub(super) fn wire(d: &Deck) -> WireDeck {
    WireDeck {
        name: d.name.clone(),
        legend: d.legend.map(key).unwrap_or_default(),
        champion: d.champion.map(key).unwrap_or_default(),
        main: d.main.iter().map(|(c, n)| (key(*c), *n)).collect(),
        side: d.side.iter().map(|(c, n)| (key(*c), *n)).collect(),
        bfs: d.bfs.iter().map(|&b| key(b)).collect(),
        runes: d.runes.iter().map(|(c, n)| (key(*c), *n)).collect(),
        printings: d.codes.iter().map(|(c, p)| (key(*c), p.clone())).collect(),
    }
}
pub(super) fn unwire(w: &WireDeck) -> Result<Deck, String> {
    let pairs = |v: &Vec<(String, u32)>| -> Result<Vec<(usize, u32)>, String> {
        v.iter().map(|(k, n)| idx(k).map(|i| (i, *n))).collect()
    };
    let d = Deck {
        name: w.name.chars().filter(|c| !c.is_control()).take(60).collect(),
        legend: Some(idx(&w.legend)?),
        champion: Some(idx(&w.champion)?),
        main: pairs(&w.main)?,
        side: pairs(&w.side)?,
        bfs: w.bfs.iter().map(|k| idx(k)).collect::<Result<_, _>>()?,
        runes: pairs(&w.runes)?,
        legends: vec![],
        codes: w.printings.iter().filter_map(|(k, p)| idx(k).ok().map(|i| (i, p.clone()))).collect(),
    };
    if let Some(e) = d.validate().into_iter().find(|i| i.error) {
        return Err(format!("Their deck isn't legal: {}", e.msg));
    }
    d.playable().map_err(|e| format!("Their deck can't be played here: {e}"))?;
    Ok(d)
}
/// The same cards across main deck and sideboard: sideboarding only moves cards between them.
fn same_pool(a: &Deck, b: &Deck) -> bool {
    let all = |d: &Deck| {
        let mut v: Vec<(usize, u32)> = vec![];
        for (c, n) in d.main.iter().chain(d.side.iter()) {
            match v.iter_mut().find(|x| x.0 == *c) {
                Some(x) => x.1 += n,
                None => v.push((*c, *n)),
            }
        }
        v.sort();
        v
    };
    all(a) == all(b) && a.legend == b.legend && a.champion == b.champion && a.bfs == b.bfs
}

impl App {
    fn mp_live(&self) -> bool {
        self.mp.is_some() && self.mtch.is_some()
    }
    /// The other player's name (a friend's, or "the AI").
    pub(super) fn foe_name(&self) -> String {
        self.mp
            .as_ref()
            .and_then(|m| m.peer.clone())
            .or_else(|| self.mtch.as_ref().and_then(|m| m.league.clone()))
            .unwrap_or_else(|| "AI".into())
    }

    // ------------------------------------------------------------------ connecting
    pub(super) fn open_mp(&mut self) {
        // an AI game left behind on the menu ends here (its replay is kept)
        if self.mp.is_none() {
            if let Some(g) = self.g.take() {
                self.save_live(&g, 0.0);
            }
            self.mtch = None;
            self.seat = 0;
            self.sel = Sel::None;
            self.goldfish = None;
        }
        self.screen = Screen::Mp;
        self.overlay = None;
    }
    fn reach() -> Reach {
        if std::env::var("RB_MP_LOCAL").is_ok() {
            Reach::Local
        } else {
            Reach::Internet
        }
    }
    fn new_mp(&self, link: Link, host: bool) -> Mp {
        let my_deck = if self.library.get(self.slots[0]).is_some_and(|d| d.playable.is_ok()) {
            self.slots[0]
        } else {
            self.library.iter().position(|d| d.playable.is_ok()).unwrap_or(0)
        };
        Mp {
            link,
            host,
            code: None,
            peer: None,
            connected: false,
            failed: None,
            lost: None,
            my_deck,
            my_ready: false,
            their_ready: false,
            bo3: self.format == 1,
            their_deck: None,
            start: None,
            awaiting: false,
            resyncs: 0,
            last: None,
            matches: 0,
            conceded: None,
            sent_concede: None,
            their_pick: None,
            their_first: None,
            their_side: None,
            side_in: None,
            sent_for: None,
            side_sent_for: None,
            chat: vec![],
            draft: String::new(),
            unread: 0,
            leave_armed: false,
        }
    }
    pub(super) fn mp_host(&mut self) {
        self.mp_note = None;
        let name = link::my_name();
        let l = link::host(name, Self::reach());
        self.mp = Some(self.new_mp(l, true));
    }
    pub(super) fn mp_join(&mut self, code: String) {
        self.mp_note = None;
        let name = link::my_name();
        let l = link::join(code, name, Self::reach());
        self.mp = Some(self.new_mp(l, false));
    }
    /// Tests: two apps joined in memory.
    #[cfg(test)]
    pub(super) fn mp_with(&mut self, l: Link, host: bool) {
        self.mp = Some(self.new_mp(l, host));
    }
    pub(super) fn mp_leave(&mut self) {
        if let Some(m) = &self.mp {
            m.link.close();
        }
        if self.screen == Screen::Game {
            if let Some(g) = self.g.take() {
                self.save_live(&g, 0.0);
            }
        }
        self.mp = None;
        self.mtch = None;
        self.seat = 0;
        self.screen = Screen::Menu;
        self.overlay = None;
    }
    fn send(&self, m: Msg) {
        if let Some(mp) = &self.mp {
            mp.link.send(m);
        }
    }
    fn lobby_msg(&self) -> Option<Msg> {
        let mp = self.mp.as_ref()?;
        Some(Msg::Lobby { deck: self.library.get(mp.my_deck).map(|d| wire(&d.deck)), ready: mp.my_ready, bo3: mp.bo3 })
    }

    // ------------------------------------------------------------------ the network, every frame
    pub(super) fn poll_mp(&mut self, now: f64) {
        let Some(mp) = self.mp.as_ref() else { return };
        for e in mp.link.poll() {
            match e {
                Ev::Code(c) => {
                    if let Ok(f) = std::env::var("RB_MP_CODE_FILE") {
                        let _ = std::fs::write(f, &c);
                    }
                    if let Some(m) = self.mp.as_mut() {
                        m.code = Some(c);
                    }
                }
                Ev::Connected { name, resumed } => self.on_connected(name, resumed, now),
                Ev::Lost(why) => {
                    if let Some(m) = self.mp.as_mut() {
                        m.connected = false;
                        m.lost = Some(why);
                        m.awaiting = false;
                    }
                }
                Ev::Failed(why) => {
                    // never got going (a bad code, their app isn't hosting): back to Host / Join with the reason
                    if self.mp.as_ref().is_some_and(|m| m.peer.is_none()) {
                        if let Some(m) = &self.mp {
                            m.link.close();
                        }
                        self.mp = None;
                        self.mp_note = Some(why);
                        self.seat = 0;
                        return;
                    }
                    if let Some(m) = self.mp.as_mut() {
                        m.connected = false;
                        m.failed = Some(why);
                    }
                }
                Ev::Msg(msg) => self.on_msg(msg, now),
            }
        }
        self.mp_try_start(now);
        if let Some(g) = self.g.take() {
            self.keep_last(&g);
            self.g = Some(g);
        }
        if self.overlay == Some(Btn::Chat) {
            if let Some(m) = self.mp.as_mut() {
                m.unread = 0;
            }
        }
        self.mp_env_tick(now);
    }

    // ------------------------------------------------------------------ screenshot and test hooks (CLAUDE.md)
    /// RB_MP_HOST=1 hosts on start (RB_MP_CODE_FILE gets the code); RB_MP_JOIN=<code> joins.
    pub(super) fn mp_env_start(&mut self) {
        if std::env::var("RB_SCENE").as_deref() == Ok("mp") {
            self.open_mp();
        }
        if std::env::var("RB_MP_HOST").is_ok() {
            self.open_mp();
            self.mp_host();
        }
        if let Ok(c) = std::env::var("RB_MP_JOIN") {
            self.open_mp();
            self.mp_code = c.clone();
            self.mp_join(c);
        }
    }
    /// RB_MP_AUTO=lobby|setup|game readies up that far on its own (with RB_AUTOPLAY for the moves);
    /// RB_MP_BO3=1 makes the host pick Best of 3; RB_MP_CHAT_OPEN=1 keeps the chat open in games;
    /// RB_MP_CONCEDE=<n> concedes once the game has n moves.
    fn mp_env_tick(&mut self, now: f64) {
        let Ok(level) = std::env::var("RB_MP_AUTO") else { return };
        let lv = match level.as_str() {
            "lobby" => 1,
            "setup" => 2,
            _ => 3,
        };
        let Some(mp) = self.mp.as_ref() else { return };
        if !mp.connected {
            return;
        }
        let (host, ready, sent) = (mp.host, mp.my_ready, mp.sent_for);
        match self.screen {
            Screen::Mp if !ready && self.mtch.is_none() && now > 1.0 => {
                if host && std::env::var("RB_MP_BO3").is_ok() {
                    self.on_mp_btn(Btn::MpFormat(1), now);
                }
                self.on_mp_btn(Btn::MpReady, now);
            }
            Screen::Setup if lv >= 2 => {
                let Some(m) = self.mtch.as_mut() else { return };
                if sent == Some(m.game_no) {
                    return;
                }
                let (you, _) = (self.seat, 0);
                let o = m.options(you);
                if m.my_pick.is_none() && !o.is_empty() {
                    m.my_pick = Some(o[(now * 1000.0) as usize % o.len()]);
                }
                if m.bo3 && m.game_no > 1 && m.results.last().is_some_and(|r| r.0 != you) && m.first.is_none() {
                    m.first = Some(you);
                }
                self.mp_ready_game(now);
            }
            Screen::Sideboard if lv >= 3 => self.mp_side_done(),
            Screen::Game
                if lv >= 2
                    && std::env::var("RB_MP_CONCEDE").ok().and_then(|n| n.parse::<usize>().ok()).is_some_and(|n| {
                        self.g.as_ref().is_some_and(|g| g.winner.is_none() && g.rec.inputs().len() >= n)
                    }) =>
            {
                if let Some(mut g) = self.g.take() {
                    self.mp_concede(&mut g);
                    self.last_change = now;
                    self.g = Some(g);
                }
            }
            Screen::Game if lv >= 3 => {
                if std::env::var("RB_MP_CHAT_OPEN").is_ok() && self.overlay.is_none() {
                    self.overlay = Some(Btn::Chat);
                }
                let over = self.g.as_ref().is_some_and(|g| g.winner.is_some());
                if over && now - self.last_change > 6.0 && self.mtch.as_ref().is_some_and(|m| m.bo3 && !m.decided()) {
                    self.next_game(now);
                }
            }
            _ => {}
        }
    }

    fn on_connected(&mut self, name: String, resumed: bool, now: f64) {
        let Some(m) = self.mp.as_mut() else { return };
        m.connected = true;
        m.lost = None;
        m.failed = None;
        m.peer = Some(name.clone());
        self.seat = if m.host { 0 } else { 1 };
        let host = m.host;
        let rejoin = host && !resumed && self.mtch.is_some();
        if resumed {
            self.toast(format!("{name} is back."), OK, now);
        } else if rejoin {
            self.toast(format!("{name} rejoined. Catching their app up on the match…"), OK, now);
        } else if let Ok(t) = std::env::var("RB_MP_SAY") {
            self.mp_chat(&t, now);
        }
        // tell them where we are; the host first sends the match itself (the guest ignores a repeat)
        if let Some(l) = self.lobby_msg() {
            self.send(l);
        }
        if host {
            if let (Some(m), Some(mp)) = (self.mtch.as_ref(), self.mp.as_ref()) {
                let b = Msg::Begin {
                    n: mp.matches,
                    bo3: m.bo3,
                    host_deck: wire(&m.registered[0]),
                    guest_deck: wire(&m.registered[1]),
                    id: m.id,
                };
                self.send(b);
                // where the match stands, every time: a guest that's behind (a fresh app, or one that
                // missed the start of the next game) catches up; one that isn't ignores it
                {
                    let g = m.game_no;
                    let c = Msg::Catch {
                        match_no: mp.matches,
                        game_no: g,
                        results: m.results.iter().map(|r| (r.0, key(r.1), key(r.2))).collect(),
                        guest_deck: wire(&m.decks[1]),
                        guest_pick: mp.their_pick.as_ref().filter(|p| p.0 == g).map(|p| p.1.clone()),
                        sided: g == 1 || mp.their_side.as_ref().is_some_and(|s| s.0 == g),
                        first: m.first,
                    };
                    self.send(c);
                }
            }
        }
        self.resend_choices();
        // (even from the lobby: the other side may still be in the game you conceded)
        if let Some(c) = self.mp.as_ref().and_then(|m| m.sent_concede.clone()) {
            self.send(c);
        }
        if host && (resumed || rejoin) {
            self.send_resync();
        }
    }
    /// Guest: a fresh app rejoining mid-match takes the host's word for where the match stands.
    fn on_catch(
        &mut self,
        match_no: u32,
        game_no: u32,
        results: Vec<(usize, String, String)>,
        guest_deck: WireDeck,
        guest_pick: Option<String>,
        sided: bool,
        first: Option<usize>,
        now: f64,
    ) {
        if self.mp.as_ref().is_none_or(|m| m.host || m.matches != match_no) {
            return;
        }
        let Some(m) = self.mtch.as_mut() else { return };
        if game_no <= m.game_no {
            return;
        } // not behind
        let res: Vec<(usize, usize, usize)> =
            results.iter().filter_map(|(w, h, g)| Some((*w.min(&1), idx(g).ok()?, idx(h).ok()?))).collect();
        m.wins = [0, 0];
        for r in &res {
            m.wins[r.0] += 1;
        }
        m.used = [res.iter().map(|r| r.2).collect(), res.iter().map(|r| r.1).collect()];
        m.results = res;
        m.game_no = game_no.max(1);
        m.recorded = false;
        m.first = first;
        m.my_pick = None;
        if let Ok(d) = unwire(&guest_deck) {
            if same_pool(&d, &m.registered[1]) {
                m.decks[1] = d;
            }
        }
        let has_side = !m.decks[1].side.is_empty();
        let mut pick = None;
        // the host has this game's pick; if this app also has to choose who goes first and the host
        // doesn't have that yet, it isn't marked sent, so READY sends both again
        let must_choose = m.bo3 && m.results.last().is_some_and(|r| r.0 != 1);
        if let Some(p) = guest_pick.and_then(|p| idx(&p).ok()) {
            m.my_pick = Some(p);
            if !must_choose || first.is_some() {
                pick = Some(p);
            }
        }
        if let Some(mp) = self.mp.as_mut() {
            mp.sent_for = pick.map(|_| game_no);
            mp.side_sent_for = if sided { Some(game_no) } else { None };
        }
        self.screen = if game_no > 1 && !sided && has_side { Screen::Sideboard } else { Screen::Setup };
        // no sideboard to go through: the host still needs to hear this game's deck
        if game_no > 1 && !sided && !has_side {
            self.mp_send_deck();
        }
        self.toast(format!("Back in the match: game {game_no}."), OK, now);
    }
    /// Repeat this game's picks and sideboarding (after a reconnect; repeats are harmless).
    fn resend_choices(&mut self) {
        let (you, _) = self.seats();
        let (Some(m), Some(mp)) = (self.mtch.as_ref(), self.mp.as_ref()) else { return };
        let game = m.game_no;
        let mut out = vec![];
        if mp.side_sent_for == Some(game) {
            out.push(Msg::Deck { game, deck: wire(&m.decks[you]) });
        }
        if mp.sent_for == Some(game) {
            if let Some(b) = m.my_pick {
                out.push(Msg::Pick { game, bf: key(b) });
            }
            if let Some(f) = m.first {
                out.push(Msg::First { game, seat: f });
            }
        }
        for o in out {
            self.send(o);
        }
    }
    /// Send the game on screen, or (between games, or back in the lobby) the last one, so the guest
    /// can rebuild it. The guest ignores it unless it's the game it's on.
    fn send_resync(&mut self) {
        let Some(mp) = self.mp.as_ref() else { return };
        let r = match (&mp.start, &self.g, self.mtch.as_ref()) {
            (Some(s), Some(g), Some(m)) if self.screen == Screen::Game => {
                Some((mp.matches, m.game_no, s.clone(), g.rec.inputs().to_vec(), mp.conceded))
            }
            _ => mp.last.clone(),
        };
        if let Some((match_no, game_no, start, inputs, conceded)) = r {
            self.send(Msg::Resync { match_no, game_no, start: Box::new(start), inputs, conceded });
        }
    }
    /// Host: keep a copy of a finished game for `send_resync` (every frame, and as the game is left).
    pub(super) fn keep_last(&mut self, g: &Game) {
        let Some(mp) = self.mp.as_mut() else { return };
        if !mp.host || self.screen != Screen::Game {
            return;
        }
        let (Some(m), Some(s)) = (&self.mtch, &mp.start) else { return };
        if g.winner.is_none() {
            return;
        }
        let n = g.rec.inputs().len();
        if mp
            .last
            .as_ref()
            .is_some_and(|l| l.0 == mp.matches && l.1 == m.game_no && l.3.len() == n && l.4 == mp.conceded)
        {
            return;
        }
        mp.last = Some((mp.matches, m.game_no, s.clone(), g.rec.inputs().to_vec(), mp.conceded));
    }

    fn on_msg(&mut self, msg: Msg, now: f64) {
        // the host turned out to be hosting a free-for-all or 2v2 table
        let msg = match msg {
            Msg::Party(pm) => return self.party_adopt(pm, now),
            m => m,
        };
        let (you, foe) = self.seats();
        let host = self.mp.as_ref().is_some_and(|m| m.host);
        let game_no = self.mtch.as_ref().map_or(0, |m| m.game_no);
        match msg {
            Msg::Party(_) => {}
            Msg::Lobby { deck, ready, bo3 } => {
                if let Some(m) = self.mp.as_mut() {
                    m.their_deck = deck;
                    m.their_ready = ready;
                    if !m.host {
                        m.bo3 = bo3;
                    }
                }
            }
            Msg::Begin { n, bo3, host_deck, guest_deck, id } => {
                // a repeat (sent again after a reconnect) or a match this app already left
                if host || self.mtch.is_some() || self.mp.as_ref().is_none_or(|m| n <= m.matches) {
                    return;
                }
                match (unwire(&host_deck), unwire(&guest_deck)) {
                    (Ok(h), Ok(gd)) => {
                        if let Some(m) = self.mp.as_mut() {
                            m.bo3 = bo3;
                            m.matches = n;
                        }
                        self.mp_begin([h, gd], bo3, id);
                    }
                    (Err(e), _) | (_, Err(e)) => self.toast(e, OPP, now),
                }
            }
            Msg::Deck { game, deck } => {
                if let Some(m) = self.mp.as_mut() {
                    m.their_side = Some((game, deck));
                }
            }
            Msg::Catch { match_no, game_no: gn, results, guest_deck, guest_pick, sided, first } => {
                if !host {
                    self.on_catch(match_no, gn, results, guest_deck, guest_pick, sided, first, now);
                }
            }
            Msg::Pick { game, bf } => {
                if let Some(m) = self.mp.as_mut() {
                    m.their_pick = Some((game, bf));
                }
            }
            Msg::First { game, seat } => {
                if let Some(m) = self.mp.as_mut() {
                    m.their_first = Some((game, seat.min(1)));
                }
            }
            Msg::Start { .. } => {
                if !host {
                    self.mp_launch(msg, vec![], now);
                }
            }
            Msg::Propose { game, input } => {
                if !host || game != game_no || self.screen != Screen::Game {
                    return;
                }
                if self.g.as_ref().is_none_or(|g| g.winner.is_some()) {
                    return;
                }
                if input.player() != foe {
                    self.send(Msg::Reject { reason: "That move isn't yours to make.".into() });
                    return;
                }
                let Some(mut g) = self.g.take() else { return };
                let before = g.rec.inputs().len();
                let r = Replay::apply(&mut g, &input);
                if g.rec.inputs().len() > before {
                    self.broadcast(&g, input);
                    self.changed(&mut g, now);
                } else if let Err(e) = r {
                    self.send(Msg::Reject { reason: e });
                }
                self.g = Some(g);
            }
            Msg::Input { game, n, input, hash } => {
                if host || game != game_no || self.screen != Screen::Game {
                    return;
                }
                // a conceded game is over here even if the host's last moves are still arriving
                if self.mp.as_ref().is_some_and(|m| m.conceded.is_some()) {
                    return;
                }
                let Some(mut g) = self.g.take() else { return };
                let have = g.rec.inputs().len() as u32;
                if n > have {
                    if n != have + 1 {
                        self.send(Msg::NeedResync);
                    } else {
                        let _ = Replay::apply(&mut g, &input);
                        if let Some(m) = self.mp.as_mut() {
                            m.awaiting = false;
                        }
                        if g.state_hash() != hash {
                            self.send(Msg::NeedResync);
                        }
                        self.changed(&mut g, now);
                    }
                }
                self.g = Some(g);
            }
            Msg::Reject { reason } => {
                if let Some(m) = self.mp.as_mut() {
                    m.awaiting = false;
                }
                // in the lobby it's about your deck: un-ready so you can pick another
                if self.screen == Screen::Mp && self.mtch.is_none() {
                    if let Some(m) = self.mp.as_mut() {
                        m.my_ready = false;
                    }
                    if let Some(l) = self.lobby_msg() {
                        self.send(l);
                    }
                }
                self.toast(reason, OPP, now);
            }
            Msg::NeedResync => {
                if host {
                    self.send_resync();
                }
            }
            Msg::Resync { match_no, game_no: gn, start, inputs, conceded } => {
                // only the game this app is on: each app keeps its own match score from the games it saw
                // finish, and a guest that has moved on (or back to the lobby) stays where it is
                if host
                    || self.mtch.as_ref().is_none_or(|m| m.game_no != gn)
                    || self.mp.as_ref().is_none_or(|m| m.matches != match_no)
                {
                    return;
                }
                if let Some(m) = self.mp.as_mut() {
                    m.resyncs += 1;
                }
                // its own concession of this same game stands
                let same_game = matches!((self.mp.as_ref().and_then(|m| m.start.as_ref()), start.as_ref()), (Some(Msg::Start { game: a, seed: b, .. }), Msg::Start { game: c, seed: d, .. }) if a == c && b == d);
                let mine = if same_game { self.mp.as_ref().and_then(|m| m.conceded) } else { None };
                self.mp_launch(*start, inputs, now);
                if let Some(l) = conceded.or(mine) {
                    self.end_conceded(l);
                }
                self.reconcile_result();
            }
            Msg::Chat { text } => {
                let t = link::clean_chat(&text);
                if t.is_empty() {
                    return;
                }
                let name = self.foe_name();
                if let Some(m) = self.mp.as_mut() {
                    m.chat.push((foe, t.clone()));
                    if m.chat.len() > 300 {
                        m.chat.drain(..100);
                    }
                    if self.overlay != Some(Btn::Chat) {
                        m.unread += 1;
                    }
                }
                self.toast(format!("{name}: {t}"), GOLD2, now);
            }
            Msg::Concede { match_no, game, loser } => {
                if game != game_no
                    || self.screen != Screen::Game
                    || self.mp.as_ref().is_none_or(|m| m.matches != match_no)
                {
                    return;
                }
                let loser = loser.min(1);
                if host {
                    // the host's word settles it: the first concession it saw stands, and the guest hears which
                    let first = self.mp.as_ref().and_then(|m| m.conceded);
                    let over = self.g.as_ref().is_some_and(|g| g.winner.is_some());
                    match first {
                        Some(l) => self.send(Msg::Concede { match_no, game, loser: l }),
                        // already won on the board (their last move landed before their concession): that result stands
                        None if over => self.send_resync(),
                        None => {
                            self.end_conceded(loser);
                            self.send(Msg::Concede { match_no, game, loser });
                        }
                    }
                } else {
                    self.settle_conceded(loser);
                }
                let _ = (you, foe);
            }
            Msg::Hello { .. } | Msg::Welcome { .. } | Msg::Refuse { .. } | Msg::Ping | Msg::Bye => {}
        }
    }

    // ------------------------------------------------------------------ the match
    /// Both decks are settled: the match starts at the battlefield pick.
    fn mp_begin(&mut self, decks: [Deck; 2], bo3: bool, id: u64) {
        let (you, _) = self.seats();
        let my_lib = self.mp.as_ref().map_or(0, |m| m.my_deck);
        let m = Match {
            id: if id != 0 { id } else { super::match_ui::match_id() },
            bo3,
            game_no: 1,
            wins: [0; 2],
            results: vec![],
            registered: decks.clone(),
            decks,
            lib: [my_lib; 2],
            used: [vec![], vec![]],
            seen: vec![],
            seen_bfs: vec![],
            my_pick: None,
            first: None,
            ai_job: None,
            ai: None,
            side_sel: None,
            side_scroll: [0.0; 2],
            meta_note: None,
            recorded: false,
            league: None,
            bf_left: vec![],
        };
        self.mtch = Some(m);
        // readiness is spent: going back to the lobby later asks for it again
        if let Some(mp) = self.mp.as_mut() {
            mp.sent_for = None;
            mp.side_sent_for = None;
            mp.their_pick = None;
            mp.their_first = None;
            mp.their_side = None;
            mp.side_in = None;
            mp.start = None;
            mp.my_ready = false;
            mp.their_ready = false;
            mp.leave_armed = false;
        }
        let o = self.mtch.as_ref().map(|m| m.options(you)).unwrap_or_default();
        if o.len() == 1 {
            if let Some(m) = self.mtch.as_mut() {
                m.my_pick = Some(o[0]);
            }
        }
        self.screen = Screen::Setup;
    }
    /// Host: everyone's ready in the lobby.
    fn mp_try_begin(&mut self, now: f64) {
        let Some(mp) = self.mp.as_ref() else { return };
        if !mp.host || !mp.connected || self.mtch.is_some() || !(mp.my_ready && mp.their_ready) {
            return;
        }
        let Some(mine) = self.library.get(mp.my_deck).map(|d| d.deck.clone()) else { return };
        let theirs = match mp.their_deck.as_ref().map(unwire) {
            Some(Ok(d)) => d,
            Some(Err(e)) => {
                // both sides hear why: they pick another deck, the host readies again
                if let Some(m) = self.mp.as_mut() {
                    m.my_ready = false;
                }
                self.send(Msg::Reject { reason: e.replace("Their deck", "Your deck") + " Pick another deck." });
                if let Some(l) = self.lobby_msg() {
                    self.send(l);
                }
                self.toast(e, OPP, now);
                return;
            }
            None => return,
        };
        let bo3 = mp.bo3;
        let n = mp.matches + 1;
        if let Some(m) = self.mp.as_mut() {
            m.matches = n;
        }
        let id = super::match_ui::match_id();
        self.send(Msg::Begin { n, bo3, host_deck: wire(&mine), guest_deck: wire(&theirs), id });
        self.mp_begin([mine, theirs], bo3, id);
    }
    /// Your battlefield (and, if you lost the last game, who goes first) for this game.
    pub(super) fn mp_ready_game(&mut self, now: f64) {
        let Some(m) = self.mtch.as_ref() else { return };
        let Some(b) = m.my_pick else {
            self.toast("Pick a battlefield first.".into(), WARN, now);
            return;
        };
        let game = m.game_no;
        let i_choose = m.bo3 && game > 1 && m.results.last().is_some_and(|r| r.0 != self.seat);
        if i_choose && m.first.is_none() {
            self.toast("Choose who goes first.".into(), WARN, now);
            return;
        }
        let first = m.first;
        self.send(Msg::Pick { game, bf: key(b) });
        if i_choose {
            if let Some(f) = first {
                self.send(Msg::First { game, seat: f });
            }
        }
        if let Some(mp) = self.mp.as_mut() {
            mp.sent_for = Some(game);
        }
    }
    /// Sideboarding done: send the deck for this game.
    pub(super) fn mp_side_done(&mut self) {
        self.mp_send_deck();
        self.screen = Screen::Setup;
    }
    /// Your deck for this game (sent even without a sideboard, so the host knows you're set).
    pub(super) fn mp_send_deck(&mut self) {
        let (you, _) = self.seats();
        let Some(m) = self.mtch.as_ref() else { return };
        let (game, deck) = (m.game_no, wire(&m.decks[you]));
        self.send(Msg::Deck { game, deck });
        if let Some(mp) = self.mp.as_mut() {
            mp.side_sent_for = Some(game);
        }
    }
    /// Pick up the other player's choices; the host starts the game once everything's in.
    fn mp_try_start(&mut self, now: f64) {
        let (_, foe) = self.seats();
        self.mp_try_begin(now);
        let (Some(m), Some(mp)) = (self.mtch.as_mut(), self.mp.as_mut()) else { return };
        let game = m.game_no;
        // their sideboarded deck for this game
        if let Some((g, w)) = &mp.their_side {
            if *g == game && game > 1 && mp.side_in != Some(game) {
                mp.side_in = Some(game);
                match unwire(w) {
                    Ok(d) if same_pool(&d, &m.registered[foe]) => {
                        m.decks[foe] = d;
                        m.ai = None;
                    }
                    _ => {}
                }
            }
        }
        let side_ok = game == 1 || mp.their_side.as_ref().is_some_and(|x| x.0 == game);
        if let Some((g, bf)) = &mp.their_pick {
            if *g == game && side_ok {
                if let Ok(b) = idx(bf) {
                    if m.ai.as_ref().is_none_or(|a| a.bf != b)
                        && (m.options(foe).contains(&b) || m.decks[foe].bfs.contains(&b))
                    {
                        let swaps = m.swaps(foe).iter().map(|x| x.1.max(0) as usize).sum();
                        m.ai = Some(AiPrep { deck: m.decks[foe].clone(), swaps, bf: b });
                    }
                }
            }
        }
        if let Some((g, s)) = mp.their_first {
            if g == game && m.first.is_none() {
                m.first = Some(s);
            }
        }
        if !mp.host || self.screen != Screen::Setup || mp.sent_for != Some(game) {
            return;
        }
        let (Some(mine), Some(theirs)) = (m.my_pick, m.ai.as_ref().map(|a| a.bf)) else { return };
        // game 1: a coin flip; later games: whoever lost chose (the guest's choice arrives as First)
        let first = match m.first {
            Some(f) => f,
            None if game == 1 => (iroh_seed() >> 7) as usize & 1,
            None => return,
        };
        let (Ok(hl), Ok(gl)) = (m.decks[0].playable(), m.decks[1].playable()) else { return };
        let (hb, gb) = if self.seat == 0 { (mine, theirs) } else { (theirs, mine) };
        let (Some(hb), Some(gb)) = (catalog().cid(hb), catalog().cid(gb)) else { return };
        let seed = iroh_seed();
        let decks = [RDeck::of(&matchplay::with_bf(&hl, hb)), RDeck::of(&matchplay::with_bf(&gl, gb))];
        let start = Msg::Start { game, seed, first, decks };
        self.send(start.clone());
        self.mp_launch(start, vec![], now);
    }

    /// Build the game from the host's Start (and any moves so far, after a reconnect).
    fn mp_launch(&mut self, start: Msg, inputs: Vec<Input>, now: f64) {
        let (you, foe) = self.seats();
        let Msg::Start { game, seed, first, decks } = &start else { return };
        // the same game again (a resync) replaces the copy on screen; a new game saves the last one
        let same = matches!((self.mp.as_ref().and_then(|x| x.start.as_ref()), &start), (Some(Msg::Start { game: a, seed: b, .. }), Msg::Start { game: c, seed: d, .. }) if a == c && b == d);
        // a resynced game keeps its replay (same file); one already saved isn't saved twice
        if std::env::var("DBG_MP").is_ok() {
            eprintln!(
                "DBG seat {} launch game {game} same {same} inputs {} recorded {:?} screen {:?}",
                self.seat,
                inputs.len(),
                self.mtch.as_ref().map(|m| m.recorded),
                self.screen
            );
        }
        let (keep_when, record) =
            if same { (self.live.as_ref().map(|l| l.when), self.live.is_some()) } else { (None, true) };
        let (Ok(l0), Ok(l1)) = (decks[0].list(), decks[1].list()) else {
            self.toast("Couldn't read the game's decks.".into(), OPP, now);
            return;
        };
        let peer = self.foe_name();
        let names: [&str; 2] = if you == 0 { ["You", &peer] } else { [&peer, "You"] };
        let mut g = Game::with_decks([l0.clone(), l1.clone()], names, *seed, Some(*first));
        g.players[0].human = true;
        g.players[1].human = true;
        g.rec.start();
        for i in &inputs {
            let _ = Replay::apply(&mut g, i);
        }
        // the match's view of this game
        if let Some(m) = self.mtch.as_mut() {
            m.game_no = *game;
            m.first = Some(*first);
            let bf = |l: &DeckList| l.bfs.first().map(|c| c.idx()).unwrap_or(0);
            m.my_pick = Some(bf(if you == 0 { &l0 } else { &l1 }));
            let theirs = bf(if foe == 0 { &l0 } else { &l1 });
            if m.ai.as_ref().is_none_or(|a| a.bf != theirs) {
                m.ai = Some(AiPrep { deck: m.decks[foe].clone(), swaps: 0, bf: theirs });
            }
            if !same {
                m.recorded = m.results.len() as u32 >= *game;
            }
        }
        let mut rep =
            Replay::new(&[l0, l1], names, *seed, Some(*first), keep_when.unwrap_or_else(crate::replays::now_secs));
        let bo3 = self.mtch.as_ref().is_some_and(|m| m.bo3);
        rep.label =
            format!("vs {peer} · {}", if bo3 { format!("Best of 3, game {game}") } else { "Single game".into() });
        rep.seat = you;
        rep.humans = Some(vec![true, true]);
        if let Some(m) = &self.mtch {
            rep.match_id = m.id;
        }
        if let Some(m) = &self.mtch {
            rep.printings =
                [0, 1].map(|k| m.decks[k].codes.iter().map(|(&i, c)| (key(i), c.clone())).collect()).to_vec();
        }
        let cat = catalog();
        if let Some(m) = &self.mtch {
            crate::art::set_printings([0, 1].iter().flat_map(|&k| {
                m.decks[k].codes.iter().filter_map(|(&i, c)| cat.cid(i).map(|id| (id, c.clone()))).collect::<Vec<_>>()
            }));
        }
        if same {
            self.g = None;
            self.live = None;
        } else if let (Some(old), true) = (self.g.take(), self.live.is_some()) {
            self.save_live(&old, now);
        }
        if let Some(mp) = self.mp.as_mut() {
            mp.start = Some(start.clone());
            mp.awaiting = false;
            mp.leave_armed = false;
            if !same {
                mp.conceded = None;
            }
        }
        self.last_log_n = g.log_n;
        self.last_fx = g.fx_n;
        self.toasts.clear();
        self.floats.clear();
        self.ghosts.clear();
        self.pops.clear();
        self.sel = Sel::None;
        self.pick.clear();
        self.prompt_key = None;
        if inputs.is_empty() {
            if let Some(m) = &self.mtch {
                if let (Some(a), Some(b)) = (m.my_pick, m.ai.as_ref().map(|a| a.bf)) {
                    let head = if bo3 {
                        format!("Game {game} · you {}–{} {peer} · ", m.wins[you], m.wins[foe])
                    } else {
                        String::new()
                    };
                    self.toast(
                        format!(
                            "{head}Battlefields: yours {} · {peer}'s {}",
                            catalog().get(a).full,
                            catalog().get(b).full
                        ),
                        GOLD2,
                        now,
                    );
                }
            }
            self.toast(
                if *first == you {
                    "You go first.".into()
                } else {
                    format!("{peer} goes first. You channel an extra rune on turn 1.")
                },
                ME,
                now,
            );
        } else {
            self.toast("Back in sync.".into(), OK, now);
        }
        self.set_names(&g);
        self.live = if record { Some(rep) } else { None };
        self.g = Some(g);
        self.thinking = None;
        self.screen = Screen::Game;
        self.last_change = now;
        self.overlay = None;
        self.goldfish = None;
    }

    /// The host sends a move it applied, with the position's digest.
    fn broadcast(&self, g: &Game, input: Input) {
        let game = self.mtch.as_ref().map_or(0, |m| m.game_no);
        self.send(Msg::Input { game, n: g.rec.inputs().len() as u32, input, hash: g.state_hash() });
    }
    /// Every move you make goes through here. Against the AI it's applied; with a friend the host
    /// applies and sends it, the guest checks it on a copy and asks the host.
    pub(super) fn submit(&mut self, g: &mut Game, input: Input) -> Result<(), String> {
        if self.table_game() && self.screen == Screen::Game {
            // a table game: a friend's moves go to the host; the host (or a table against the AI) applies and sends
            let now = self.last_change;
            if self.party_propose(g, &input, now) {
                return Ok(());
            }
            let before = g.rec.inputs().len();
            let r = Replay::apply(g, &input);
            if g.rec.inputs().len() > before {
                let new = g.rec.inputs()[before..].to_vec();
                self.party_broadcast(g, &new);
            }
            return r;
        }
        if !self.mp_live() || self.screen != Screen::Game {
            return Replay::apply(g, &input);
        }
        let mp = self.mp.as_ref().unwrap();
        if !mp.connected {
            return Err(format!("Not connected: waiting for {} to come back.", self.foe_name()));
        }
        if mp.host {
            let before = g.rec.inputs().len();
            let r = Replay::apply(g, &input);
            if g.rec.inputs().len() > before {
                self.broadcast(g, input);
            }
            r
        } else {
            if mp.awaiting {
                return Err("Still sending your last move…".into());
            }
            let mut t = g.clone();
            Replay::apply(&mut t, &input)?;
            let game = self.mtch.as_ref().map_or(0, |m| m.game_no);
            self.send(Msg::Propose { game, input });
            if let Some(m) = self.mp.as_mut() {
                m.awaiting = true;
            }
            Ok(())
        }
    }
    /// With a friend there's no AI to run: just pass for you when there's nothing to answer with.
    pub(super) fn mp_tick(&mut self, g: &mut Game, now: f64) {
        let (you, _) = self.seats();
        if g.winner.is_some() || self.mp.as_ref().is_none_or(|m| m.awaiting || !m.connected) {
            return;
        }
        if std::env::var("RB_AUTOPLAY").is_ok() && now - self.last_change > 0.7 {
            if let Some(i) = auto_input(g, you) {
                let _ = self.submit(g, i);
                self.changed(g, now);
            }
            return;
        }
        let since = now - self.last_change;
        if g.pending.is_none()
            && g.priority == Some(you)
            && (!g.chain.is_empty() || g.showdown.is_some())
            && !self.should_stop(g)
            && since > 0.3
        {
            let _ = self.submit(g, Input::Act { p: you, a: Action::Pass });
            self.changed(g, now);
        }
    }
    /// Concede the game in progress.
    pub(super) fn mp_concede(&mut self, g: &mut Game) {
        let (you, _) = self.seats();
        if g.winner.is_some() {
            return;
        }
        let game = self.mtch.as_ref().map_or(0, |m| m.game_no);
        let c = Msg::Concede { match_no: self.mp.as_ref().map_or(0, |m| m.matches), game, loser: you };
        self.send(c.clone());
        if let Some(m) = self.mp.as_mut() {
            m.sent_concede = Some(c);
        }
        if let Some(m) = self.mp.as_mut() {
            m.conceded = Some(you);
            m.awaiting = false;
        }
        Self::concede_in(g, you, "You conceded".into());
    }
    fn concede_in(g: &mut Game, loser: usize, why: String) {
        if g.winner.is_none() {
            g.winner = Some(1 - loser);
            g.win_reason = why;
            g.pending = None;
        }
    }
    /// Guest: the host says `loser` conceded. If both conceded at once and this app had the other
    /// result, it takes the host's (and fixes the match score if the game was already counted).
    fn settle_conceded(&mut self, loser: usize) {
        let (you, _) = self.seats();
        let name = self.foe_name();
        let Some(g) = self.g.as_mut() else { return };
        let w = 1 - loser;
        if g.winner == Some(w) {
            if let Some(m) = self.mp.as_mut() {
                m.conceded = Some(loser);
            }
            return;
        }
        if g.winner.is_none() {
            return self.end_conceded(loser);
        }
        // a different winner here: only ever from this app's own concession crossing the host's
        if self.mp.as_ref().is_none_or(|m| m.conceded != Some(1 - loser)) {
            return;
        }
        let old = 1 - w;
        g.winner = Some(w);
        g.win_reason = if loser == you { "You conceded".into() } else { format!("{name} conceded") };
        if let Some(m) = self.mp.as_mut() {
            m.conceded = Some(loser);
            m.sent_concede = None;
        }
        let _ = old;
        self.reconcile_result();
    }
    /// Guest: if this game was already counted with another winner than the one on screen now (a
    /// concession that crossed the host's result), count it the host's way.
    fn reconcile_result(&mut self) {
        let (Some(g), Some(m)) = (self.g.as_ref(), self.mtch.as_mut()) else { return };
        let Some(w) = g.winner else { return };
        if !m.recorded || m.results.len() as u32 != m.game_no {
            return;
        }
        if let Some(r) = m.results.last_mut() {
            if r.0 != w {
                let old = r.0;
                r.0 = w;
                m.wins[old] -= 1;
                m.wins[w] += 1;
            }
        }
    }
    /// `loser` conceded the game on screen.
    fn end_conceded(&mut self, loser: usize) {
        let (you, _) = self.seats();
        let why = if loser == you { "You conceded".to_string() } else { format!("{} conceded", self.foe_name()) };
        if let Some(m) = self.mp.as_mut() {
            m.conceded = Some(loser);
            m.awaiting = false;
        }
        if let Some(g) = self.g.as_mut() {
            Self::concede_in(g, loser, why);
        }
    }
    pub(super) fn mp_chat(&mut self, text: &str, now: f64) {
        let (you, _) = self.seats();
        let t = link::clean_chat(text);
        if t.is_empty() {
            return;
        }
        self.send(Msg::Chat { text: t.clone() });
        if let Some(m) = self.mp.as_mut() {
            m.chat.push((you, t));
            if m.chat.len() > 300 {
                m.chat.drain(..100);
            }
            m.draft.clear();
        }
        let _ = now;
    }

    pub(super) fn on_mp_btn(&mut self, b: Btn, now: f64) {
        match b {
            Btn::Mp => self.open_mp(),
            Btn::MpHost => {
                if self.mp.is_none() {
                    self.mp_host();
                }
            }
            Btn::MpJoin => {
                let code = self.mp_code.trim().to_string();
                if code.is_empty() {
                    self.toast("Paste your friend's code first.".into(), WARN, now);
                    return;
                }
                if self.mp.is_none() {
                    self.mp_join(code);
                }
            }
            Btn::MpDeck(d) => {
                let n = self.library.len();
                if n == 0 {
                    return;
                }
                let Some(m) = self.mp.as_mut() else { return };
                if m.my_ready {
                    return;
                }
                for _ in 0..n {
                    m.my_deck = (m.my_deck as i64 + d as i64).rem_euclid(n as i64) as usize;
                    if self.library[m.my_deck].playable.is_ok() {
                        break;
                    }
                }
                if let Some(l) = self.lobby_msg() {
                    self.send(l);
                }
            }
            Btn::MpFormat(f) => {
                if let Some(m) = self.mp.as_mut() {
                    if m.host && !m.my_ready {
                        m.bo3 = f == 1;
                    }
                }
                if let Some(l) = self.lobby_msg() {
                    self.send(l);
                }
            }
            Btn::MpReady => {
                if let Some(m) = self.mp.as_mut() {
                    if m.connected {
                        m.my_ready = !m.my_ready;
                    }
                }
                if let Some(l) = self.lobby_msg() {
                    self.send(l);
                }
            }
            Btn::MpLeave => {
                let armed = self.mp.as_ref().is_some_and(|m| m.leave_armed || !m.connected || self.mtch.is_none());
                if armed {
                    self.mp_leave();
                } else if let Some(m) = self.mp.as_mut() {
                    m.leave_armed = true;
                }
            }
            Btn::MpLobby => {
                self.mtch = None;
                // (their readiness stands: they may already be back in the lobby and ready)
                if let Some(m) = self.mp.as_mut() {
                    m.my_ready = false;
                    m.start = None;
                }
                if let Some(l) = self.lobby_msg() {
                    self.send(l);
                }
                self.screen = Screen::Mp;
            }
            Btn::Chat => {
                self.overlay = if self.overlay == Some(Btn::Chat) { None } else { Some(Btn::Chat) };
                if let Some(m) = self.mp.as_mut() {
                    m.unread = 0;
                }
            }
            Btn::ChatQuick(i) => self.mp_chat(QUICK[(i as usize).min(QUICK.len() - 1)].1, now),
            Btn::ChatSend => {
                let t = self.mp.as_ref().map(|m| m.draft.clone()).unwrap_or_default();
                self.mp_chat(&t, now);
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ drawing
    /// The lobby: host or join, then decks, format and ready.
    pub(super) fn draw_mp(&self, p: &Painter, full: Rect, now: f64, fr: &mut Frame) {
        if self.form.phone() {
            return self.draw_mp_phone(p, full, now, fr);
        }
        let hov = |h: Hit| self.cur_hover == Some(h);
        let leaving = self.mp.as_ref().is_some_and(|m| m.leave_armed);
        let Some(mp) = &self.mp else {
            // not connected: a page in the Play a Friend section. Host or join, and how it works.
            use super::shell::MARGIN;
            let w = (full.width() - MARGIN * 2.0).min(1100.0);
            let x0 = full.center().x - w / 2.0;
            let (hrow, _) = self.page_head(
                p,
                x0,
                x0 + w,
                full.top(),
                None,
                "Play a Friend",
                "Encrypted, direct connection · no ports to open",
                fr,
            );
            let top = hrow.bottom();
            let half = (w - 16.0) / 2.0;
            let h = 248.0;
            for (k, (title_s, body_t)) in [
                ("Host a Game", "Start a game and send your friend the code it gives you."),
                ("Join a Game", "Paste the code your friend sent you."),
            ]
            .iter()
            .enumerate()
            {
                let r = Rect::from_min_size(pos2(x0 + k as f32 * (half + 16.0), top), vec2(half, h));
                panel(p, r, 3.0, LINE);
                label(
                    p,
                    pos2(r.left() + 28.0, r.top() + 30.0),
                    Align2::LEFT_CENTER,
                    if k == 0 { "Step 1 · you" } else { "Step 2 · your friend" },
                    10.5,
                    DIM,
                );
                text_rot(
                    p,
                    pos2(r.left() + 28.0, r.top() + 58.0),
                    Align2::LEFT_CENTER,
                    title_s,
                    display(22.0),
                    GOLD2,
                    0.0,
                );
                text_wrap(
                    p,
                    pos2(r.left() + 28.0, r.top() + 82.0),
                    r.width() - 56.0,
                    body_t,
                    body(14.0),
                    TXT,
                    0.0,
                    r.center(),
                );
                if k == 0 {
                    let b = Rect::from_min_size(pos2(r.left() + 28.0, r.bottom() - 72.0), vec2(r.width() - 56.0, 48.0));
                    button_look(p, b, "Host a Game", accent(), ON_ACCENT, hov(Hit::Btn(Btn::MpHost)), true, 0.0);
                    fr.hits.push((b, Hit::Btn(Btn::MpHost), false));
                } else {
                    let tb = Rect::from_min_size(pos2(r.left() + 28.0, r.top() + 112.0), vec2(r.width() - 56.0, 40.0));
                    field(p, tb);
                    fr.mp_box = Some(tb);
                    if let Some(n) = &self.mp_note {
                        text_wrap(
                            p,
                            pos2(tb.left(), tb.bottom() + 8.0),
                            tb.width(),
                            n,
                            body(13.0),
                            OPP,
                            0.0,
                            r.center(),
                        );
                    }
                    let b = Rect::from_min_size(pos2(r.left() + 28.0, r.bottom() - 72.0), vec2(r.width() - 56.0, 48.0));
                    let ok = !self.mp_code.trim().is_empty();
                    button_look(p, b, "Join", slate(), if ok { TXT } else { DIM }, hov(Hit::Btn(Btn::MpJoin)), ok, 0.0);
                    if ok {
                        fr.hits.push((b, Hit::Btn(Btn::MpJoin), false));
                    }
                }
            }
            // how a game with a friend goes, start to finish
            let hy = top + h + 28.0;
            if hy + 120.0 < full.bottom() - MARGIN {
                label(p, pos2(x0, hy), Align2::LEFT_CENTER, "How it works", 10.5, DIM);
                let steps = [
                    ("Share the code", "The host copies the code and sends it any way you like: chat, text, email."),
                    (
                        "Choose decks",
                        "Each of you picks a deck from your own library and agrees the format: one game or Best of 3.",
                    ),
                    (
                        "Ready up and play",
                        "When you're both ready the game starts. Chat and quick messages stay open the whole time.",
                    ),
                ];
                let sw = (w - 16.0 * 2.0) / 3.0;
                for (j, (t, d)) in steps.iter().enumerate() {
                    let r = Rect::from_min_size(pos2(x0 + j as f32 * (sw + 16.0), hy + 16.0), vec2(sw, 104.0));
                    tile(p, r);
                    let c = pos2(r.left() + 26.0, r.top() + 28.0);
                    p.circle_stroke(c, 13.0, Stroke::new(1.2, GOLD_DK));
                    text_rot(p, c, Align2::CENTER_CENTER, &(j + 1).to_string(), figure(13.0), GOLD2, 0.0);
                    text_rot(p, pos2(r.left() + 50.0, c.y), Align2::LEFT_CENTER, t, bold(15.0), TXT, 0.0);
                    text_wrap(
                        p,
                        pos2(r.left() + 16.0, r.top() + 52.0),
                        r.width() - 32.0,
                        d,
                        body(13.0),
                        DIM,
                        0.0,
                        r.center(),
                    );
                }
            }
            self.draw_notices(p, full, now);
            return;
        };
        let bar = Rect::from_min_size(full.min, vec2(full.width(), 70.0));
        let back = Rect::from_min_size(bar.min + vec2(20.0, 17.0), vec2(96.0, 36.0));
        button_look(
            p,
            back,
            if leaving { "Leave?" } else { "Leave" },
            if leaving { red() } else { slate() },
            TXT,
            hov(Hit::Btn(Btn::MpLeave)),
            true,
            0.0,
        );
        fr.hits.push((back, Hit::Btn(Btn::MpLeave), false));
        let tr = text_rot(
            p,
            pos2(back.right() + 22.0, bar.center().y),
            Align2::LEFT_CENTER,
            "Play a Friend",
            display(30.0),
            GOLD2,
            0.0,
        );
        fr.tip(tr, "Encrypted, direct connection. No ports to open: just share the code.");
        let w = (full.width() - 96.0).min(1100.0);
        let x0 = full.center().x - w / 2.0;
        let top = bar.bottom() + 16.0;
        // ---- connection status
        let st = Rect::from_min_size(pos2(x0, top), vec2(w, if mp.host { 120.0 } else { 78.0 }));
        panel(p, st, 3.0, GOLD_DK);
        let (msg, col) = if let Some(f) = &mp.failed {
            (f.clone(), OPP)
        } else if let Some(l) = &mp.lost {
            (
                if mp.host && l == link::LEFT {
                    format!(
                        "{} left. They can come back with the same code while you keep this screen open.",
                        self.foe_name()
                    )
                } else if mp.host {
                    format!("{} disconnected ({l}). Waiting for them to come back with the same code…", self.foe_name())
                } else {
                    format!("Connection lost ({l}). Reconnecting…")
                },
                WARN,
            )
        } else if mp.connected {
            (format!("Connected to {}.", mp.peer.clone().unwrap_or_default()), OK)
        } else if mp.host {
            (if mp.code.is_some() { "Waiting for your friend to join…".into() } else { "Starting up…".into() }, WARN)
        } else {
            ("Connecting…".into(), WARN)
        };
        let dots =
            if !mp.connected && mp.failed.is_none() { [".", "..", "..."][((now * 2.0) as usize) % 3] } else { "" };
        label(
            p,
            pos2(st.left() + 28.0, st.top() + 26.0),
            Align2::LEFT_CENTER,
            if mp.host { "Hosting" } else { "Joining" },
            11.0,
            DIM,
        );
        let msg = if dots.is_empty() { msg } else { msg.trim_end_matches('…').to_string() };
        text_wrap(
            p,
            pos2(st.left() + 28.0, st.top() + 44.0),
            st.width() - 56.0,
            &format!("{msg}{dots}"),
            bold(15.0),
            col,
            0.0,
            st.center(),
        );
        if mp.host {
            if let Some(c) = &mp.code {
                let cb =
                    Rect::from_min_size(pos2(st.left() + 28.0, st.bottom() - 46.0), vec2(st.width() - 230.0, 34.0));
                p.rect_filled(cb, 2.0, Color32::from_rgb(15, 16, 19));
                text_rot(
                    p,
                    pos2(cb.left() + 12.0, cb.center().y),
                    Align2::LEFT_CENTER,
                    &clip_text(p, c, egui::FontId::monospace(12.0), cb.width() - 24.0),
                    egui::FontId::monospace(12.0),
                    TXT,
                    0.0,
                );
                let b = Rect::from_min_size(pos2(st.right() - 190.0, st.bottom() - 46.0), vec2(162.0, 34.0));
                button_look(p, b, "Copy Code", accent(), ON_ACCENT, hov(Hit::Btn(Btn::MpCopy)), true, 0.0);
                fr.hits.push((b, Hit::Btn(Btn::MpCopy), false));
            }
        }
        self.draw_notices(p, full, now);
        if !mp.connected {
            return;
        }
        // ---- decks, format, ready
        let half = (w - 20.0) / 2.0;
        let row = Rect::from_min_size(
            pos2(x0, st.bottom() + 20.0),
            vec2(w, (full.bottom() - st.bottom() - 130.0).clamp(220.0, 330.0)),
        );
        for k in 0..2 {
            let r =
                Rect::from_min_size(pos2(row.left() + k as f32 * (half + 20.0), row.top()), vec2(half, row.height()));
            panel(p, r, 12.0, LINE);
            let mine = k == 0;
            label(
                p,
                pos2(r.left() + 20.0, r.top() + 22.0),
                Align2::LEFT_CENTER,
                if mine { "Your deck".into() } else { format!("{}'s deck", self.foe_name()) }.as_str(),
                11.0,
                if mine { ME } else { OPP },
            );
            let (legend, name, ready) = if mine {
                let d = self.library.get(mp.my_deck);
                (d.and_then(|d| d.deck.legend), d.map(|d| d.deck.name.clone()).unwrap_or_default(), mp.my_ready)
            } else {
                let d = mp.their_deck.as_ref();
                (
                    d.and_then(|d| idx(&d.legend).ok()),
                    d.map(|d| d.name.clone()).unwrap_or_else(|| "Choosing…".into()),
                    mp.their_ready,
                )
            };
            let lh = r.height() - 60.0;
            let lw = lh / 1.4;
            let lr = Rect::from_min_size(pos2(r.left() + 20.0, r.top() + 40.0), vec2(lw, lh));
            if let Some(l) = legend {
                cat_face_code(p, lr, catalog().get(l), &catalog().get(l).key, CardLook::default());
            } else {
                p.rect_stroke(lr, 4.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
            }
            let tx = lr.right() + 18.0;
            let tw = r.right() - tx - 20.0;
            text_wrap(p, pos2(tx, r.top() + 44.0), tw, &name, display(20.0), GOLD2, 0.0, r.center());
            if let Some(l) = legend {
                text_rot(
                    p,
                    pos2(tx, r.top() + 104.0),
                    Align2::LEFT_CENTER,
                    &clip_text(p, &catalog().get(l).full, body(13.0), tw),
                    body(13.0),
                    DIM,
                    0.0,
                );
            }
            text_rot(
                p,
                pos2(tx, r.bottom() - 30.0),
                Align2::LEFT_CENTER,
                if ready { "Ready" } else { "Not ready" },
                bold(14.0),
                if ready { OK } else { DIM },
                0.0,
            );
            if mine && !mp.my_ready {
                for (j, (lab, d)) in [("‹ Previous", -1i8), ("Next ›", 1)].iter().enumerate() {
                    let b = Rect::from_min_size(pos2(tx + j as f32 * 118.0, r.top() + 128.0), vec2(110.0, 32.0));
                    button_look(p, b, lab, slate(), TXT, hov(Hit::Btn(Btn::MpDeck(*d))), true, 0.0);
                    fr.hits.push((b, Hit::Btn(Btn::MpDeck(*d)), false));
                }
            }
        }
        // format (the host chooses) and ready
        let act = Rect::from_min_size(pos2(x0, row.bottom() + 20.0), vec2(w, 56.0));
        label(p, pos2(act.left(), act.center().y), Align2::LEFT_CENTER, "Format", 11.0, DIM);
        for (j, lab) in ["Single game", "Best of 3"].iter().enumerate() {
            let b = Rect::from_min_size(pos2(act.left() + 80.0 + j as f32 * 150.0, act.top() + 8.0), vec2(140.0, 40.0));
            let on = mp.bo3 == (j == 1);
            let can = mp.host && !mp.my_ready;
            button_look(
                p,
                b,
                lab,
                if on { selected() } else { option() },
                if can || on { TXT } else { DIM },
                can && hov(Hit::Btn(Btn::MpFormat(j as u8))),
                can || on,
                0.0,
            );
            if can {
                fr.hits.push((b, Hit::Btn(Btn::MpFormat(j as u8)), false));
            }
        }
        if !mp.host {
            text_rot(
                p,
                pos2(act.left() + 400.0, act.center().y),
                Align2::LEFT_CENTER,
                "The host picks the format.",
                body(13.0),
                DIM,
                0.0,
            );
        }
        let cb = Rect::from_min_size(pos2(act.right() - 430.0, act.top()), vec2(150.0, 56.0));
        let unread = if mp.unread > 0 { format!("CHAT ({})", mp.unread) } else { "CHAT".into() };
        button_look(p, cb, &unread, slate(), TXT, hov(Hit::Btn(Btn::Chat)), true, 0.0);
        fr.hits.push((cb, Hit::Btn(Btn::Chat), false));
        let rb = Rect::from_min_size(pos2(act.right() - 260.0, act.top()), vec2(260.0, 56.0));
        button_look(
            p,
            rb,
            if mp.my_ready { "NOT READY" } else { "READY" },
            if mp.my_ready { slate() } else { accent() },
            if mp.my_ready { TXT } else { ON_ACCENT },
            hov(Hit::Btn(Btn::MpReady)),
            true,
            0.0,
        );
        fr.hits.push((rb, Hit::Btn(Btn::MpReady), false));
    }

    /// Play a Friend on a phone: host or join (with a Paste button for the code), then the lobby.
    fn draw_mp_phone(&self, p: &Painter, full: Rect, now: f64, fr: &mut Frame) {
        use super::phone::{pg, PAD};
        let hov = |h: Hit| self.cur_hover == Some(h);
        let Some(mp) = &self.mp else {
            let (_row, bd) = self.ph_head(p, full, None, "Play a Friend", fr);
            let x0 = bd.left() + PAD;
            let x1 = bd.right() - PAD;
            let wide = self.form == super::phone::Form::Wide;
            self.ph_scroll(p, bd, pg::FRIENDS, fr, |p, mut y, fr| {
                y += 6.0;
                text_rot(
                    p,
                    pos2(x0, y + 10.0),
                    Align2::LEFT_CENTER,
                    "Encrypted, direct connection · no ports to open",
                    body(12.5),
                    DIM,
                    0.0,
                );
                y += 28.0;
                let cw = if wide { (x1 - x0 - 10.0) / 2.0 } else { x1 - x0 };
                let ch = 196.0;
                for k in 0..2 {
                    let r = if wide {
                        Rect::from_min_size(pos2(x0 + k as f32 * (cw + 10.0), y), vec2(cw, ch))
                    } else {
                        Rect::from_min_size(pos2(x0, y + k as f32 * (ch + 10.0)), vec2(cw, ch))
                    };
                    panel(p, r, 3.0, LINE);
                    label(
                        p,
                        pos2(r.left() + 16.0, r.top() + 20.0),
                        Align2::LEFT_CENTER,
                        if k == 0 { "Step 1 · you" } else { "Step 2 · your friend" },
                        10.0,
                        DIM,
                    );
                    text_rot(
                        p,
                        pos2(r.left() + 16.0, r.top() + 44.0),
                        Align2::LEFT_CENTER,
                        if k == 0 { "Host a Game" } else { "Join a Game" },
                        display(20.0),
                        GOLD2,
                        0.0,
                    );
                    if k == 0 {
                        text_wrap(
                            p,
                            pos2(r.left() + 16.0, r.top() + 64.0),
                            r.width() - 32.0,
                            "Start a game and send your friend the code it gives you.",
                            body(13.5),
                            TXT,
                            0.0,
                            r.center(),
                        );
                        let b =
                            Rect::from_min_size(pos2(r.left() + 16.0, r.bottom() - 62.0), vec2(r.width() - 32.0, 46.0));
                        button_look(p, b, "Host a Game", accent(), ON_ACCENT, hov(Hit::Btn(Btn::MpHost)), true, 0.0);
                        fr.hits.push((b, Hit::Btn(Btn::MpHost), false));
                    } else {
                        text_wrap(
                            p,
                            pos2(r.left() + 16.0, r.top() + 64.0),
                            r.width() - 32.0,
                            "Paste the code your friend sent you.",
                            body(13.5),
                            TXT,
                            0.0,
                            r.center(),
                        );
                        let tb = Rect::from_min_size(
                            pos2(r.left() + 16.0, r.top() + 88.0),
                            vec2(r.width() - 32.0 - 100.0, 40.0),
                        );
                        field(p, tb);
                        fr.mp_box = Some(tb);
                        self.ph_paste(
                            p,
                            Rect::from_min_size(pos2(tb.right() + 8.0, tb.top()), vec2(92.0, 40.0)),
                            2,
                            fr,
                        );
                        if let Some(n) = &self.mp_note {
                            text_rot(
                                p,
                                pos2(tb.left(), tb.bottom() + 12.0),
                                Align2::LEFT_CENTER,
                                &clip_text(p, n, body(12.0), r.width() - 32.0),
                                body(12.0),
                                OPP,
                                0.0,
                            );
                        }
                        let b =
                            Rect::from_min_size(pos2(r.left() + 16.0, r.bottom() - 62.0), vec2(r.width() - 32.0, 46.0));
                        let ok = !self.mp_code.trim().is_empty();
                        button_look(
                            p,
                            b,
                            "Join",
                            if ok { accent() } else { slate() },
                            if ok { ON_ACCENT } else { DIM },
                            hov(Hit::Btn(Btn::MpJoin)),
                            ok,
                            0.0,
                        );
                        if ok {
                            fr.hits.push((b, Hit::Btn(Btn::MpJoin), false));
                        }
                    }
                }
                y += if wide { ch + 18.0 } else { ch * 2.0 + 28.0 };
                label(p, pos2(x0, y + 8.0), Align2::LEFT_CENTER, "How it works", 10.5, DIM);
                y += 24.0;
                let steps = [
                    ("Share the code", "The host copies the code and sends it any way you like: chat, text, email."),
                    (
                        "Choose decks",
                        "Each of you picks a deck from your own library and agrees the format: one game or Best of 3.",
                    ),
                    (
                        "Ready up and play",
                        "When you're both ready the game starts. Chat and quick messages stay open the whole time.",
                    ),
                ];
                for (j, (t, d)) in steps.iter().enumerate() {
                    let c = pos2(x0 + 14.0, y + 14.0);
                    p.circle_stroke(c, 13.0, Stroke::new(1.2, GOLD_DK));
                    text_rot(p, c, Align2::CENTER_CENTER, &(j + 1).to_string(), figure(13.0), GOLD2, 0.0);
                    text_rot(p, pos2(x0 + 38.0, c.y), Align2::LEFT_CENTER, t, bold(14.5), TXT, 0.0);
                    y += 30.0
                        + text_wrap(p, pos2(x0 + 38.0, y + 30.0), x1 - x0 - 38.0, d, body(13.0), DIM, 0.0, c)
                        + 12.0;
                }
                y + 6.0
            });
            self.draw_notices(p, full, now);
            return;
        };
        // ---- hosting or joining
        let (row, bd) = self.ph_head(p, full, None, "Play a Friend", fr);
        let leaving = mp.leave_armed;
        let rx = self.ph_action(
            p,
            row,
            row.right() - PAD,
            if leaving { "Leave?" } else { "Leave" },
            Btn::MpLeave,
            if leaving { red() } else { slate() },
            fr,
        );
        if mp.connected {
            let t = if mp.unread > 0 { format!("Chat ({})", mp.unread) } else { "Chat".into() };
            self.ph_action(p, row, rx, &t, Btn::Chat, slate(), fr);
        }
        let x0 = bd.left() + PAD;
        let x1 = bd.right() - PAD;
        let page = if mp.connected {
            self.ph_footer(
                p,
                bd,
                if mp.my_ready { "Not Ready" } else { "Ready" },
                Btn::MpReady,
                if mp.my_ready { slate() } else { accent() },
                true,
                fr,
            )
        } else {
            bd
        };
        self.ph_scroll(p, page, pg::FRIENDS, fr, |p, mut y, fr| {
            y += 10.0;
            let (msg, col) = if let Some(f) = &mp.failed {
                (f.clone(), OPP)
            } else if let Some(l) = &mp.lost {
                (
                    if mp.host && l == link::LEFT {
                        format!(
                            "{} left. They can come back with the same code while you keep this screen open.",
                            self.foe_name()
                        )
                    } else if mp.host {
                        format!(
                            "{} disconnected ({l}). Waiting for them to come back with the same code…",
                            self.foe_name()
                        )
                    } else {
                        format!("Connection lost ({l}). Reconnecting…")
                    },
                    WARN,
                )
            } else if mp.connected {
                (format!("Connected to {}.", mp.peer.clone().unwrap_or_default()), OK)
            } else if mp.host {
                (
                    if mp.code.is_some() {
                        "Waiting for your friend to join…".into()
                    } else {
                        "Starting up…".into()
                    },
                    WARN,
                )
            } else {
                ("Connecting…".into(), WARN)
            };
            let dots =
                if !mp.connected && mp.failed.is_none() { [".", "..", "..."][((now * 2.0) as usize) % 3] } else { "" };
            let msg = if dots.is_empty() { msg } else { msg.trim_end_matches('…').to_string() };
            label(p, pos2(x0, y + 8.0), Align2::LEFT_CENTER, if mp.host { "Hosting" } else { "Joining" }, 10.5, DIM);
            y += 22.0;
            y += text_wrap(p, pos2(x0, y), x1 - x0, &format!("{msg}{dots}"), bold(14.5), col, 0.0, pos2(x0, y)) + 10.0;
            if mp.host {
                if let Some(c) = &mp.code {
                    let gal = p.layout(c.clone(), egui::FontId::monospace(11.0), TXT, x1 - x0 - 20.0);
                    let cb = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, gal.size().y + 16.0));
                    p.rect_filled(cb, 2.0, Color32::from_rgb(15, 16, 19));
                    p.galley(cb.min + vec2(10.0, 8.0), gal, TXT);
                    y = cb.bottom() + 8.0;
                    y = self.ph_button(p, x0, x1, y, "Copy Code", Btn::MpCopy, accent(), true, fr);
                }
            }
            if !mp.connected {
                return y;
            }
            // the two decks
            for k in 0..2 {
                let mine = k == 0;
                let (legend, name, ready) = if mine {
                    let d = self.library.get(mp.my_deck);
                    (d.and_then(|d| d.deck.legend), d.map(|d| d.deck.name.clone()).unwrap_or_default(), mp.my_ready)
                } else {
                    let d = mp.their_deck.as_ref();
                    (
                        d.and_then(|d| idx(&d.legend).ok()),
                        d.map(|d| d.name.clone()).unwrap_or_else(|| "Choosing…".into()),
                        mp.their_ready,
                    )
                };
                let r =
                    Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, if mine && !mp.my_ready { 140.0 } else { 100.0 }));
                panel(p, r, 3.0, LINE);
                label(
                    p,
                    pos2(r.left() + 12.0, r.top() + 16.0),
                    Align2::LEFT_CENTER,
                    &if mine { "Your deck".into() } else { format!("{}'s deck", self.foe_name()) },
                    10.0,
                    if mine { ME } else { OPP },
                );
                let lr = Rect::from_min_size(pos2(r.left() + 12.0, r.top() + 28.0), vec2(48.0, 67.0));
                if let Some(l) = legend {
                    cat_face_code(p, lr, catalog().get(l), &catalog().get(l).key, CardLook::default());
                } else {
                    p.rect_stroke(lr, 4.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
                }
                let tx = lr.right() + 12.0;
                let tw = r.right() - tx - 12.0;
                text_rot(
                    p,
                    pos2(tx, r.top() + 40.0),
                    Align2::LEFT_CENTER,
                    &clip_text(p, &name, bold(15.0), tw),
                    bold(15.0),
                    GOLD2,
                    0.0,
                );
                if let Some(l) = legend {
                    text_rot(
                        p,
                        pos2(tx, r.top() + 60.0),
                        Align2::LEFT_CENTER,
                        &clip_text(p, &catalog().get(l).full, body(12.5), tw),
                        body(12.5),
                        DIM,
                        0.0,
                    );
                }
                text_rot(
                    p,
                    pos2(tx, r.top() + 82.0),
                    Align2::LEFT_CENTER,
                    if ready { "Ready" } else { "Not ready" },
                    bold(13.0),
                    if ready { OK } else { DIM },
                    0.0,
                );
                if mine && !mp.my_ready {
                    let bw = (r.width() - 32.0) / 2.0;
                    for (j, (lab, d)) in [("‹ Previous", -1i8), ("Next ›", 1)].iter().enumerate() {
                        let b = Rect::from_min_size(
                            pos2(r.left() + 12.0 + j as f32 * (bw + 8.0), r.bottom() - 44.0),
                            vec2(bw, 36.0),
                        );
                        button_look(p, b, lab, slate(), TXT, hov(Hit::Btn(Btn::MpDeck(*d))), true, 0.0);
                        fr.hits.push((b, Hit::Btn(Btn::MpDeck(*d)), false));
                    }
                }
                y = r.bottom() + 10.0;
            }
            // format: the host picks
            let can = mp.host && !mp.my_ready;
            y = self.ph_options(
                p,
                x0,
                x1,
                y + 4.0,
                "Format",
                &["Single Game".to_string(), "Best of 3".to_string()],
                mp.bo3 as usize,
                &[Btn::MpFormat(0), Btn::MpFormat(1)],
                if mp.host { "" } else { "The host picks the format." },
                if can { None } else { Some(1 - mp.bo3 as usize) },
                fr,
            );
            if !can {
                fr.hits.retain(|h| !matches!(h.1, Hit::Btn(Btn::MpFormat(_))));
            }
            y
        });
        self.draw_notices(p, full, now);
    }

    /// Chat on a phone: the box and quick lines at the top (where the keyboard won't cover them),
    /// the newest messages under them.
    fn draw_chat_phone(&self, p: &Painter, full: Rect, fr: &mut Frame) {
        let (you, _) = self.seats();
        let Some(mp) = &self.mp else { return };
        p.rect_filled(full, 0.0, alpha(Color32::BLACK, 0.7));
        fr.hits.push((Rect::NOTHING, Hit::Btn(Btn::Cancel), true));
        let r = full.shrink2(vec2(8.0, 8.0));
        panel(p, r, 12.0, GOLD);
        text_rot(
            p,
            r.min + vec2(16.0, 26.0),
            Align2::LEFT_CENTER,
            &clip_text(p, &format!("Chat with {}", self.foe_name()), display(19.0), r.width() - 120.0),
            display(19.0),
            GOLD2,
            0.0,
        );
        self.modal_btn(
            p,
            Rect::from_min_size(pos2(r.right() - 98.0, r.top() + 8.0), vec2(86.0, 36.0)),
            "Close",
            Btn::CloseOverlay,
            slate(),
            true,
            fr,
        );
        let tb = Rect::from_min_size(pos2(r.left() + 14.0, r.top() + 56.0), vec2(r.width() - 28.0 - 88.0, 42.0));
        p.rect_filled(tb, 2.0, Color32::from_rgb(15, 16, 19));
        p.rect_stroke(tb, 2.0, Stroke::new(1.0, GOLD_DK), egui::StrokeKind::Inside);
        fr.mp_box = Some(tb);
        self.modal_btn(
            p,
            Rect::from_min_size(pos2(tb.right() + 8.0, tb.top()), vec2(80.0, 42.0)),
            "Send",
            Btn::ChatSend,
            accent(),
            true,
            fr,
        );
        let wide = full.width() > full.height();
        let per = if wide { 4 } else { 2 };
        let qw = (r.width() - 28.0 - 8.0 * (per as f32 - 1.0)) / per as f32;
        for (i, (q, _)) in QUICK.iter().enumerate() {
            let b = Rect::from_min_size(
                pos2(r.left() + 14.0 + (i % per) as f32 * (qw + 8.0), tb.bottom() + 10.0 + (i / per) as f32 * 44.0),
                vec2(qw, 38.0),
            );
            self.modal_btn(p, b, q, Btn::ChatQuick(i as u8), slate(), true, fr);
        }
        let ly = tb.bottom() + 10.0 + QUICK.len().div_ceil(per) as f32 * 44.0 + 6.0;
        let list = Rect::from_min_max(pos2(r.left() + 16.0, ly), pos2(r.right() - 16.0, r.bottom() - 12.0));
        let pc = p.with_clip_rect(list);
        let mut y = list.top();
        for (who, t) in mp.chat.iter().rev() {
            let name = if *who == you { "You".to_string() } else { self.foe_name() };
            let gal = pc.layout(
                format!("{name}: {t}"),
                body(14.0),
                if *who == you { Color32::from_rgb(153, 246, 228) } else { Color32::from_rgb(254, 202, 202) },
                list.width(),
            );
            let h = gal.size().y;
            pc.galley(pos2(list.left(), y), gal, TXT);
            y += h + 8.0;
            if y > list.bottom() {
                break;
            }
        }
        if mp.chat.is_empty() {
            text_rot(
                p,
                pos2(list.center().x, list.top() + 30.0),
                Align2::CENTER_CENTER,
                "No messages yet.",
                body(14.0),
                DIM,
                0.0,
            );
        }
    }

    /// The chat button on the match screens (with unread count).
    pub(super) fn chat_btn(&self, p: &Painter, r: Rect, fr: &mut Frame) {
        let Some(mp) = &self.mp else { return };
        let t = if mp.unread > 0 { format!("CHAT ({})", mp.unread) } else { "CHAT".into() };
        button_look(
            p,
            r,
            &t,
            slate(),
            if mp.unread > 0 { GOLD2 } else { TXT },
            self.cur_hover == Some(Hit::Btn(Btn::Chat)),
            true,
            0.0,
        );
        fr.hits.push((r, Hit::Btn(Btn::Chat), false));
    }
    /// A strip at the top of any multiplayer screen while the connection is down.
    pub(super) fn draw_mp_banner(&self, p: &Painter, full: Rect, now: f64) {
        let Some(mp) = &self.mp else { return };
        if self.screen == Screen::Mp {
            return;
        }
        let (t, col) = if let Some(f) = &mp.failed {
            (format!("Disconnected: {f}"), OPP)
        } else if mp.lost.as_deref() == Some(link::LEFT) {
            (format!("{} left the game", self.foe_name()), WARN)
        } else if mp.lost.is_some() {
            (
                if mp.host {
                    format!(
                        "{} disconnected. Waiting for them to reconnect{}",
                        self.foe_name(),
                        [".", "..", "..."][((now * 2.0) as usize) % 3]
                    )
                } else {
                    format!("Connection lost — reconnecting{}", [".", "..", "..."][((now * 2.0) as usize) % 3])
                },
                WARN,
            )
        } else if mp.awaiting && now - self.last_change > 1.5 {
            ("Sending your move…".into(), DIM)
        } else {
            return;
        };
        let gw = p.layout_no_wrap(t.clone(), bold(14.0), TXT).size().x;
        let r = Rect::from_center_size(pos2(full.center().x - 150.0, full.top() + 20.0), vec2(gw + 40.0, 30.0));
        p.rect_filled(r, 2.0, alpha(BG0, 0.95));
        p.rect_stroke(r, 2.0, Stroke::new(1.2, col), egui::StrokeKind::Inside);
        text_rot(p, r.center(), Align2::CENTER_CENTER, &t, bold(14.0), col, 0.0);
    }

    /// Chat: the conversation, a text box and quick lines.
    pub(super) fn draw_chat(&self, p: &Painter, full: Rect, fr: &mut Frame) {
        let (you, _) = self.seats();
        let Some(mp) = &self.mp else { return };
        if self.form.phone() {
            return self.draw_chat_phone(p, full, fr);
        }
        let r = self.modal_frame(
            p,
            full,
            620.0,
            (full.height() - 120.0).min(560.0),
            &format!("Chat with {}", self.foe_name()),
            "Enter sends. Esc closes.",
            fr,
        );
        self.modal_btn(
            p,
            Rect::from_min_size(pos2(r.right() - 148.0, r.bottom() - 58.0), vec2(124.0, 38.0)),
            "Close",
            Btn::CloseOverlay,
            slate(),
            true,
            fr,
        );
        let list = Rect::from_min_max(r.min + vec2(24.0, 84.0), pos2(r.right() - 24.0, r.bottom() - 170.0));
        let pc = p.with_clip_rect(list);
        let mut y = list.bottom();
        for (who, t) in mp.chat.iter().rev() {
            let name = if *who == you { "You".to_string() } else { self.foe_name() };
            let gal = pc.layout(
                format!("{name}: {t}"),
                body(14.0),
                if *who == you { Color32::from_rgb(153, 246, 228) } else { Color32::from_rgb(254, 202, 202) },
                list.width(),
            );
            y -= gal.size().y + 6.0;
            if y + gal.size().y < list.top() {
                break;
            }
            pc.galley(pos2(list.left(), y), gal, TXT);
        }
        if mp.chat.is_empty() {
            text_rot(p, list.center(), Align2::CENTER_CENTER, "No messages yet.", body(14.0), DIM, 0.0);
        }
        let tb = Rect::from_min_size(pos2(r.left() + 24.0, r.bottom() - 156.0), vec2(r.width() - 160.0, 40.0));
        p.rect_filled(tb, 2.0, Color32::from_rgb(15, 16, 19));
        p.rect_stroke(tb, 2.0, Stroke::new(1.0, GOLD_DK), egui::StrokeKind::Inside);
        fr.mp_box = Some(tb);
        self.modal_btn(
            p,
            Rect::from_min_size(pos2(tb.right() + 12.0, tb.top()), vec2(112.0, 40.0)),
            "Send",
            Btn::ChatSend,
            accent(),
            true,
            fr,
        );
        let qw = (r.width() - 48.0 - 3.0 * 8.0) / 4.0;
        for (i, (q, _)) in QUICK.iter().enumerate() {
            let b =
                Rect::from_min_size(pos2(r.left() + 24.0 + i as f32 * (qw + 8.0), r.bottom() - 106.0), vec2(qw, 36.0));
            self.modal_btn(p, b, q, Btn::ChatQuick(i as u8), slate(), true, fr);
        }
    }

    /// Text boxes (join code, chat) are real text fields placed over the drawn box.
    pub(super) fn mp_text(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, fr: &Frame, now: f64) {
        let Some(r) = fr.mp_box else { return };
        if self.overlay == Some(Btn::Chat) {
            let Some(mp) = self.mp.as_mut() else { return };
            let resp = ui.put(
                r.shrink2(vec2(10.0, 6.0)),
                egui::TextEdit::singleline(&mut mp.draft)
                    .hint_text("Say something")
                    .frame(egui::Frame::NONE)
                    .font(body(15.0))
                    .char_limit(200),
            );
            // (not on a phone: the keyboard would come up over the chat before you asked for it)
            if !resp.has_focus() && !resp.lost_focus() && !super::phone::touch() {
                resp.request_focus();
            }
            if resp.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter)) {
                let t = mp.draft.clone();
                self.mp_chat(&t, now);
            }
        } else if self.mp.is_none() {
            let resp = ui.put(
                r.shrink2(vec2(10.0, 6.0)),
                egui::TextEdit::singleline(&mut self.mp_code)
                    .hint_text(if super::phone::touch() {
                        "Paste the code here"
                    } else {
                        "Paste the code here (Ctrl+V)"
                    })
                    .frame(egui::Frame::NONE)
                    .font(egui::FontId::monospace(13.0)),
            );
            if resp.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter)) {
                self.on_mp_btn(Btn::MpJoin, now);
            }
        }
    }
}

/// A seed for a new game from the system's secure generator (tests can fix the sequence).
fn iroh_seed() -> u64 {
    #[cfg(test)]
    {
        let s = TEST_SEEDS.with(|c| {
            let v = c.get();
            if v != 0 {
                c.set(v.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407));
            }
            v
        });
        if s != 0 {
            return s >> 1 | 1;
        }
    }
    let b = iroh::SecretKey::generate().to_bytes();
    u64::from_le_bytes(b[..8].try_into().unwrap())
}
#[cfg(test)]
thread_local! { pub(super) static TEST_SEEDS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) }; }

/// What the AI would do for `you` right now, as a move (autoplay and tests).
pub(super) fn auto_input(g: &Game, you: usize) -> Option<Input> {
    if g.winner.is_some() {
        return None;
    }
    let pol = ai::Policy::new(ai::Level::Normal);
    if let Some(req) = g.pending_req() {
        if req.player() != you {
            return None;
        }
        // let the AI answer on a recorded copy and take its answer
        let mut t = g.clone();
        t.rec.start();
        ai::ai_step_with(&mut t, [&pol, &pol]);
        return t.rec.inputs().first().cloned();
    }
    if g.phase == Phase::Mulligan {
        return if g.mull[you] { None } else { Some(Input::Act { p: you, a: ai::ai_act_with(g, you, &pol) }) };
    }
    if g.priority != Some(you) {
        return None;
    }
    let a = ai::ai_act_with(g, you, &pol);
    let mut t = g.clone();
    if t.dispatch(you, a.clone()).is_ok() {
        return Some(Input::Act { p: you, a });
    }
    Some(Input::Act {
        p: you,
        a: if !g.chain.is_empty() || g.showdown.is_some() { Action::Pass } else { Action::EndTurn },
    })
}
