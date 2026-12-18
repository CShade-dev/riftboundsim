//! Online free-for-all and 2v2 tables. The host holds the table (mode, seats, AI decks and levels)
//! and runs the game: friends join with the host's code (the same Join as a 1v1 game), pick their
//! own deck and say they're ready; the AI takes every seat nobody sits in. In the game, the host
//! applies its own moves and the AI seats', checks each friend's proposed moves with the rules
//! engine, and sends every move to everyone with a digest of the position after it. A friend whose
//! copy disagrees, or who comes back after a drop, gets the game's start and every move again.

use super::decks_ui::clip_text;
use super::table_ui::{Seat, Table, Who};
use super::*;
use crate::link::{self, Ev, Link, Msg, PEv, PSeat, PartyLink, PartyMsg, Reach};
use rb_engine::catalog::catalog;
use rb_engine::game::Mode;
use rb_engine::replay::{Input, RDeck, Replay};

pub(super) enum NetLink {
    Host(PartyLink),
    Guest(Link),
}

pub(super) struct Net {
    pub link: NetLink,
    /// your seat
    pub you: usize,
    pub host_name: String,
    pub code: Option<String>,
    pub leave_armed: bool,
    /// host: which friend (link id) sits in each seat
    pub ids: Vec<Option<u32>>,
    /// guest: connected to the host, and your ready flag
    pub connected: bool,
    pub ready: bool,
    pub failed: Option<String>,
    // ---- the game
    pub game: u32,
    /// the Start message of the game in progress
    pub start: Option<PartyMsg>,
    /// guest: a move is on its way to the host
    pub awaiting: bool,
    pub resyncs: u32,
}

impl Net {
    pub fn hosting(&self) -> bool {
        matches!(self.link, NetLink::Host(_))
    }
    pub fn host_name(&self) -> String {
        self.host_name.clone()
    }
    /// Every friend is connected and ready (AI seats always are).
    pub fn all_ready(&self, t: &Table) -> bool {
        t.seats.iter().all(|s| match &s.who {
            Who::Friend { ready, connected, .. } => *ready && *connected,
            _ => true,
        })
    }
    pub fn waiting_note(&self, t: &Table) -> String {
        let w: Vec<String> = t
            .seats
            .iter()
            .filter_map(|s| match &s.who {
                Who::Friend { name, ready, connected } if !*ready || !*connected => {
                    Some(if *connected { format!("{name} isn't ready") } else { format!("{name} is away") })
                }
                _ => None,
            })
            .collect();
        if w.is_empty() {
            String::new()
        } else {
            format!("Waiting: {}", w.join(", "))
        }
    }
    fn send_to(&self, id: u32, m: PartyMsg) {
        if let NetLink::Host(l) = &self.link {
            l.send(id, Msg::Party(m));
        }
    }
    fn send_host(&self, m: PartyMsg) {
        if let NetLink::Guest(l) = &self.link {
            l.send(Msg::Party(m));
        }
    }
}

#[cfg_attr(test, allow(dead_code))]
fn reach() -> Reach {
    if std::env::var("RB_MP_LOCAL").is_ok() {
        Reach::Local
    } else {
        Reach::Internet
    }
}

