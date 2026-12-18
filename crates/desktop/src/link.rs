//! Multiplayer connection: one host, one guest.
//!
//! Connections go over iroh: QUIC, encrypted end to end and authenticated by the host's public key,
//! with automatic hole punching through home routers and a public relay as the fallback (the relay
//! only ever sees encrypted traffic). Nothing listens on a fixed port and nothing needs forwarding.
//!
//! The host's **code** carries its address, a random room secret and its name. A guest must present
//! the secret; anyone else is turned away, and only one guest is accepted at a time. If the guest's
//! connection drops, the guest retries with the same code and the host takes it back.
//!
//! Messages are length-prefixed JSON frames (at most 4 MB) on one bidirectional stream. Both sides
//! send a ping every few seconds; 20 seconds of silence counts as a dropped connection.
//!
//! The UI thread talks to the network thread through channels: `Link::send` and `Link::poll`.

use rb_engine::replay::Input;
use serde::{Deserialize, Serialize};
use std::sync::mpsc;
use std::time::Duration;

/// Bump when the messages change.
pub const PROTO: u32 = 2;
const ALPN: &[u8] = b"riftbound-sim/mp/1";
const MAX_FRAME: usize = 4 << 20;
const PING: Duration = Duration::from_secs(4);
const SILENT: Duration = Duration::from_secs(20);
const RETRY_FOR: Duration = Duration::from_secs(120);

/// A deck on the wire: cards by catalog code.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct WireDeck {
    pub name: String,
    pub legend: String,
    pub champion: String,
    pub main: Vec<(String, u32)>,
    pub side: Vec<(String, u32)>,
    pub bfs: Vec<String>,
    pub runes: Vec<(String, u32)>,
    /// Art printings: (card code, printing code).
    pub printings: Vec<(String, String)>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Msg {
    // ---- connecting
    Hello {
        proto: u32,
        build: String,
        secret: String,
        name: String,
        resume: bool,
    },
    Welcome {
        name: String,
        build: String,
    },
    Refuse {
        reason: String,
    },
    // ---- lobby and match (each message is about one game of the match; repeats are harmless)
    /// Your registered deck and whether you're ready; the host's also carries the format.
    Lobby {
        deck: Option<WireDeck>,
        ready: bool,
        bo3: bool,
    },
    /// The host starts the match.
    /// To a guest that rejoined from a fresh app mid-match: where match `match_no` stands. Results are
    /// (winner seat, host's battlefield, guest's battlefield); `guest_pick` / `sided` say what the host
    /// already has from the guest for game `game_no`; `first` is who goes first, if settled.
    Catch {
        match_no: u32,
        game_no: u32,
        results: Vec<(usize, String, String)>,
        guest_deck: WireDeck,
        guest_pick: Option<String>,
        sided: bool,
        first: Option<usize>,
    },
    /// Match `n` (the host counts them) starts with these decks.
    /// `id`: the host's match id, so both players log the same match even if one reopens the app (0 from older builds)
    Begin {
        n: u32,
        bo3: bool,
        host_deck: WireDeck,
        guest_deck: WireDeck,
        #[serde(default)]
        id: u64,
    },
    /// Your deck for this game after sideboarding.
    Deck {
        game: u32,
        deck: WireDeck,
    },
    /// Your battlefield for this game (card code).
    Pick {
        game: u32,
        bf: String,
    },
    /// The loser of the last game chose who goes first (a seat).
    First {
        game: u32,
        seat: usize,
    },
    /// The host starts a game: both apps build it from this.
    Start {
        game: u32,
        seed: u64,
        first: usize,
        decks: [rb_engine::replay::RDeck; 2],
    },
    // ---- moves
    /// The host applied move `n` (1-based); the position's digest afterwards.
    Input {
        game: u32,
        n: u32,
        input: Input,
        hash: u64,
    },
    /// The guest asks the host to apply a move.
    Propose {
        game: u32,
        input: Input,
    },
    Reject {
        reason: String,
    },
    /// The guest is out of step: send everything.
    NeedResync,
    /// Everything about the match so far and the game in progress.
    /// The host's copy of game `game_no` of match `match_no` (its Start and every move), for a guest that fell behind.
    Resync {
        match_no: u32,
        game_no: u32,
        start: Box<Msg>,
        inputs: Vec<Input>,
        conceded: Option<usize>,
    },
    // ---- other
    Chat {
        text: String,
    },
    /// `loser` conceded game `game`. The host repeats a guest's concession back, so both apps end it.
    Concede {
        match_no: u32,
        game: u32,
        loser: usize,
    },
    Ping,
    Bye,
    /// A free-for-all or 2v2 table (see `PartyMsg`).
    Party(PartyMsg),
}

/// A seat at an online table, as the host describes it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PSeat {
    /// 0 the host, 1 a friend, 2 the AI
    pub kind: u8,
    pub name: String,
    /// the deck's legend (card code) and name
    pub legend: String,
    pub deck_name: String,
    /// AI level (index into Level::ALL)
    pub level: u8,
    pub ready: bool,
    pub connected: bool,
}

/// Messages for an online free-for-all or 2v2 table. The host runs the game (and the AI seats); each
/// friend proposes their own moves, the host applies them and sends every move to everyone.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum PartyMsg {
    /// host → friend: the table as it stands; `you` is their seat
    Lobby {
        mode: rb_engine::Mode,
        seats: Vec<PSeat>,
        first: u8,
        you: usize,
    },
    /// friend → host: their deck and whether they're ready
    Deck {
        deck: WireDeck,
        ready: bool,
    },
    /// host → friend: the table is full
    Full,
    /// host → everyone: game `game` starts (both apps build it from this)
    Start {
        game: u32,
        seed: u64,
        first: usize,
        mode: rb_engine::Mode,
        decks: Vec<rb_engine::replay::RDeck>,
        names: Vec<String>,
        humans: Vec<bool>,
        you: usize,
    },
    /// host → everyone: move `n` (1-based) and the position's digest after it
    Input {
        game: u32,
        n: u32,
        input: Input,
        hash: u64,
    },
    /// friend → host: please apply this move of mine
    Propose {
        game: u32,
        input: Input,
    },
    /// host → friend: your move didn't apply
    Reject {
        reason: String,
    },
    /// friend → host: my copy is out of step
    NeedResync,
    /// host → friend: the game's start and every move so far
    Resync {
        start: Box<PartyMsg>,
        inputs: Vec<Input>,
    },
    /// host → everyone: back to the table after a game
    Lobbied,
    Chat {
        from: String,
        text: String,
    },
}

