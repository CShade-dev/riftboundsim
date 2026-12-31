//! The learned position judge: a small network that reads a 1v1 position and says how likely a
//! player is to win from it. Hard uses it at the end of its look-aheads instead of the hand-set
//! weights (`ai::evaluate`), once one has earned its place (`train`).
//!
//! **What it reads** (`read`): for each side the cards in hand, units (at base, at a battlefield),
//! gear, legend, facedown cards and battlefields held, each through a learned row of numbers, plus
//! plain counts (points, Might, runes...). It's only ever asked about guessed worlds, so seeing
//! "the opponent's hand" there isn't peeking.
//!
//! **Cards it hasn't met:** every card also counts through what kind of card it is (type, cost,
//! Might), and training hides a card's own row now and then, so the general rows learn to stand
//! in for it.
//!
//! **Where it's asked:** only as a turn has just changed hands, which is where look-aheads end and
//! the only kind of position it's trained on.

use crate::ai;
use crate::cards::{catalog_len, def, CType, Cid};
use crate::game::{Game, Loc, Mode};
use serde::{Deserialize, Serialize};
use std::sync::{OnceLock, RwLock};

/// Numbers per card row.
pub const H: usize = 32;
/// Plain counts, and the second layer.
pub const D: usize = 56;
const L: usize = 32;
const IN: usize = 2 * H + D;
/// Where a card can be: hand, base, battlefield, gear, legend, facedown, battlefield held.
const ZONES: usize = 7;
/// Rows that stand for a kind of card: zone x (type, cost), and units by Might and place.
const KINDS: usize = ZONES * 32;
const MIGHTS: usize = 2 * 2 * 10;
const SHARED: usize = KINDS + MIGHTS;

fn rows() -> usize {
    SHARED + ZONES * catalog_len()
}

/// A position as the network reads it, from one player's side.
#[derive(Clone, Debug)]
pub struct Pos {
    /// each side's rows (yours, theirs)
    pub cards: [Vec<u16>; 2],
    pub x: [f32; D],
    /// did that player win?
    pub won: f32,
    /// what to learn from it: the result, tempered by how the next positions were judged
    /// (`train::temper`), so one lucky ending doesn't teach the whole game the wrong lesson
    pub aim: f32,
}

impl Pos {
    /// Do the hand-set weights name the winner?
    pub fn hand_set_is_right(&self) -> bool {
        (self.x[52] > 0.0) == (self.won > 0.5)
    }
}

fn kind(zone: usize, id: Cid) -> usize {
    let d = def(id);
    let t = match d.ctype {
        CType::Unit => 0,
        CType::Gear => 1,
        CType::Spell => 2,
        _ => 3,
    };
    zone * 32 + t * 8 + d.energy.clamp(0, 7) as usize
}