impl App {
    /// Buttons the online table handles; None if it isn't one of them.
    pub(super) fn on_party_btn(&mut self, b: Btn, now: f64) -> Option<()> {
        match b {
            Btn::TblHost => {
                self.party_host_start(None);
                Some(())
            }
            Btn::TblReady => {
                let Some(n) = self.table.as_mut().and_then(|t| t.net.as_mut()) else { return Some(()) };
                n.ready = !n.ready;
                self.party_sync();
                Some(())
            }
            Btn::TblToAi(s) => {
                // a friend who's gone: the AI plays their seat from here on
                let s = s as usize;
                let Some(t) = self.table.as_mut() else { return Some(()) };
                if !t.net.as_ref().is_some_and(|n| n.hosting()) {
                    return Some(());
                }
                if let Some(x) = t.seats.get_mut(s) {
                    if matches!(x.who, Who::Friend { .. }) {
                        let nm = if let Who::Friend { name, .. } = &x.who { name.clone() } else { String::new() };
                        x.who = Who::Ai;
                        x.level = ai::Level::Normal;
                        if let Some(n) = t.net.as_mut() {
                            n.ids[s] = None;
                        }
                        self.toast(format!("The AI plays for {nm} now."), WARN, now);
                    }
                }
                self.party_sync();
                Some(())
            }
            _ => None,
        }
    }
    /// Leave the table (a second click confirms when you're online).
    pub(super) fn on_party_btn_leave(&mut self, _now: f64) {
        let Some(t) = self.table.as_mut() else { return };
        let Some(n) = t.net.as_mut() else {
            self.screen = Screen::Menu;
            return;
        };
        if !n.leave_armed {
            n.leave_armed = true;
            return;
        }
        match &n.link {
            NetLink::Host(l) => l.close(),
            NetLink::Guest(l) => l.close(),
        }
        t.net = None;
        // friends' seats go back to the AI
        for s in t.seats.iter_mut() {
            if matches!(s.who, Who::Friend { .. }) || (s.who == Who::You && false) {
                s.who = Who::Ai;
            }
        }
        if let Some(s0) = t.seats.get_mut(0) {
            s0.who = Who::You;
        }
        self.seat = 0;
        self.screen = Screen::Menu;
    }
    /// Host this table online (tests pass an in-memory link).
    pub(super) fn party_host_start(&mut self, link: Option<PartyLink>) {
        let Some(t) = self.table.as_mut() else { return };
        if t.net.is_some() {
            return;
        }
        // (tests never open real connections)
        #[cfg(test)]
        let link = link.unwrap_or_else(|| PartyLink::sim(&[]).0);
        #[cfg(not(test))]
        let link = link.unwrap_or_else(|| link::party_host(link::my_name(), reach(), 3));
        let n = t.seats.len();
        t.net = Some(Net {
            link: NetLink::Host(link),
            you: 0,
            host_name: link::my_name(),
            code: None,
            leave_armed: false,
            ids: vec![None; n],
            connected: true,
            ready: true,
            failed: None,
            game: 0,
            start: None,
            awaiting: false,
            resyncs: 0,
        });
    }
    /// The guest side: a 1v1 connection turned out to be a table host's.
    pub(super) fn party_adopt(&mut self, first: PartyMsg, now: f64) {
        let Some(mp) = self.mp.take() else { return };
        let host_name = mp.peer.clone().unwrap_or_else(|| "Host".into());
        let mut t = Table::new(Mode::Ffa4, &self.library, self.slots[0], 1);
        t.net = Some(Net {
            link: NetLink::Guest(mp.link),
            you: 1,
            host_name,
            code: None,
            leave_armed: false,
            ids: vec![],
            connected: true,
            ready: false,
            failed: None,
            game: 0,
            start: None,
            awaiting: false,
            resyncs: 0,
        });
        self.table = Some(t);
        self.mtch = None;
        self.screen = Screen::Table;
        self.on_party_msg(None, first, now);
        self.party_sync();
    }