/// What the network thread tells the UI.
#[derive(Debug)]
pub enum Ev {
    /// Hosting: the code to give your friend.
    Code(String),
    /// Connected (again, if `resumed`) to someone with this name.
    Connected {
        name: String,
        resumed: bool,
    },
    Msg(Msg),
    /// The connection dropped; the guest is retrying, the host is waiting for it.
    Lost(String),
    /// Gave up, or couldn't connect at all.
    Failed(String),
}

enum Cmd {
    Send(Msg),
    Close,
    #[cfg(test)]
    Drop,
    #[cfg(test)]
    Vanish,
}

pub const LEFT: &str = "Your friend left.";

/// The UI's end of a connection.
pub struct Link {
    tx: tokio::sync::mpsc::UnboundedSender<Cmd>,
    rx: mpsc::Receiver<Ev>,
}
impl Link {
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(Cmd::Send(m));
    }
    pub fn poll(&self) -> Vec<Ev> {
        self.rx.try_iter().collect()
    }
    pub fn close(&self) {
        let _ = self.tx.send(Cmd::Close);
    }
    /// Tests: cut the connection without saying goodbye, as a network drop would.
    #[cfg(test)]
    pub fn drop_line(&self) {
        let _ = self.tx.send(Cmd::Drop);
    }
    /// Tests: the app freezes: the connection stays open but nothing answers.
    #[cfg(test)]
    pub fn vanish(&self) {
        let _ = self.tx.send(Cmd::Vanish);
    }
    /// Two links wired to each other in memory (tests). Both report Connected at once. The handle
    /// can cut the wire (messages are dropped, both sides hear Lost) and restore it (both hear a
    /// resumed Connected), like a dropped connection coming back.
    #[cfg(test)]
    pub fn pair(names: [&str; 2]) -> (Link, Link, Wire) {
        use std::sync::{atomic::AtomicBool, Arc};
        let (atx, arx) = tokio::sync::mpsc::unbounded_channel::<Cmd>();
        let (btx, brx) = tokio::sync::mpsc::unbounded_channel::<Cmd>();
        let (aev, aevr) = mpsc::channel();
        let (bev, bevr) = mpsc::channel();
        let _ = aev.send(Ev::Connected { name: names[1].into(), resumed: false });
        let _ = bev.send(Ev::Connected { name: names[0].into(), resumed: false });
        let cut = Arc::new(AtomicBool::new(false));
        fn pump(mut rx: tokio::sync::mpsc::UnboundedReceiver<Cmd>, to: mpsc::Sender<Ev>, cut: Arc<AtomicBool>) {
            std::thread::spawn(move || {
                while let Some(c) = rx.blocking_recv() {
                    match c {
                        _ if cut.load(std::sync::atomic::Ordering::SeqCst) => {}
                        // round-trip through JSON so the tests catch anything that doesn't serialize
                        Cmd::Send(m) => {
                            let m: Msg = serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
                            if to.send(Ev::Msg(m)).is_err() {
                                break;
                            }
                        }
                        Cmd::Close => {
                            let _ = to.send(Ev::Lost("closed".into()));
                            break;
                        }
                        Cmd::Drop | Cmd::Vanish => {}
                    }
                }
            });
        }
        let w = Wire { cut: cut.clone(), ev: [aev.clone(), bev.clone()], names: [names[0].into(), names[1].into()] };
        pump(arx, bev, cut.clone());
        pump(brx, aev, cut);
        (Link { tx: atx, rx: aevr }, Link { tx: btx, rx: bevr }, w)
    }
}

/// A simulated network for tests: nothing moves until the test steps it. Messages keep their order
/// each way (one stream), each can be delayed, and a cut loses everything in flight.
#[cfg(test)]
pub struct SimNet {
    cmds: [tokio::sync::mpsc::UnboundedReceiver<Cmd>; 2],
    ev: [mpsc::Sender<Ev>; 2],
    names: [String; 2],
    /// (deliver at tick, to whom, message)
    pub flight: std::collections::VecDeque<(u64, usize, Msg)>,
    last: [u64; 2],
    pub up: bool,
    pub closed: [bool; 2],
    pub sent: u64,
}
#[cfg(test)]
impl Link {
    pub fn sim(names: [&str; 2]) -> (Link, Link, SimNet) {
        let (atx, arx) = tokio::sync::mpsc::unbounded_channel::<Cmd>();
        let (btx, brx) = tokio::sync::mpsc::unbounded_channel::<Cmd>();
        let (aev, aevr) = mpsc::channel();
        let (bev, bevr) = mpsc::channel();
        let _ = aev.send(Ev::Connected { name: names[1].into(), resumed: false });
        let _ = bev.send(Ev::Connected { name: names[0].into(), resumed: false });
        let net = SimNet {
            cmds: [arx, brx],
            ev: [aev, bev],
            names: [names[0].into(), names[1].into()],
            flight: Default::default(),
            last: [0; 2],
            up: true,
            closed: [false; 2],
            sent: 0,
        };
        (Link { tx: atx, rx: aevr }, Link { tx: btx, rx: bevr }, net)
    }
}
#[cfg(test)]
impl SimNet {
    /// Pick up what both sides sent (each delayed by `delay()` ticks, order kept) and deliver what's due.
    pub fn step(&mut self, tick: u64, mut delay: impl FnMut() -> u64) {
        for k in 0..2 {
            while let Ok(c) = self.cmds[k].try_recv() {
                match c {
                    Cmd::Send(m) => {
                        if self.up && !self.closed[k] && !self.closed[1 - k] {
                            let m: Msg = serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
                            let at = (tick + delay()).max(self.last[k]);
                            self.last[k] = at;
                            self.sent += 1;
                            self.flight.push_back((at, 1 - k, m));
                        }
                    }
                    Cmd::Close => {
                        if !self.closed[k] {
                            self.closed[k] = true;
                            let _ = self.ev[1 - k].send(Ev::Lost(LEFT.into()));
                        }
                    }
                    Cmd::Drop | Cmd::Vanish => {}
                }
            }
        }
        let mut keep = std::collections::VecDeque::new();
        while let Some((at, to, m)) = self.flight.pop_front() {
            if at <= tick {
                let _ = self.ev[to].send(Ev::Msg(m));
            } else {
                keep.push_back((at, to, m));
            }
        }
        self.flight = keep;
    }
    /// The guest's app is gone (closed or crashed) and a fresh one joins with the same code.
    pub fn new_guest(&mut self) -> Link {
        let (tx, crx) = tokio::sync::mpsc::unbounded_channel::<Cmd>();
        let (etx, rx) = mpsc::channel();
        self.cmds[1] = crx;
        self.ev[1] = etx;
        self.closed = [false; 2];
        self.up = true;
        self.flight.retain(|f| f.1 == 1 && false);
        self.last = [0; 2];
        let _ = self.ev[0].send(Ev::Lost("no reply for 20 seconds".into()));
        let _ = self.ev[0].send(Ev::Connected { name: self.names[1].clone(), resumed: false });
        let _ = self.ev[1].send(Ev::Connected { name: self.names[0].clone(), resumed: false });
        Link { tx, rx }
    }
    pub fn cut(&mut self) {
        if !self.up {
            return;
        }
        self.up = false;
        self.flight.clear();
        for k in 0..2 {
            if !self.closed[k] {
                let _ = self.ev[k].send(Ev::Lost("timed out".into()));
            }
        }
    }
    pub fn restore(&mut self) {
        if self.up {
            return;
        }
        self.up = true;
        for k in 0..2 {
            if !self.closed[k] {
                let _ = self.ev[k].send(Ev::Connected { name: self.names[1 - k].clone(), resumed: true });
            }
        }
    }
}