/// Read a position for `pi` (1v1 only).
pub fn read(g: &Game, pi: usize) -> Pos {
    let mut cards = [Vec::with_capacity(48), Vec::with_capacity(48)];
    let mut x = [0.0f32; D];
    let n = catalog_len();
    let bfs = g.bfs.len().max(1) as f32;
    for (k, s) in [pi, 1 - pi].into_iter().enumerate() {
        let p = &g.players[s];
        let v = &mut cards[k];
        let mut put = |zone: usize, id: Cid| {
            v.push(kind(zone, id) as u16);
            v.push((SHARED + zone * n + id.idx()) as u16);
        };
        p.hand.iter().chain(p.champion.iter()).for_each(|c| put(0, c.id));
        p.gear.iter().for_each(|c| put(3, c.id));
        put(4, p.legend.id);
        for b in &g.bfs {
            b.facedown.iter().chain(b.facedown2.iter()).filter(|f| f.owner == s).for_each(|f| put(5, f.card.id));
            if b.ctrl == Some(s) {
                put(6, b.id);
            }
        }
        let (mut might, mut at_bf, mut ready, mut count, mut hurt) = (0, 0, 0, 0, 0);
        let mut mights = vec![];
        for u in g.units().into_iter().filter(|u| u.ctrl == s) {
            let bf = matches!(g.loc_of(u.uid), Some(Loc::Bf(_)));
            put(if bf { 2 } else { 1 }, u.id);
            let m = g.might(u);
            might += m;
            count += 1;
            hurt += u.damage;
            at_bf += if bf { m } else { 0 };
            ready += if u.exhausted { 0 } else { m };
            mights.push(KINDS + usize::from(bf) * 20 + usize::from(u.exhausted) * 10 + m.clamp(0, 9) as usize);
        }
        v.extend(mights.into_iter().map(|m| m as u16));
        let held = g.bfs.iter().filter(|b| b.ctrl == Some(s)).count() as f32;
        let q = &mut x[k * 25..][..25];
        q[p.points.clamp(0, 9) as usize] = 1.0;
        q[10] = p.points as f32 / 8.0;
        q[11] = held / bfs;
        q[12] = might as f32 / 15.0;
        q[13] = at_bf as f32 / 15.0;
        q[14] = ready as f32 / 15.0;
        q[15] = count as f32 / 5.0;
        q[16] = hurt as f32 / 5.0;
        q[17] = (p.hand.len() + usize::from(p.champion.is_some())) as f32 / 6.0;
        q[18] = p.runes.len() as f32 / 10.0;
        q[19] = p.runes.iter().filter(|r| !r.exhausted).count() as f32 / 10.0;
        q[20] = p.gear.len() as f32 / 4.0;
        q[21] = p.deck.len() as f32 / 30.0;
        q[22] = p.xp.clamp(0, 20) as f32 / 10.0;
        q[23] = f32::from(held as usize == g.bfs.len());
        q[24] = f32::from(u8::from(might == 0));
    }
    x[50] = if g.active == pi { 1.0 } else { -1.0 };
    x[51] = (g.turn_num as f32 / 20.0).min(2.0);
    // the hand-set reading: a good first guess to correct
    x[52] = (ai::evaluate(g, pi) / 200.0).clamp(-3.0, 3.0) as f32;
    x[53] = (ai::xp_value(g, pi, true) - ai::xp_value(g, 1 - pi, true)) as f32 / 10.0;
    x[54] = x[50] * x[11];
    x[55] = x[50] * x[36];
    Pos { cards, x, won: 0.0, aim: 0.0 }
}

/// Every number the network has, in one list: card rows, their bias, layer 1 and its bias, layer 2,
/// a straight line from the plain counts, and the last bias.
#[derive(Clone)]
pub struct Net {
    w: Vec<f32>,
    /// rows of cards seen in training
    pub games: u64,
    /// versions that won their place, this one included
    pub gen: u32,
}
impl PartialEq for Net {
    fn eq(&self, o: &Net) -> bool {
        std::ptr::eq(self, o) || self.w == o.w
    }
}
impl std::fmt::Debug for Net {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Net(v{}, {} games)", self.gen, self.games)
    }
}
/// Where each part starts.
#[derive(Clone, Copy)]
struct At {
    rb: usize,
    l1: usize,
    b1: usize,
    l2: usize,
    sk: usize,
    b2: usize,
    end: usize,
}
fn at() -> At {
    let rb = rows() * H;
    let l1 = rb + H;
    let b1 = l1 + IN * L;
    let l2 = b1 + L;
    let sk = l2 + L;
    let b2 = sk + D;
    At { rb, l1, b1, l2, sk, b2, end: b2 + 1 }
}
fn sig(z: f32) -> f32 {
    1.0 / (1.0 + (-z).exp())
}

struct Work {
    input: [f32; IN],
    mid: [f32; L],
}