    /// Tell everyone where the table stands (host), or the host my deck and ready flag (guest).
    pub(super) fn party_sync(&mut self) {
        let Some(t) = self.table.as_ref() else { return };
        let Some(n) = t.net.as_ref() else { return };
        if !n.hosting() {
            let deck = self.library.get(self.slots[0]).map(|d| super::mp_ui::wire(&d.deck)).unwrap_or_default();
            n.send_host(PartyMsg::Deck { deck, ready: n.ready });
            return;
        }
        let names = t.names(&self.library, usize::MAX);
        let seats: Vec<PSeat> = t
            .seats
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let d = t.deck(i, &self.library);
                PSeat {
                    kind: match s.who {
                        Who::You => 0,
                        Who::Friend { .. } => 1,
                        Who::Ai => 2,
                    },
                    name: if i == 0 { n.host_name.clone() } else { names[i].clone() },
                    legend: d.and_then(|d| d.legend).map(|l| catalog().get(l).key.clone()).unwrap_or_default(),
                    deck_name: d.map(|d| d.name.clone()).unwrap_or_default(),
                    level: ai::Level::ALL.iter().position(|l| *l == s.level).unwrap_or(1) as u8,
                    ready: match &s.who {
                        Who::Friend { ready, .. } => *ready,
                        _ => true,
                    },
                    connected: match &s.who {
                        Who::Friend { connected, .. } => *connected,
                        _ => true,
                    },
                }
            })
            .collect();
        for (i, id) in n.ids.iter().enumerate() {
            if let Some(id) = id {
                n.send_to(*id, PartyMsg::Lobby { mode: t.mode, seats: seats.clone(), first: t.first, you: i });
            }
        }
    }

    /// Every frame: the table's network.
    pub(super) fn poll_party(&mut self, now: f64) {
        let Some(n) = self.table.as_ref().and_then(|t| t.net.as_ref()) else { return };
        match &n.link {
            NetLink::Host(l) => {
                for e in l.poll() {
                    match e {
                        PEv::Code(c) => {
                            if let Ok(f) = std::env::var("RB_MP_CODE_FILE") {
                                let _ = std::fs::write(f, &c);
                            }
                            if let Some(n) = self.table.as_mut().and_then(|t| t.net.as_mut()) {
                                n.code = Some(c);
                            }
                        }
                        PEv::Joined { id, name, resumed } => self.party_joined(id, name, resumed, now),
                        PEv::Lost { id, why } => {
                            if let Some(t) = self.table.as_mut() {
                                if let Some(s) = t.net.as_ref().and_then(|n| n.ids.iter().position(|x| *x == Some(id)))
                                {
                                    if let Who::Friend { connected, name, .. } = &mut t.seats[s].who {
                                        *connected = false;
                                        let nm = name.clone();
                                        self.toast(
                                            format!("{nm} dropped ({why}). They can rejoin with the same code."),
                                            WARN,
                                            now,
                                        );
                                    }
                                }
                            }
                            self.party_sync();
                        }
                        PEv::Failed(why) => {
                            if let Some(n) = self.table.as_mut().and_then(|t| t.net.as_mut()) {
                                n.failed = Some(why);
                            }
                        }
                        PEv::Msg { id, msg: Msg::Party(m) } => self.on_party_msg(Some(id), m, now),
                        PEv::Msg { .. } => {}
                    }
                }
            }
            NetLink::Guest(l) => {
                for e in l.poll() {
                    match e {
                        Ev::Msg(Msg::Party(m)) => self.on_party_msg(None, m, now),
                        Ev::Connected { resumed, .. } => {
                            if let Some(n) = self.table.as_mut().and_then(|t| t.net.as_mut()) {
                                n.connected = true;
                                n.awaiting = false;
                            }
                            if resumed {
                                self.toast("Back at the table.".into(), OK, now);
                            }
                            self.party_sync();
                        }
                        Ev::Lost(why) => {
                            if let Some(n) = self.table.as_mut().and_then(|t| t.net.as_mut()) {
                                n.connected = false;
                                n.awaiting = false;
                            }
                            self.toast(format!("Lost the host ({why}). Reconnecting…"), WARN, now);
                        }
                        Ev::Failed(why) => {
                            if let Some(n) = self.table.as_mut().and_then(|t| t.net.as_mut()) {
                                n.connected = false;
                                n.failed = Some(why);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    /// Host: a friend arrived (or came back).
    fn party_joined(&mut self, id: u32, name: String, resumed: bool, now: f64) {
        let Some(t) = self.table.as_mut() else { return };
        let Some(n) = t.net.as_mut() else { return };
        let back = n.ids.iter().position(|x| *x == Some(id));
        let seat = match back {
            Some(s) => s,
            None => {
                // first free AI seat; in 2v2 the teammate's seat first
                let order: Vec<usize> = if t.mode == Mode::Duo { vec![2, 1, 3] } else { (1..t.seats.len()).collect() };
                let Some(s) =
                    order.into_iter().find(|&s| s < t.seats.len() && t.seats[s].who == Who::Ai && n.ids[s].is_none())
                else {
                    n.send_to(id, PartyMsg::Full);
                    return;
                };
                n.ids[s] = Some(id);
                s
            }
        };
        let ready = match &t.seats[seat].who {
            Who::Friend { ready, .. } => *ready,
            _ => false,
        };
        t.seats[seat].who = Who::Friend { name: name.clone(), ready, connected: true };
        self.toast(
            if back.is_some() || resumed {
                format!("{name} is back.")
            } else {
                format!("{name} joined: seat {}.", seat + 1)
            },
            OK,
            now,
        );
        self.party_sync();
        // a game in progress: catch them up
        if let Some(n) = self.table.as_ref().and_then(|t| t.net.as_ref()) {
            if let (Some(st), Some(g)) = (n.start.clone(), self.g.as_ref()) {
                if self.table_game() {
                    n.send_to(
                        id,
                        PartyMsg::Resync { start: Box::new(with_you(st, seat)), inputs: g.rec.inputs().to_vec() },
                    );
                }
            }
        }
    }

    pub(super) fn on_party_msg(&mut self, from: Option<u32>, m: PartyMsg, now: f64) {
        let hosting = self.table.as_ref().and_then(|t| t.net.as_ref()).is_some_and(|n| n.hosting());
        match m {
            // ---- guest side
            PartyMsg::Lobby { mode, seats, first, you } if !hosting => {
                let Some(t) = self.table.as_mut() else { return };
                t.mode = mode;
                t.first = first;
                t.seats = seats
                    .iter()
                    .enumerate()
                    .map(|(i, s)| {
                        let d = rb_engine::decks::Deck {
                            name: s.deck_name.clone(),
                            legend: catalog().by_code(&s.legend),
                            ..Default::default()
                        };
                        let who = match s.kind {
                            2 => Who::Ai,
                            _ if i == you => Who::Friend { name: "You".into(), ready: s.ready, connected: true },
                            _ => Who::Friend { name: s.name.clone(), ready: s.ready, connected: s.connected },
                        };
                        Seat { who, lib: 0, deck: Some(d), level: ai::Level::ALL[(s.level as usize).min(2)] }
                    })
                    .collect();
                if let Some(n) = t.net.as_mut() {
                    n.you = you;
                    n.host_name = seats.first().map(|s| s.name.clone()).unwrap_or_default();
                }
                self.seat = you;
            }
            PartyMsg::Full if !hosting => {
                self.toast("That table is full.".into(), OPP, now);
                if let Some(t) = self.table.as_mut() {
                    t.net = None;
                }
                self.screen = Screen::Menu;
            }
            PartyMsg::Start { .. } if !hosting => {
                self.party_begin_guest(m, vec![], now);
            }
            PartyMsg::Resync { start, inputs } if !hosting => {
                self.party_begin_guest(*start, inputs, now);
            }
            PartyMsg::Input { game, n, input, hash } if !hosting => {
                let Some(net) = self.table.as_ref().and_then(|t| t.net.as_ref()) else { return };
                if game != net.game {
                    return;
                }
                let you = net.you;
                let Some(mut g) = self.g.take() else { return };
                let have = g.rec.inputs().len() as u32;
                if n == have + 1 {
                    let _ = Replay::apply(&mut g, &input);
                    if input.player() == you {
                        if let Some(nn) = self.table.as_mut().and_then(|t| t.net.as_mut()) {
                            nn.awaiting = false;
                        }
                    }
                    if (hash != 0 && g.state_hash() != hash) || g.rec.inputs().len() as u32 != n {
                        if let Some(nn) = self.table.as_mut().and_then(|t| t.net.as_mut()) {
                            nn.resyncs += 1;
                            nn.send_host(PartyMsg::NeedResync);
                        }
                    }
                    self.changed(&mut g, now);
                } else if n > have + 1 {
                    if let Some(nn) = self.table.as_mut().and_then(|t| t.net.as_mut()) {
                        nn.resyncs += 1;
                        nn.send_host(PartyMsg::NeedResync);
                    }
                }
                self.g = Some(g);
            }
            PartyMsg::Reject { reason } if !hosting => {
                if let Some(n) = self.table.as_mut().and_then(|t| t.net.as_mut()) {
                    n.awaiting = false;
                }
                self.toast(reason, OPP, now);
            }
            PartyMsg::Lobbied if !hosting => {
                if self.screen == Screen::Game {
                    if let Some(g) = self.g.take() {
                        self.save_live(&g, now);
                        self.g = Some(g);
                    }
                }
                if let Some(t) = self.table.as_mut() {
                    t.playing = false;
                }
                self.screen = Screen::Table;
            }
            // ---- host side
            PartyMsg::Deck { deck, ready } if hosting => {
                let Some(id) = from else { return };
                let Some(t) = self.table.as_mut() else { return };
                let Some(s) = t.net.as_ref().and_then(|n| n.ids.iter().position(|x| *x == Some(id))) else { return };
                t.seats[s].deck = super::mp_ui::unwire(&deck).ok();
                if let Who::Friend { ready: r, .. } = &mut t.seats[s].who {
                    *r = ready;
                }
                self.party_sync();
            }
            PartyMsg::Propose { game, input } if hosting => {
                let Some(id) = from else { return };
                let Some(t) = self.table.as_ref() else { return };
                let Some(n) = t.net.as_ref() else { return };
                let Some(s) = n.ids.iter().position(|x| *x == Some(id)) else { return };
                if game != n.game || !self.table_game() {
                    return;
                }
                if input.player() != s {
                    n.send_to(id, PartyMsg::Reject { reason: "That move isn't yours.".into() });
                    return;
                }
                let Some(mut g) = self.g.take() else { return };
                let before = g.rec.inputs().len();
                let r = Replay::apply(&mut g, &input);
                if g.rec.inputs().len() > before {
                    let new = g.rec.inputs()[before..].to_vec();
                    self.party_broadcast(&g, &new);
                    self.changed(&mut g, now);
                } else if let Err(e) = r {
                    if let Some(n) = self.table.as_ref().and_then(|t| t.net.as_ref()) {
                        n.send_to(id, PartyMsg::Reject { reason: e });
                    }
                }
                self.g = Some(g);
            }
            PartyMsg::NeedResync if hosting => {
                let Some(id) = from else { return };
                let Some(n) = self.table.as_ref().and_then(|t| t.net.as_ref()) else { return };
                let Some(s) = n.ids.iter().position(|x| *x == Some(id)) else { return };
                if let (Some(st), Some(g)) = (n.start.clone(), self.g.as_ref()) {
                    n.send_to(
                        id,
                        PartyMsg::Resync { start: Box::new(with_you(st, s)), inputs: g.rec.inputs().to_vec() },
                    );
                }
            }
            _ => {}
        }
    }

    /// Host: start the game for everyone.
    pub(super) fn party_start(&mut self, now: f64) {
        let seed = (now * 1000.0) as u64 ^ crate::replays::now_secs();
        let Some(t) = self.table.as_ref() else { return };
        let Some(n) = t.net.as_ref() else { return };
        let lists = match t.lists(&self.library) {
            Ok(l) => l,
            Err(e) => {
                self.toast(e, OPP, now);
                return;
            }
        };
        let mut names = t.names(&self.library, usize::MAX);
        names[0] = n.host_name.clone();
        // the same name twice would confuse the log
        for i in 1..names.len() {
            while names[..i].contains(&names[i]) {
                names[i].push('\'');
            }
        }
        let humans: Vec<bool> = t.seats.iter().map(|s| s.who != Who::Ai).collect();
        // settled here, so every app builds the game the same way
        let first = Some(if t.first == 1 { 0 } else { (seed >> 7) as usize % t.seats.len() });
        let mode = t.mode;
        let nr: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
        let mut g = Game::with_mode(lists.clone(), &nr, seed, first, mode);
        for (i, h) in humans.iter().enumerate() {
            g.players[i].human = *h;
        }
        g.rec.start();
        let game = n.game + 1;
        let start = PartyMsg::Start {
            game,
            seed,
            first: g.first,
            mode,
            decks: lists.iter().map(RDeck::of).collect(),
            names: names.clone(),
            humans: humans.clone(),
            you: 0,
        };
        for (s, id) in n.ids.iter().enumerate() {
            if let Some(id) = id {
                n.send_to(*id, with_you(start.clone(), s));
            }
        }
        let mut rep = Replay::with_mode(&lists, &nr, seed, Some(g.first), crate::replays::now_secs(), mode);
        rep.humans = Some(humans);
        rep.seat = 0;
        rep.label = format!("{} · online", mode.name());
        if let Some(n) = self.table.as_mut().and_then(|t| t.net.as_mut()) {
            n.game = game;
            n.start = Some(start);
        }
        if let (Some(old), true) = (self.g.take(), self.live.is_some()) {
            self.save_live(&old, now);
        }
        self.seat = 0;
        self.mtch = None;
        self.goldfish = None;
        self.begin_table_game(g, rep, now);
    }
    /// Guest: build the game from the host's Start (and any moves so far).
    fn party_begin_guest(&mut self, start: PartyMsg, inputs: Vec<Input>, now: f64) {
        let PartyMsg::Start { game, seed, first, mode, decks, names, humans, you } = start.clone() else { return };
        let lists = match decks.iter().map(|d| d.list()).collect::<Result<Vec<_>, _>>() {
            Ok(l) => l,
            Err(e) => {
                self.toast(format!("Can't build the host's game: {e}"), OPP, now);
                return;
            }
        };
        let nr: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
        let mut g = Game::with_mode(lists.clone(), &nr, seed, Some(first), mode);
        for (i, h) in humans.iter().enumerate() {
            g.players[i].human = *h;
        }
        g.rec.start();
        for i in &inputs {
            let _ = Replay::apply(&mut g, i);
        }
        let mut rep = Replay::with_mode(&lists, &nr, seed, Some(first), crate::replays::now_secs(), mode);
        rep.humans = Some(humans);
        rep.seat = you;
        rep.label = format!("{} · online", mode.name());
        let resumed =
            self.table_game() && self.table.as_ref().and_then(|t| t.net.as_ref()).is_some_and(|n| n.game == game);
        if let Some(n) = self.table.as_mut().and_then(|t| t.net.as_mut()) {
            n.game = game;
            n.start = Some(start);
            n.you = you;
            n.awaiting = false;
        }
        self.seat = you;
        self.mtch = None;
        self.goldfish = None;
        if resumed {
            // same game, rebuilt: keep the screen, just swap the position
            self.last_log_n = g.log_n;
            self.last_fx = g.fx_n;
            self.g = Some(g);
            if let Some(r) = self.live.as_mut() {
                r.inputs.clear();
            }
        } else {
            if let (Some(old), true) = (self.g.take(), self.live.is_some()) {
                self.save_live(&old, now);
            }
            self.begin_table_game(g, rep, now);
        }
    }
    /// Host: send these new moves to every friend.
    pub(super) fn party_broadcast(&self, g: &Game, new: &[Input]) {
        let Some(n) = self.table.as_ref().and_then(|t| t.net.as_ref()) else { return };
        let NetLink::Host(l) = &n.link else { return };
        let total = g.rec.inputs().len() as u32;
        let k = new.len() as u32;
        for (j, i) in new.iter().enumerate() {
            // only the last carries the digest of the position the friend should reach
            let hash = if j as u32 + 1 == k { g.state_hash() } else { 0 };
            let m = PartyMsg::Input { game: n.game, n: total - k + j as u32 + 1, input: i.clone(), hash };
            l.broadcast(Msg::Party(m));
        }
    }
    /// Guest: send your move to the host instead of applying it. True if it went (or was refused) that way.
    pub(super) fn party_propose(&mut self, g: &Game, inp: &Input, now: f64) -> bool {
        let Some(n) = self.table.as_ref().and_then(|t| t.net.as_ref()) else { return false };
        if n.hosting() {
            return false;
        }
        if !n.connected {
            self.toast("Not connected: waiting for the host.".into(), WARN, now);
            return true;
        }
        if n.awaiting {
            return true;
        }
        let mut t = g.clone();
        if let Err(e) = Replay::apply(&mut t, inp) {
            self.sound.play(crate::sound::Sfx::Error);
            self.toast(e, OPP, now);
            return true;
        }
        n.send_host(PartyMsg::Propose { game: n.game, input: inp.clone() });
        if let Some(n) = self.table.as_mut().and_then(|t| t.net.as_mut()) {
            n.awaiting = true;
        }
        true
    }
    /// Host: after a game, everyone back to the table.
    pub(super) fn party_lobby(&mut self) {
        if let Some(n) = self.table.as_ref().and_then(|t| t.net.as_ref()) {
            if let NetLink::Host(l) = &n.link {
                l.broadcast(Msg::Party(PartyMsg::Lobbied));
            }
        }
        if let Some(t) = self.table.as_mut() {
            t.playing = false;
            for s in t.seats.iter_mut() {
                if let Who::Friend { ready, .. } = &mut s.who {
                    *ready = false;
                }
            }
        }
        self.party_sync();
    }

    /// The online part of the setup screen's footer: host button, code, ready.
    pub(super) fn draw_party_footer(&self, p: &Painter, r: Rect, _now: f64, fr: &mut Frame) {
        let Some(t) = &self.table else { return };
        let hov = |h: Hit| self.cur_hover == Some(h);
        match &t.net {
            None => {
                let b = Rect::from_min_size(pos2(r.right() - 170.0, r.top()), vec2(170.0, 52.0));
                button_look(p, b, "HOST ONLINE", slate(), TXT, hov(Hit::Btn(Btn::TblHost)), true, 0.0);
                fr.hits.push((b, Hit::Btn(Btn::TblHost), false));
                fr.tip(b, "Friends join with your code from Play a Friend. The AI keeps the seats nobody takes.");
            }
            Some(n) if n.hosting() => {
                let b = Rect::from_min_size(pos2(r.right() - 150.0, r.top()), vec2(150.0, 52.0));
                let has = n.code.is_some();
                button_look(
                    p,
                    b,
                    if has { "COPY CODE" } else { "STARTING…" },
                    slate(),
                    TXT,
                    hov(Hit::Btn(Btn::TblCopyCode)),
                    has,
                    0.0,
                );
                if has {
                    fr.hits.push((b, Hit::Btn(Btn::TblCopyCode), false));
                }
                let w = b.left() - r.left() - 14.0;
                let msg = match (&n.failed, &n.code) {
                    (Some(f), _) => f.clone(),
                    (None, Some(c)) => {
                        format!("Code: {}…  Friends paste it under Play a Friend → Join.", &c[..c.len().min(18)])
                    }
                    _ => "Getting a code…".into(),
                };
                if w > 120.0 {
                    text_wrap(
                        p,
                        pos2(r.left(), r.top() + 6.0),
                        w,
                        &msg,
                        body(12.0),
                        if n.failed.is_some() { OPP } else { DIM },
                        0.0,
                        r.center(),
                    );
                }
            }
            Some(n) => {
                let b = Rect::from_min_size(pos2(r.right() - 150.0, r.top()), vec2(150.0, 52.0));
                button_look(
                    p,
                    b,
                    if n.ready { "NOT READY" } else { "READY" },
                    if n.ready { slate() } else { accent() },
                    if n.ready { TXT } else { ON_ACCENT },
                    hov(Hit::Btn(Btn::TblReady)),
                    n.connected,
                    0.0,
                );
                if n.connected {
                    fr.hits.push((b, Hit::Btn(Btn::TblReady), false));
                }
                let w = b.left() - r.left() - 14.0;
                let msg = if let Some(f) = &n.failed {
                    f.clone()
                } else if !n.connected {
                    "Reconnecting to the host…".into()
                } else if n.ready {
                    format!("Ready. {} starts the game.", n.host_name)
                } else {
                    "Pick your deck, then say you're ready.".into()
                };
                if w > 120.0 {
                    text_wrap(
                        p,
                        pos2(r.left(), r.top() + 6.0),
                        w,
                        &clip_text(p, &msg, body(12.0), w * 3.0),
                        body(12.0),
                        DIM,
                        0.0,
                        r.center(),
                    );
                }
            }
        }
    }
}

/// The Start (or a Resync's) with the receiver's seat.
fn with_you(m: PartyMsg, you: usize) -> PartyMsg {
    match m {
        PartyMsg::Start { game, seed, first, mode, decks, names, humans, .. } => {
            PartyMsg::Start { game, seed, first, mode, decks, names, humans, you }
        }
        x => x,
    }
}