/// Test handle on an in-memory pair.
#[cfg(test)]
pub struct Wire {
    cut: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ev: [mpsc::Sender<Ev>; 2],
    names: [String; 2],
}
#[cfg(test)]
impl Wire {
    pub fn cut(&self) {
        self.cut.store(true, std::sync::atomic::Ordering::SeqCst);
        for e in &self.ev {
            let _ = e.send(Ev::Lost("timed out".into()));
        }
    }
    pub fn restore(&self) {
        self.cut.store(false, std::sync::atomic::Ordering::SeqCst);
        for (k, e) in self.ev.iter().enumerate() {
            let _ = e.send(Ev::Connected { name: self.names[1 - k].clone(), resumed: true });
        }
    }
}

/// Which build this is: both apps must match (same card data and rules engine).
pub fn build_tag() -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for c in &rb_engine::catalog::catalog().cards {
        c.key.hash(&mut h);
        c.text.hash(&mut h);
    }
    format!("{}/{}/{:x}", env!("CARGO_PKG_VERSION"), rb_engine::replay::VERSION, h.finish() & 0xffff_ffff)
}

/// This computer's user name, for the other player's screen.
/// This app's network key: random, kept in the data folder so a fresh start keeps it (RB_MP_KEY overrides).
pub fn my_key() -> String {
    if let Ok(k) = std::env::var("RB_MP_KEY") {
        return k;
    }
    let p = crate::library::data_dir().join("net_key.txt");
    if let Ok(k) = std::fs::read_to_string(&p) {
        let k = k.trim().to_string();
        if !k.is_empty() {
            return k;
        }
    }
    let k: String = iroh::SecretKey::generate().to_bytes()[..6].iter().map(|b| format!("{b:02x}")).collect();
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(&p, &k);
    k
}
pub fn my_name() -> String {
    let n = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default();
    let n: String = n.chars().filter(|c| !c.is_control()).take(24).collect();
    if n.trim().is_empty() {
        "Player".into()
    } else {
        n
    }
}
/// Chat text: no control characters, at most 200 characters.
pub fn clean_chat(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(200).collect::<String>().trim().to_string()
}

// ------------------------------------------------------------------------- codes
#[derive(Serialize, Deserialize)]
struct CodeBody {
    a: iroh::EndpointAddr,
    s: String,
    n: String,
}
const CODE_PREFIX: &str = "RB1-";

fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut s = String::new();
    for ch in data.chunks(3) {
        let n = ch.iter().enumerate().fold(0u32, |a, (i, &b)| a | (b as u32) << (16 - 8 * i));
        for k in 0..ch.len() + 1 {
            s.push(T[(n >> (18 - 6 * k) & 63) as usize] as char);
        }
    }
    s
}
fn unb64(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        } as u32)
    };
    let b: Vec<u8> = s.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
    let mut out = vec![];
    for ch in b.chunks(4) {
        if ch.len() < 2 {
            return None;
        }
        let mut n = 0u32;
        for (i, &c) in ch.iter().enumerate() {
            n |= val(c)? << (18 - 6 * i);
        }
        for k in 0..ch.len() - 1 {
            out.push((n >> (16 - 8 * k)) as u8);
        }
    }
    Some(out)
}
fn make_code(a: &iroh::EndpointAddr, secret: &str, name: &str) -> String {
    CODE_PREFIX.to_string()
        + &b64(&serde_json::to_vec(&CodeBody { a: a.clone(), s: secret.into(), n: name.into() }).unwrap())
}
fn read_code(code: &str) -> Result<CodeBody, String> {
    let c = code.trim();
    let body = c.strip_prefix(CODE_PREFIX).ok_or("That isn't a game code (it should start with RB1-).")?;
    let bytes = unb64(body).ok_or("The code is damaged: copy it again.")?;
    serde_json::from_slice(&bytes).map_err(|_| "The code is damaged: copy it again.".to_string())
}

// ------------------------------------------------------------------------- frames
async fn write_msg(s: &mut iroh::endpoint::SendStream, m: &Msg) -> Result<(), String> {
    let b = serde_json::to_vec(m).map_err(|e| e.to_string())?;
    s.write_all(&(b.len() as u32).to_le_bytes()).await.map_err(|e| e.to_string())?;
    s.write_all(&b).await.map_err(|e| e.to_string())
}
async fn read_msg(r: &mut iroh::endpoint::RecvStream) -> Result<Msg, String> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len).await.map_err(|e| e.to_string())?;
    let n = u32::from_le_bytes(len) as usize;
    if n > MAX_FRAME {
        return Err("message too large".into());
    }
    let mut b = vec![0u8; n];
    r.read_exact(&mut b).await.map_err(|e| e.to_string())?;
    serde_json::from_slice(&b).map_err(|e| format!("bad message: {e}"))
}