impl Net {
    pub fn fresh(seed: u64) -> Net {
        let a = at();
        let mut r = crate::belief::Rng(seed ^ 0xB2A1);
        let mut u = |s: f32| ((r.next() >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0) * s;
        let mut w = vec![0.0; a.end];
        // (a card's own row starts at nothing: until it's learned, its kind speaks for it)
        w[..SHARED * H].iter_mut().for_each(|x| *x = u(0.08));
        w[a.rb..a.l1].iter_mut().for_each(|x| *x = 0.1);
        w[a.l1..a.b1].iter_mut().for_each(|x| *x = u(0.14));
        w[a.l2..a.sk].iter_mut().for_each(|x| *x = u(0.2));
        w[a.sk + 52] = 1.0;
        Net { w, games: 0, gen: 0 }
    }
    /// Tells two networks apart.
    pub fn id(&self) -> u64 {
        self.w.iter().fold(0xCBF2_9CE4_8422_2325, |h, x| (h ^ x.to_bits() as u64).wrapping_mul(0x100_0000_01B3)) | 1
    }
    fn forward(&self, p: &Pos, skip: &dyn Fn(usize, u16) -> bool, k: &mut Work) -> f32 {
        let a = at();
        let w = &self.w;
        for s in 0..2 {
            let acc = &mut k.input[s * H..][..H];
            acc.copy_from_slice(&w[a.rb..a.l1]);
            for &r in &p.cards[s] {
                if !skip(s, r) {
                    for (x, y) in acc.iter_mut().zip(&w[r as usize * H..][..H]) {
                        *x += y;
                    }
                }
            }
            // (a soft cap keeps a wide board from running away)
            acc.iter_mut().for_each(|x| *x = x.clamp(0.0, 4.0));
        }
        k.input[2 * H..].copy_from_slice(&p.x);
        let mut z = w[a.b2];
        for (x, y) in p.x.iter().zip(&w[a.sk..a.b2]) {
            z += x * y;
        }
        for (j, m) in k.mid.iter_mut().enumerate() {
            let mut t = w[a.b1 + j];
            for (x, y) in k.input.iter().zip(&w[a.l1 + j * IN..][..IN]) {
                t += x * y;
            }
            *m = t.max(0.0);
            z += *m * w[a.l2 + j];
        }
        z
    }
    /// The chance that the player whose side `p` was read from wins.
    pub fn chance(&self, p: &Pos) -> f32 {
        sig(self.forward(p, &|_, _| false, &mut Work { input: [0.0; IN], mid: [0.0; L] }))
    }
    pub fn value(&self, g: &Game, pi: usize) -> f64 {
        match g.winner {
            Some(w) => f64::from(u8::from(w == pi)),
            None => self.chance(&read(g, pi)) as f64,
        }
    }
    /// (log loss, share of winners named) over some positions.
    pub fn score(&self, v: &[Pos]) -> (f64, f64) {
        let (mut l, mut ok) = (0.0, 0.0);
        for p in v {
            let c = self.chance(p).clamp(1e-5, 1.0 - 1e-5) as f64;
            let y = p.won as f64;
            l -= y * c.ln() + (1.0 - y) * (1.0 - c).ln();
            ok += f64::from(u8::from((c > 0.5) == (y > 0.5)));
        }
        let n = v.len().max(1) as f64;
        (l / n, ok / n)
    }
}

/// Adam, touching only the card rows a batch used.
pub struct Trainer {
    m: Vec<f32>,
    v: Vec<f32>,
    g: Vec<f32>,
    t: i32,
    used: Vec<u16>,
    mark: Vec<bool>,
    rng: crate::belief::Rng,
}
/// How often a card's own row is hidden in training.
const HIDE: u64 = 12;
pub const BATCH: usize = 512;

impl Trainer {
    pub fn new(seed: u64) -> Trainer {
        let n = at().end;
        Trainer {
            m: vec![0.0; n],
            v: vec![0.0; n],
            g: vec![0.0; n],
            t: 0,
            used: vec![],
            mark: vec![false; rows()],
            rng: crate::belief::Rng(seed ^ 0x7241),
        }
    }
    /// One step on a batch; returns its mean log loss.
    pub fn step(&mut self, net: &mut Net, batch: &[&Pos], rate: f32) -> f32 {
        let a = at();
        let mut k = Work { input: [0.0; IN], mid: [0.0; L] };
        let mut loss = 0.0;
        let scale = 1.0 / batch.len().max(1) as f32;
        for p in batch {
            let salt = self.rng.next();
            let skip = move |s: usize, r: u16| {
                r as usize >= SHARED
                    && (salt ^ (r as u64 + 1 + s as u64 * 65_536).wrapping_mul(0x9E37_79B9_7F4A_7C15))
                        .wrapping_mul(0xBF58_476D_1CE4_E5B9)
                        >> 32
                        & 0xFF
                        < HIDE * 256 / 100
            };
            let z = net.forward(p, &skip, &mut k);
            let c = sig(z);
            loss -= p.aim * c.max(1e-6).ln() + (1.0 - p.aim) * (1.0 - c).max(1e-6).ln();
            let d = (c - p.aim) * scale;
            self.g[a.b2] += d;
            for (g, x) in self.g[a.sk..a.b2].iter_mut().zip(&p.x) {
                *g += d * x;
            }
            let mut back = [0.0f32; 2 * H];
            for j in 0..L {
                if k.mid[j] <= 0.0 {
                    continue;
                }
                self.g[a.l2 + j] += d * k.mid[j];
                let e = d * net.w[a.l2 + j];
                self.g[a.b1 + j] += e;
                for (g, x) in self.g[a.l1 + j * IN..][..IN].iter_mut().zip(&k.input) {
                    *g += e * x;
                }
                for (b, w) in back.iter_mut().zip(&net.w[a.l1 + j * IN..][..2 * H]) {
                    *b += e * w;
                }
            }
            for s in 0..2 {
                let b = &mut back[s * H..][..H];
                for (b, x) in b.iter_mut().zip(&k.input[s * H..][..H]) {
                    if *x <= 0.0 || *x >= 4.0 {
                        *b = 0.0;
                    }
                }
                for (g, b) in self.g[a.rb..a.l1].iter_mut().zip(b.iter()) {
                    *g += b;
                }
                for &r in p.cards[s].iter().filter(|&&r| !skip(s, r)) {
                    if !self.mark[r as usize] {
                        self.mark[r as usize] = true;
                        self.used.push(r);
                    }
                    for (g, b) in self.g[r as usize * H..][..H].iter_mut().zip(b.iter()) {
                        *g += b;
                    }
                }
            }
        }
        self.t += 1;
        let (c1, c2) = (1.0 - 0.9f32.powi(self.t), 1.0 - 0.999f32.powi(self.t));
        let step = rate * c2.sqrt() / c1;
        let mut go = |r: std::ops::Range<usize>, decay: f32| {
            for i in r {
                let g = self.g[i];
                self.g[i] = 0.0;
                self.m[i] += 0.1 * (g - self.m[i]);
                self.v[i] += 0.001 * (g * g - self.v[i]);
                net.w[i] -= step * self.m[i] / (self.v[i].sqrt() + 1e-7) + rate * decay * net.w[i];
            }
        };
        for r in self.used.drain(..) {
            self.mark[r as usize] = false;
            let r0 = r as usize * H;
            go(r0..r0 + H, if (r as usize) < SHARED { 0.0 } else { 0.002 });
        }
        go(a.rb..a.end, 0.0);
        loss * scale
    }
}

// ---------- on disk: card rows by the card's own name, so a new card list doesn't shift them

#[derive(Serialize, Deserialize)]
struct Head {
    format: u32,
    /// the network's shape
    shape: [usize; 5],
    games: u64,
    gen: u32,
    /// (card name, zone) of each saved row
    cards: Vec<(String, u8)>,
}
const FORMAT: u32 = 1;
const MAGIC: &[u8; 4] = b"RBB1";
fn shape() -> [usize; 5] {
    [H, D, L, ZONES, SHARED]
}

impl Net {
    pub fn to_bytes(&self) -> Vec<u8> {
        let a = at();
        let n = catalog_len();
        let mut cards = vec![];
        let mut body: Vec<f32> = self.w[..SHARED * H].to_vec();
        for r in 0..ZONES * n {
            let row = &self.w[(SHARED + r) * H..][..H];
            if row.iter().any(|x| *x != 0.0) {
                cards.push((def(Cid((r % n) as u16)).name.to_string(), (r / n) as u8));
                body.extend(row);
            }
        }
        body.extend(&self.w[a.rb..]);
        let head = Head { format: FORMAT, shape: shape(), games: self.games, gen: self.gen, cards };
        let head = serde_json::to_vec(&head).unwrap_or_default();
        let mut out = (head.len() as u32).to_le_bytes().to_vec();
        out.extend(head);
        out.extend(body.iter().flat_map(|x| x.to_le_bytes()));
        let mut z = MAGIC.to_vec();
        z.extend(miniz_oxide::deflate::compress_to_vec(&out, 6));
        z
    }
    /// None: not a network this version can use.
    pub fn from_bytes(z: &[u8]) -> Option<Net> {
        let z = z.strip_prefix(MAGIC)?;
        let b = miniz_oxide::inflate::decompress_to_vec_with_limit(z, 64 << 20).ok()?;
        let n = u32::from_le_bytes(b.get(..4)?.try_into().ok()?) as usize;
        let head: Head = serde_json::from_slice(b.get(4..4 + n)?).ok()?;
        if head.format != FORMAT || head.shape != shape() {
            return None;
        }
        let body = &b[4 + n..];
        let a = at();
        if body.len() != 4 * (SHARED * H + head.cards.len() * H + a.end - a.rb) {
            return None;
        }
        let mut f = body.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c));
        let mut w = vec![0.0; a.end];
        w[..SHARED * H].iter_mut().zip(&mut f).for_each(|(x, y)| *x = y);
        for (name, zone) in &head.cards {
            let row: Vec<f32> = f.by_ref().take(H).collect();
            if let Some(id) = Cid::find(name).filter(|_| (*zone as usize) < ZONES) {
                let r = SHARED + *zone as usize * catalog_len() + id.idx();
                w[r * H..][..H].copy_from_slice(&row);
            }
        }
        w[a.rb..].iter_mut().zip(f).for_each(|(x, y)| *x = y);
        w.iter().all(|x| x.is_finite()).then_some(Net { w, games: head.games, gen: head.gen })
    }
}