// ------------------------------------------------------------------------- the network thread
/// How the endpoint finds the other side. `Internet` uses n0's address lookup and relays;
/// `Local` only direct addresses (tests on one machine).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Reach {
    Internet,
    Local,
}

async fn endpoint(reach: Reach, accept: bool) -> Result<iroh::Endpoint, String> {
    use iroh::endpoint::presets;
    let alpns = if accept { vec![ALPN.to_vec()] } else { vec![] };
    let b = match reach {
        Reach::Internet => iroh::Endpoint::builder(presets::N0),
        Reach::Local => iroh::Endpoint::builder(presets::Minimal),
    };
    b.alpns(alpns).bind().await.map_err(|e| format!("Couldn't start networking: {e}"))
}

fn spawn<F, Fut>(f: F) -> Link
where
    F: FnOnce(tokio::sync::mpsc::UnboundedReceiver<Cmd>, mpsc::Sender<Ev>) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = ()>,
{
    let (tx, crx) = tokio::sync::mpsc::unbounded_channel();
    let (etx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("multiplayer".into())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio");
            rt.block_on(f(crx, etx));
        })
        .expect("thread");
    Link { tx, rx }
}

/// A guest that passed the handshake (secret, protocol and build checked; Welcome sent).
struct Guest {
    conn: iroh::endpoint::Connection,
    s: iroh::endpoint::SendStream,
    r: iroh::endpoint::RecvStream,
    name: String,
    resume: bool,
    key: String,
}
/// How a session ended.
enum End {
    Closed,
    Lost(String),
    Replaced(Guest),
}

/// One connected session: frames both ways and pings until the connection drops, the UI closes it,
/// or (host) the guest comes back on a new connection, which takes over.
async fn session(
    conn: &iroh::endpoint::Connection,
    mut s: iroh::endpoint::SendStream,
    mut r: iroh::endpoint::RecvStream,
    cmds: &mut tokio::sync::mpsc::UnboundedReceiver<Cmd>,
    ev: &mpsc::Sender<Ev>,
    mut newer: Option<&mut tokio::sync::mpsc::UnboundedReceiver<Guest>>,
) -> End {
    let (in_tx, mut in_rx) = tokio::sync::mpsc::unbounded_channel::<Result<Msg, String>>();
    let reader = tokio::spawn(async move {
        loop {
            let m = read_msg(&mut r).await;
            let stop = m.is_err();
            if in_tx.send(m).is_err() || stop {
                break;
            }
        }
    });
    let mut ping = tokio::time::interval(PING);
    let mut heard = tokio::time::Instant::now();
    let out = loop {
        let next_guest = async {
            match newer.as_mut() {
                Some(rx) => rx.recv().await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            m = in_rx.recv() => match m {
                Some(Ok(Msg::Ping)) => heard = tokio::time::Instant::now(),
                Some(Ok(Msg::Bye)) => break End::Lost(LEFT.to_string()),
                Some(Ok(m)) => { heard = tokio::time::Instant::now(); if ev.send(Ev::Msg(m)).is_err() { break End::Closed; } }
                Some(Err(e)) => break End::Lost(e),
                None => break End::Lost("connection closed".into()),
            },
            c = cmds.recv() => match c {
                Some(Cmd::Send(m)) => { if let Err(e) = write_msg(&mut s, &m).await { break End::Lost(e); } }
                Some(Cmd::Close) | None => { let _ = write_msg(&mut s, &Msg::Bye).await; let _ = s.finish(); break End::Closed; }
                #[cfg(test)]
                Some(Cmd::Drop) => { conn.close(2u32.into(), b"drop"); break End::Lost("dropped".into()); }
                #[cfg(test)]
                Some(Cmd::Vanish) => std::future::pending::<()>().await,
            },
            g = next_guest => if let Some(g) = g { break End::Replaced(g); },
            _ = ping.tick() => {
                if heard.elapsed() > SILENT { break End::Lost("no reply for 20 seconds".into()); }
                if let Err(e) = write_msg(&mut s, &Msg::Ping).await { break End::Lost(e); }
            }
        }
    };
    reader.abort();
    match out {
        End::Closed => {
            conn.close(0u32.into(), b"bye");
            End::Closed
        }
        End::Replaced(g) => {
            conn.close(3u32.into(), b"replaced");
            End::Replaced(g)
        }
        End::Lost(e) => {
            // closed by the other side on purpose (its Bye can be cut short by the close itself)
            let bye = matches!(conn.close_reason(), Some(iroh::endpoint::ConnectionError::ApplicationClosed(ref c)) if c.reason.as_ref() == b"bye");
            End::Lost(if bye { LEFT.into() } else { e })
        }
    }
}

/// The host's side of a new connection: check the Hello, answer Welcome or Refuse.
async fn handshake(incoming: iroh::endpoint::Incoming, secret: &str, build: &str, name: &str) -> Option<Guest> {
    let conn = tokio::time::timeout(Duration::from_secs(20), incoming).await.ok()?.ok()?;
    let (mut s, mut r) = tokio::time::timeout(Duration::from_secs(10), conn.accept_bi()).await.ok()?.ok()?;
    let hello = tokio::time::timeout(Duration::from_secs(10), read_msg(&mut r)).await;
    let Ok(Ok(Msg::Hello { proto, build: theirs, secret: given, name: guest, resume })) = hello else {
        conn.close(1u32.into(), b"hello");
        return None;
    };
    let refuse = if given != secret {
        Some("Wrong code.".to_string())
    } else if proto != PROTO || theirs != build {
        Some(format!("Your apps are different versions ({theirs} vs {build}). Use the same build on both PCs."))
    } else {
        None
    };
    if let Some(reason) = refuse {
        let _ = write_msg(&mut s, &Msg::Refuse { reason }).await;
        let _ = s.finish();
        tokio::time::sleep(Duration::from_millis(300)).await;
        conn.close(1u32.into(), b"refused");
        return None;
    }
    write_msg(&mut s, &Msg::Welcome { name: name.into(), build: build.into() }).await.ok()?;
    let (shown, key) = match guest.split_once('#') {
        Some((a, _)) => (a.to_string(), guest.clone()),
        None => (guest.clone(), guest.clone()),
    };
    Some(Guest {
        conn,
        s,
        r,
        name: shown.chars().filter(|c| !c.is_control()).take(24).collect(),
        resume,
        key: key.chars().filter(|c| !c.is_control()).take(64).collect(),
    })
}

/// What a table host's network thread tells the UI, by friend (`id`s stay with a name across reconnects).
#[derive(Debug)]
pub enum PEv {
    Code(String),
    Joined { id: u32, name: String, resumed: bool },
    Msg { id: u32, msg: Msg },
    Lost { id: u32, why: String },
    Failed(String),
}
enum PCmd {
    To(u32, Msg),
    All(Msg),
    Close,
}

/// The UI's end of a hosted table (several friends at once).
pub struct PartyLink {
    tx: tokio::sync::mpsc::UnboundedSender<PCmd>,
    rx: mpsc::Receiver<PEv>,
}
impl PartyLink {
    pub fn send(&self, id: u32, m: Msg) {
        let _ = self.tx.send(PCmd::To(id, m));
    }
    pub fn broadcast(&self, m: Msg) {
        let _ = self.tx.send(PCmd::All(m));
    }
    pub fn poll(&self) -> Vec<PEv> {
        self.rx.try_iter().collect()
    }
    pub fn close(&self) {
        let _ = self.tx.send(PCmd::Close);
    }
    /// A table with friends wired in memory (tests): the host's end and one `Link` per friend.
    #[cfg(test)]
    pub fn sim(names: &[&str]) -> (PartyLink, Vec<Link>) {
        let (ptx, mut prx) = tokio::sync::mpsc::unbounded_channel::<PCmd>();
        let (pev, pevr) = mpsc::channel::<PEv>();
        let mut links = vec![];
        let mut to_guest: Vec<mpsc::Sender<Ev>> = vec![];
        for (i, n) in names.iter().enumerate() {
            let (gtx, mut grx) = tokio::sync::mpsc::unbounded_channel::<Cmd>();
            let (gev, gevr) = mpsc::channel::<Ev>();
            let _ = gev.send(Ev::Connected { name: "Host".into(), resumed: false });
            let _ = pev.send(PEv::Joined { id: i as u32, name: n.to_string(), resumed: false });
            to_guest.push(gev);
            let up = pev.clone();
            std::thread::spawn(move || {
                while let Some(c) = grx.blocking_recv() {
                    match c {
                        Cmd::Send(m) => {
                            let m: Msg = serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
                            if up.send(PEv::Msg { id: i as u32, msg: m }).is_err() {
                                break;
                            }
                        }
                        Cmd::Close => {
                            let _ = up.send(PEv::Lost { id: i as u32, why: LEFT.into() });
                            break;
                        }
                        _ => {}
                    }
                }
            });
            links.push(Link { tx: gtx, rx: gevr });
        }
        std::thread::spawn(move || {
            while let Some(c) = prx.blocking_recv() {
                let rt = |m: &Msg| -> Msg { serde_json::from_slice(&serde_json::to_vec(m).unwrap()).unwrap() };
                match c {
                    PCmd::To(id, m) => {
                        if let Some(t) = to_guest.get(id as usize) {
                            let _ = t.send(Ev::Msg(rt(&m)));
                        }
                    }
                    PCmd::All(m) => {
                        for t in &to_guest {
                            let _ = t.send(Ev::Msg(rt(&m)));
                        }
                    }
                    PCmd::Close => {
                        for t in &to_guest {
                            let _ = t.send(Ev::Lost(LEFT.into()));
                        }
                        break;
                    }
                }
            }
        });
        (PartyLink { tx: ptx, rx: pevr }, links)
    }
}

/// Host a table for up to `max` friends. Friends join with the code (`join`, same as a 1v1 game);
/// one that drops comes back with the same code and name and keeps their seat.
pub fn party_host(name: String, reach: Reach, max: usize) -> PartyLink {
    let (tx, mut crx) = tokio::sync::mpsc::unbounded_channel::<PCmd>();
    let (ev, rx) = mpsc::channel::<PEv>();
    std::thread::Builder::new().name("table".into()).spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio");
        rt.block_on(async move {
            let ep = match endpoint(reach, true).await { Ok(e) => e, Err(e) => { let _ = ev.send(PEv::Failed(e)); return; } };
            if reach == Reach::Internet { let _ = tokio::time::timeout(Duration::from_secs(10), ep.online()).await; }
            let secret: String = iroh::SecretKey::generate().to_bytes()[..16].iter().map(|b| format!("{b:02x}")).collect();
            let _ = ev.send(PEv::Code(make_code(&ep.addr(), &secret, &name)));
            let build = build_tag();
            let (gtx, mut grx) = tokio::sync::mpsc::unbounded_channel::<Guest>();
            {
                let (ep, secret, build, name) = (ep.clone(), secret.clone(), build.clone(), name.clone());
                tokio::spawn(async move {
                    while let Some(incoming) = ep.accept().await {
                        let (secret, build, name, gtx) = (secret.clone(), build.clone(), name.clone(), gtx.clone());
                        tokio::spawn(async move { if let Some(g) = handshake(incoming, &secret, &build, &name).await { let _ = gtx.send(g); } });
                    }
                });
            }
            // friends by id: (name, the session's commands)
            // (key, the session's commands, which connection is the current one)
            let mut friends: Vec<(String, Option<tokio::sync::mpsc::UnboundedSender<Cmd>>, std::sync::Arc<std::sync::atomic::AtomicU64>)> = vec![];
            loop {
                tokio::select! {
                    g = grx.recv() => {
                        let Some(g) = g else { let _ = ev.send(PEv::Failed("Networking stopped.".into())); return; };
                        let known = friends.iter().position(|f| f.0 == g.key);
                        let id = match known { Some(i) => i, None if friends.len() < max => { friends.push((g.key.clone(), None, Default::default())); friends.len() - 1 } None => {
                            // full: say so and let them go
                            let (ctx, mut crx2) = tokio::sync::mpsc::unbounded_channel::<Cmd>();
                            let _ = ctx.send(Cmd::Send(Msg::Party(PartyMsg::Full)));
                            // give the message time to arrive before the goodbye closes the connection
                            tokio::spawn(async move { tokio::time::sleep(Duration::from_millis(1500)).await; drop(ctx); });
                            tokio::spawn(async move { let (etx, _erx) = mpsc::channel::<Ev>(); let _ = session(&g.conn, g.s, g.r, &mut crx2, &etx, None).await; });
                            continue;
                        } };
                        let (ctx, mut crx2) = tokio::sync::mpsc::unbounded_channel::<Cmd>();
                        // the old connection (if any) is dropped: its session ends when its commands do
                        friends[id].1 = Some(ctx);
                        let (etx, erx) = mpsc::channel::<Ev>();
                        let up = ev.clone();
                        let idu = id as u32;
                        // a newer connection makes this one's end not worth reporting
                        let cur = friends[id].2.clone();
                        let gen = cur.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                        std::thread::spawn(move || { for e in erx { if let Ev::Msg(m) = e { if up.send(PEv::Msg { id: idu, msg: m }).is_err() { break; } } } });
                        let up = ev.clone();
                        tokio::spawn(async move {
                            match session(&g.conn, g.s, g.r, &mut crx2, &etx, None).await {
                                End::Lost(why) => { if cur.load(std::sync::atomic::Ordering::SeqCst) == gen { let _ = up.send(PEv::Lost { id: idu, why }); } }
                                End::Closed | End::Replaced(_) => {}
                            }
                        });
                        let _ = ev.send(PEv::Joined { id: idu, name: g.name.clone(), resumed: known.is_some() });
                    }
                    c = crx.recv() => match c {
                        Some(PCmd::To(id, m)) => { if let Some((_, Some(t), _)) = friends.get(id as usize) { let _ = t.send(Cmd::Send(m)); } }
                        Some(PCmd::All(m)) => { for (_, t, _) in &friends { if let Some(t) = t { let _ = t.send(Cmd::Send(m.clone())); } } }
                        Some(PCmd::Close) | None => { for (_, t, _) in &friends { if let Some(t) = t { let _ = t.send(Cmd::Close); } } tokio::time::sleep(Duration::from_millis(200)).await; ep.close().await; return; }
                    },
                }
            }
        });
    }).expect("thread");
    PartyLink { tx, rx }
}