// ---------- the one in use

/// The network that comes with the app.
pub fn built_in() -> Option<&'static Net> {
    static N: OnceLock<Option<Net>> = OnceLock::new();
    N.get_or_init(|| {
        (std::env::var_os("RB_NO_BRAIN").is_none())
            .then(|| Net::from_bytes(include_bytes!("../data/brain.rbb")))
            .flatten()
    })
    .as_ref()
}
static USED: RwLock<Option<&'static Net>> = RwLock::new(None);
/// The network Hard plays with: one trained here, else the built-in one. None: the hand-set weights.
pub fn current() -> Option<&'static Net> {
    (*USED.read().unwrap()).or_else(built_in)
}
/// Put a trained network in use, or go back to the built-in one. (It's kept for good: policies
/// hold on to it. New ones are rare.)
pub fn install(n: Option<Net>) {
    *USED.write().unwrap() = n.map(|n| &*Box::leak(Box::new(n)));
}
/// Can it judge this game?
pub fn fits(g: &Game) -> bool {
    g.mode == Mode::Duel && g.players.len() == 2
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::{Level, Policy};
    use crate::cards::DeckId;
    use crate::train::self_play;

    fn some(n: u64) -> Vec<Pos> {
        let d = [DeckId::Jinx.list(), DeckId::Viktor.list()];
        (0..n).flat_map(|k| self_play([&d[0], &d[1]], 70 + k, &Policy::new(Level::Normal), 0.3)).collect()
    }
    #[test]
    fn it_learns_what_it_is_shown() {
        let v = some(30);
        assert!(v.len() > 100);
        let mut n = Net::fresh(1);
        let before = n.score(&v).0;
        let mut t = Trainer::new(1);
        let b: Vec<&Pos> = v.iter().collect();
        for _ in 0..150 {
            t.step(&mut n, &b, 0.002);
        }
        let (after, right) = n.score(&v);
        assert!(after < before * 0.7 && right > 0.8, "{before} -> {after}, {right}");
    }
    #[test]
    fn the_gradient_is_right() {
        // one small step downhill along the gradient changes the loss by what the gradient says
        let v = some(4);
        let b: Vec<&Pos> = v.iter().take(16).collect();
        let mut n = Net::fresh(5);
        let l0 = n.score(&v[..16]).0;
        Trainer::new(2).step(&mut n, &b, 1e-4);
        assert!(n.score(&v[..16]).0 < l0);
    }
    #[test]
    fn a_saved_network_reads_the_same() {
        let v = some(6);
        let mut n = Net::fresh(2);
        let b: Vec<&Pos> = v.iter().collect();
        Trainer::new(1).step(&mut n, &b, 0.01);
        (n.games, n.gen) = (12, 3);
        let z = n.to_bytes();
        let m = Net::from_bytes(&z).unwrap();
        assert!((m.games, m.gen) == (12, 3) && m.id() == n.id());
        assert!(v.iter().all(|p| m.chance(p) == n.chance(p)));
        // a cut or foreign file is refused, never half read
        assert!(Net::from_bytes(&z[..z.len() / 2]).is_none() && Net::from_bytes(b"RBB1 nonsense").is_none());
        assert!(Net::from_bytes(&[]).is_none());
    }
    #[test]
    fn the_built_in_network_reads_and_hard_uses_it() {
        let n = built_in().expect("data/brain.rbb");
        let v = some(10);
        assert!(n.score(&v).1 > 0.6);
        assert!(Policy::new(Level::Hard).brain.is_some() && Policy::quick(Level::Hard).brain.is_some());
        assert!(Policy::new(Level::Normal).brain.is_none() && Policy::new(Level::Easy).brain.is_none());
    }
}