/// Host a game: reports the code, then plays with one guest at a time. Connections are accepted all
/// the time: a guest coming back (after a drop, or from a fresh app) takes over from its old
/// connection right away; anyone without the code is turned away without disturbing the game.
pub fn host(name: String, reach: Reach) -> Link {
    spawn(move |mut cmds, ev| async move {
        let ep = match endpoint(reach, true).await {
            Ok(e) => e,
            Err(e) => {
                let _ = ev.send(Ev::Failed(e));
                return;
            }
        };
        if reach == Reach::Internet {
            let _ = tokio::time::timeout(Duration::from_secs(10), ep.online()).await;
        }
        // the room secret: 16 random bytes from the system's secure generator (via a fresh iroh key)
        let secret: String = iroh::SecretKey::generate().to_bytes()[..16].iter().map(|b| format!("{b:02x}")).collect();
        let _ = ev.send(Ev::Code(make_code(&ep.addr(), &secret, &name)));
        let build = build_tag();
        let (gtx, mut grx) = tokio::sync::mpsc::unbounded_channel::<Guest>();
        {
            let (ep, secret, build, name) = (ep.clone(), secret.clone(), build.clone(), name.clone());
            tokio::spawn(async move {
                while let Some(incoming) = ep.accept().await {
                    let (secret, build, name, gtx) = (secret.clone(), build.clone(), name.clone(), gtx.clone());
                    tokio::spawn(async move {
                        if let Some(g) = handshake(incoming, &secret, &build, &name).await {
                            let _ = gtx.send(g);
                        }
                    });
                }
            });
        }
        let mut had_guest = false;
        let mut pending: Option<Guest> = None;
        loop {
            // wait for a guest, while still taking (and dropping) the UI's messages
            let g = match pending.take() {
                Some(g) => g,
                None => loop {
                    tokio::select! {
                        g = grx.recv() => match g { Some(g) => break g, None => { let _ = ev.send(Ev::Failed("Networking stopped.".into())); return; } },
                        c = cmds.recv() => match c { Some(Cmd::Close) | None => { ep.close().await; return; } Some(_) => {} },
                    }
                },
            };
            let _ = ev.send(Ev::Connected { name: g.name.clone(), resumed: g.resume && had_guest });
            had_guest = true;
            match session(&g.conn, g.s, g.r, &mut cmds, &ev, Some(&mut grx)).await {
                End::Closed => {
                    ep.close().await;
                    return;
                }
                End::Lost(e) => {
                    let _ = ev.send(Ev::Lost(e));
                }
                End::Replaced(n) => pending = Some(n),
            }
        }
    })
}

/// Join a friend's game with their code; reconnects on its own if the connection drops.
pub fn join(code: String, name: String, reach: Reach) -> Link {
    // a table host tells friends apart (and knows one coming back) by this app's key after the '#'
    let name = if name.contains('#') { name } else { format!("{name}#{}", my_key()) };
    spawn(move |mut cmds, ev| async move {
        let body = match read_code(&code) {
            Ok(b) => b,
            Err(e) => {
                let _ = ev.send(Ev::Failed(e));
                return;
            }
        };
        let ep = match endpoint(reach, false).await {
            Ok(e) => e,
            Err(e) => {
                let _ = ev.send(Ev::Failed(e));
                return;
            }
        };
        let build = build_tag();
        let mut resumed = false;
        let mut lost_at: Option<tokio::time::Instant> = None;
        loop {
            if cmds.is_closed() {
                ep.close().await;
                return;
            }
            let attempt = async {
                let conn = tokio::time::timeout(Duration::from_secs(25), ep.connect(body.a.clone(), ALPN))
                    .await
                    .map_err(|_| "timed out".to_string())?
                    .map_err(|e| e.to_string())?;
                let (mut s, mut r) = conn.open_bi().await.map_err(|e| e.to_string())?;
                write_msg(
                    &mut s,
                    &Msg::Hello {
                        proto: PROTO,
                        build: build.clone(),
                        secret: body.s.clone(),
                        name: name.clone(),
                        resume: resumed,
                    },
                )
                .await?;
                match tokio::time::timeout(Duration::from_secs(10), read_msg(&mut r))
                    .await
                    .map_err(|_| "no answer".to_string())??
                {
                    Msg::Welcome { name, .. } => Ok((conn, s, r, name)),
                    Msg::Refuse { reason } => Err(format!("refused: {reason}")),
                    _ => Err("unexpected answer".into()),
                }
            };
            match attempt.await {
                Ok((conn, s, r, host_name)) => {
                    let _ = ev.send(Ev::Connected {
                        name: host_name.chars().filter(|c| !c.is_control()).take(24).collect(),
                        resumed,
                    });
                    match session(&conn, s, r, &mut cmds, &ev, None).await {
                        End::Closed | End::Replaced(_) => {
                            ep.close().await;
                            return;
                        }
                        End::Lost(e) if e == LEFT => {
                            let _ = ev.send(Ev::Failed("Your friend stopped hosting.".into()));
                            ep.close().await;
                            return;
                        }
                        End::Lost(e) => {
                            let _ = ev.send(Ev::Lost(e));
                            resumed = true;
                            lost_at = Some(tokio::time::Instant::now());
                        }
                    }
                }
                Err(e) if e.starts_with("refused: ") => {
                    let _ = ev.send(Ev::Failed(e.trim_start_matches("refused: ").to_string()));
                    return;
                }
                Err(e) => {
                    // first try: one failure is enough to report; after a drop: keep trying for a while
                    match lost_at {
                        None if !resumed => {
                            let _ = ev.send(Ev::Failed(format!("Couldn't reach your friend's game ({e}). Check the code, and that their app is still hosting.")));
                            return;
                        }
                        Some(t) if t.elapsed() > RETRY_FOR => {
                            let _ = ev.send(Ev::Failed("Lost the connection and couldn't get it back.".into()));
                            return;
                        }
                        _ => {}
                    }
                    // wait a little, still draining the UI's messages
                    let pause = tokio::time::sleep(Duration::from_secs(2));
                    tokio::pin!(pause);
                    loop {
                        tokio::select! { _ = &mut pause => break, c = cmds.recv() => if matches!(c, Some(Cmd::Close) | None) { ep.close().await; return; } }
                    }
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[track_caller]
    fn wait(l: &Link, secs: u64, f: impl Fn(&Ev) -> bool) -> Vec<Ev> {
        let t = std::time::Instant::now();
        let mut seen = vec![];
        while t.elapsed() < Duration::from_secs(secs) {
            for e in l.poll() {
                let hit = f(&e);
                seen.push(e);
                if hit {
                    return seen;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("timed out; saw {seen:?}");
    }

    #[track_caller]
    fn pwait(l: &PartyLink, secs: u64, f: impl Fn(&PEv) -> bool) -> Vec<PEv> {
        let t = std::time::Instant::now();
        let mut seen = vec![];
        while t.elapsed() < Duration::from_secs(secs) {
            for e in l.poll() {
                let hit = f(&e);
                seen.push(e);
                if hit {
                    return seen;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("timed out; saw {seen:?}");
    }

    /// A real table host on this machine: two friends join, messages go to one or all, a third
    /// friend is told the table is full, and a friend who drops comes back as the same friend.
    #[test]
    fn a_real_table_on_this_machine() {
        let h = party_host("Host".into(), Reach::Local, 2);
        let code = match pwait(&h, 20, |e| matches!(e, PEv::Code(_))).pop().unwrap() {
            PEv::Code(c) => c,
            _ => unreachable!(),
        };
        let ann = join(code.clone(), "Ann#k1".into(), Reach::Local);
        wait(&ann, 30, |e| matches!(e, Ev::Connected { name, .. } if name == "Host"));
        let j = pwait(&h, 30, |e| matches!(e, PEv::Joined { .. }));
        let ann_id = match j.last() {
            Some(PEv::Joined { id, name, resumed }) => {
                assert_eq!((name.as_str(), *resumed), ("Ann", false), "the key isn't shown");
                *id
            }
            _ => unreachable!(),
        };
        let bob = join(code.clone(), "Bob#k2".into(), Reach::Local);
        wait(&bob, 30, |e| matches!(e, Ev::Connected { .. }));
        let j = pwait(&h, 30, |e| matches!(e, PEv::Joined { .. }));
        let bob_id = match j.last() {
            Some(PEv::Joined { id, .. }) => *id,
            _ => unreachable!(),
        };
        assert_ne!(ann_id, bob_id);
        // to one, to all, and back
        h.send(bob_id, Msg::Party(PartyMsg::Lobbied));
        h.broadcast(Msg::Chat { text: "welcome".into() });
        wait(&bob, 20, |e| matches!(e, Ev::Msg(Msg::Party(PartyMsg::Lobbied))));
        let seen = wait(&ann, 20, |e| matches!(e, Ev::Msg(Msg::Chat { .. })));
        assert!(!seen.iter().any(|e| matches!(e, Ev::Msg(Msg::Party(PartyMsg::Lobbied)))), "only Bob got that one");
        ann.send(Msg::Party(PartyMsg::NeedResync));
        pwait(&h, 20, |e| matches!(e, PEv::Msg { id, msg: Msg::Party(PartyMsg::NeedResync) } if *id == ann_id));
        // a third friend: full
        let cy = join(code.clone(), "Cy#k3".into(), Reach::Local);
        wait(&cy, 30, |e| matches!(e, Ev::Msg(Msg::Party(PartyMsg::Full))));
        // Ann's line drops; she comes back on her own, as the same friend
        ann.drop_line();
        let j = pwait(&h, 60, |e| matches!(e, PEv::Joined { id, .. } if *id == ann_id));
        assert!(matches!(j.last(), Some(PEv::Joined { resumed: true, .. })));
        wait(&ann, 30, |e| matches!(e, Ev::Connected { resumed: true, .. }));
        // the old connection ending later isn't reported as her leaving
        std::thread::sleep(Duration::from_millis(1500));
        assert!(!h.poll().iter().any(|e| matches!(e, PEv::Lost { id, .. } if *id == ann_id)));
        h.send(ann_id, Msg::Chat { text: "back".into() });
        wait(&ann, 20, |e| matches!(e, Ev::Msg(Msg::Chat { text }) if text == "back"));
        h.close();
        ann.close();
        bob.close();
        cy.close();
    }

    #[test]
    fn codes_round_trip_and_reject_junk() {
        for n in 0..40u8 {
            let d: Vec<u8> = (0..n).map(|i| i.wrapping_mul(37).wrapping_add(n)).collect();
            assert_eq!(unb64(&b64(&d)).unwrap(), d);
        }
        assert!(read_code("hello").is_err());
        assert!(read_code("RB1-!!!").is_err());
        assert_eq!(clean_chat("  gg\n\u{7}wp  "), "ggwp");
    }

    #[test]
    fn a_real_connection_on_this_machine() {
        let h = host("Host".into(), Reach::Local);
        let code = match wait(&h, 20, |e| matches!(e, Ev::Code(_))).pop().unwrap() {
            Ev::Code(c) => c,
            _ => unreachable!(),
        };
        // a wrong secret is turned away
        let mut bad = read_code(&code).unwrap();
        bad.s = "00".into();
        let bad_code = make_code(&bad.a, &bad.s, &bad.n);
        let intruder = join(bad_code, "Mallory".into(), Reach::Local);
        let e = wait(&intruder, 30, |e| matches!(e, Ev::Failed(_)));
        assert!(matches!(e.last(), Some(Ev::Failed(r)) if r.contains("Wrong code")), "{e:?}");
        // the real guest gets in, and messages flow both ways
        let h_code = code.clone();
        let g = join(code, "Guest".into(), Reach::Local);
        wait(&g, 30, |e| matches!(e, Ev::Connected { name, .. } if name == "Host"));
        wait(&h, 30, |e| matches!(e, Ev::Connected { name, .. } if name == "Guest"));
        g.send(Msg::Chat { text: "gl hf".into() });
        wait(&h, 10, |e| matches!(e, Ev::Msg(Msg::Chat { text }) if text == "gl hf"));
        h.send(Msg::Pick { game: 1, bf: "OGN-275".into() });
        wait(&g, 10, |e| matches!(e, Ev::Msg(Msg::Pick { game: 1, .. })));
        // a dropped line: both hear it, the guest dials back by itself, and the host takes it back as the same player
        g.drop_line();
        let ge = wait(&g, 40, |e| matches!(e, Ev::Connected { resumed: true, .. }));
        let he = wait(&h, 40, |e| matches!(e, Ev::Connected { name, resumed: true } if name == "Guest"));
        assert!(
            ge.iter().any(|e| matches!(e, Ev::Lost(_))) && he.iter().any(|e| matches!(e, Ev::Lost(_))),
            "both heard the drop first: {ge:?} {he:?}"
        );
        h.send(Msg::Chat { text: "wb".into() });
        wait(&g, 10, |e| matches!(e, Ev::Msg(Msg::Chat { text }) if text == "wb"));
        // a frozen app (connection open, nothing answering) and a fresh one joining: the new one takes over at once
        g.vanish();
        std::thread::sleep(Duration::from_millis(300));
        let t = std::time::Instant::now();
        let g3 = join(h_code.clone(), "Guest".into(), Reach::Local);
        wait(&g3, 15, |e| matches!(e, Ev::Connected { .. }));
        wait(&h, 15, |e| matches!(e, Ev::Connected { name, resumed: false } if name == "Guest"));
        assert!(t.elapsed() < Duration::from_secs(10), "took over in {:?}, not after the 20 s silence", t.elapsed());
        h.send(Msg::Chat { text: "hi again".into() });
        wait(&g3, 10, |e| matches!(e, Ev::Msg(Msg::Chat { text }) if text == "hi again"));
        g3.send(Msg::Chat { text: "back".into() });
        wait(&h, 10, |e| matches!(e, Ev::Msg(Msg::Chat { text }) if text == "back"));
        let g = g3;
        // leaving: the host hears it and waits; the host leaving ends the guest's link
        g.close();
        wait(&h, 30, |e| matches!(e, Ev::Lost(_)));
        let g2 = join(
            make_code(&read_code(&h_code).unwrap().a, &read_code(&h_code).unwrap().s, "Host"),
            "Guest".into(),
            Reach::Local,
        );
        wait(&g2, 30, |e| matches!(e, Ev::Connected { .. }));
        h.close();
        let e = wait(&g2, 30, |e| matches!(e, Ev::Failed(_)));
        assert!(matches!(e.last(), Some(Ev::Failed(r)) if r.contains("stopped hosting")), "{e:?}");
    }
}
#[cfg(test)]
mod party_sim_tests {
    use super::*;
    #[test]
    fn the_sim_table_carries_messages_both_ways() {
        let (h, gs) = PartyLink::sim(&["Ann", "Bob"]);
        std::thread::sleep(std::time::Duration::from_millis(50));
        let ev = h.poll();
        assert_eq!(ev.iter().filter(|e| matches!(e, PEv::Joined { .. })).count(), 2);
        h.send(1, Msg::Party(PartyMsg::Full));
        h.broadcast(Msg::Chat { text: "hi".into() });
        gs[0].send(Msg::Party(PartyMsg::NeedResync));
        std::thread::sleep(std::time::Duration::from_millis(50));
        let a: Vec<Ev> = gs[0].poll();
        let b: Vec<Ev> = gs[1].poll();
        assert!(
            a.iter().any(|e| matches!(e, Ev::Msg(Msg::Chat { .. })))
                && !a.iter().any(|e| matches!(e, Ev::Msg(Msg::Party(PartyMsg::Full)))),
            "{a:?}"
        );
        assert!(b.iter().any(|e| matches!(e, Ev::Msg(Msg::Party(PartyMsg::Full)))), "{b:?}");
        assert!(h.poll().iter().any(|e| matches!(e, PEv::Msg { id: 0, msg: Msg::Party(PartyMsg::NeedResync) })));
    }
}
