//! Motion on the board: things travel instead of jumping.
//!
//! The board is drawn from the game state every frame, so a card that changes zone would simply
//! appear in its new place. Instead, every card and unit asks [`place`] where to draw itself this
//! frame, keyed by its uid (a card keeps its uid from hand to board, so playing a unit carries the
//! card from your hand onto the table). When the target moves, the drawn rect glides there along a
//! short arc, lifted a little in flight, and rows close up smoothly behind it. Things seen for the
//! first time start where they come from when the caller knows ([`place_from`]: a deck, a hand).
//! [`tilt`] does the same for the angle: an exhausted unit turns sideways, the way the cards do.
//!
//! Input never waits on any of this: callers hit-test the target rect, not the drawn one.

use egui::{vec2, Pos2, Rect, Vec2};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Copy)]
struct Track {
    from: Rect,
    to: Rect,
    t0: f64,
    dur: f64,
    /// how high the flight arcs (px at the middle)
    arc: f32,
    a_from: f32,
    a_to: f32,
    a_t0: f64,
    seen: f64,
}

#[derive(Default)]
struct State {
    now: f64,
    size: Vec2,
    tracks: HashMap<u64, Track>,
    anchors: HashMap<u64, Rect>,
}

thread_local! { static S: RefCell<State> = RefCell::new(State::default()); }

/// Seconds a move of `dist` px takes: short hops are quick, long flights take a moment longer.
fn duration(dist: f32) -> f64 {
    0.16 + 0.24 * (dist / 700.0).min(1.0) as f64
}
fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

fn at(tr: &Track, now: f64) -> Rect {
    let t = (((now - tr.t0) / tr.dur) as f32).clamp(0.0, 1.0);
    if t >= 1.0 {
        return tr.to;
    }
    let e = ease(t);
    let hump = (t * std::f32::consts::PI).sin();
    let c = tr.from.center() + (tr.to.center() - tr.from.center()) * e - vec2(0.0, tr.arc * hump);
    let size = (tr.from.size() + (tr.to.size() - tr.from.size()) * e) * (1.0 + 0.07 * hump * (tr.arc / 60.0).min(1.0));
    Rect::from_center_size(c, size)
}
fn angle_at(tr: &Track, now: f64) -> f32 {
    let t = (((now - tr.a_t0) / 0.24) as f32).clamp(0.0, 1.0);
    tr.a_from + (tr.a_to - tr.a_from) * ease(t)
}

/// Call once a frame before the board is drawn. A new window size snaps everything into place
/// (a resize shouldn't send the whole table flying), and things not drawn for a second are forgotten.
pub fn frame(now: f64, size: Vec2) {
    S.with(|s| {
        let mut s = s.borrow_mut();
        s.now = now;
        if (s.size - size).length() > 0.5 {
            s.size = size;
            for tr in s.tracks.values_mut() {
                tr.from = tr.to;
                tr.t0 = f64::MIN / 4.0;
                tr.a_from = tr.a_to;
            }
        }
        s.tracks.retain(|_, tr| now - tr.seen < 1.0);
    });
}

/// The key for a card or unit (its uid: the same in hand, on the board and in the trash).
pub fn uid(u: u32) -> u64 {
    u as u64
}
/// Keys for fixed places that flights start or end at (a deck, a score), by player.
pub fn spot(kind: u8, pi: usize) -> u64 {
    (1u64 << 40) | ((kind as u64) << 8) | pi as u64
}
pub const DECK: u8 = 1;
pub const SCORE: u8 = 2;
pub const BF: u8 = 3;

/// Whether this key has been drawn recently (a key that hasn't is new on the board).
#[cfg(test)]
pub fn known(key: u64) -> bool {
    S.with(|s| s.borrow().tracks.contains_key(&key))
}

/// Where to draw `key` this frame, given where it belongs.
pub fn place(key: u64, to: Rect) -> Rect {
    place_from(key, to, None)
}

/// Like [`place`]; something new starts at `from` (if given) and flies in.
pub fn place_from(key: u64, to: Rect, from: Option<Rect>) -> Rect {
    S.with(|s| {
        let mut s = s.borrow_mut();
        let now = s.now;
        let tr = s.tracks.entry(key).or_insert_with(|| {
            let from = from.unwrap_or(to);
            let d = (to.center() - from.center()).length();
            Track {
                from,
                to,
                t0: now,
                dur: duration(d),
                arc: (d * 0.12).min(70.0),
                a_from: 0.0,
                a_to: 0.0,
                a_t0: now,
                seen: now,
            }
        });
        if (tr.to.min - to.min).length() > 0.5 || (tr.to.size() - to.size()).length() > 0.5 {
            let cur = at(tr, now);
            let d = (to.center() - cur.center()).length();
            tr.from = cur;
            tr.to = to;
            tr.t0 = now;
            tr.dur = duration(d);
            // a hop along a row stays flat; a trip across the table arcs
            tr.arc = if d > 120.0 { (d * 0.12).min(70.0) } else { 0.0 };
        }
        tr.seen = now;
        at(tr, now)
    })
}

/// Send `key` flying from `from` to wherever it belongs (a champion leaving its entrance for its place).
pub fn launch(key: u64, from: Rect) {
    S.with(|s| {
        let mut s = s.borrow_mut();
        let now = s.now;
        if let Some(tr) = s.tracks.get_mut(&key) {
            let d = (tr.to.center() - from.center()).length();
            tr.from = from;
            tr.t0 = now;
            tr.dur = duration(d).max(0.3);
            tr.arc = (d * 0.12).min(70.0);
        }
    })
}

/// The angle to draw `key` at, easing towards `to` (radians).
pub fn tilt(key: u64, to: f32) -> f32 {
    S.with(|s| {
        let mut s = s.borrow_mut();
        let now = s.now;
        let Some(tr) = s.tracks.get_mut(&key) else { return to };
        if (tr.a_to - to).abs() > 1e-4 {
            tr.a_from = angle_at(tr, now);
            tr.a_to = to;
            tr.a_t0 = now;
        }
        angle_at(tr, now)
    })
}

/// Where `key` was last drawn (for something that has just left the board, like a unit that died).
pub fn last(key: u64) -> Option<Rect> {
    S.with(|s| {
        let s = s.borrow();
        s.tracks.get(&key).map(|tr| at(tr, s.now))
    })
}

/// Remember a fixed place this frame (see [`spot`]); flights use it.
pub fn anchor(key: u64, r: Rect) {
    S.with(|s| {
        s.borrow_mut().anchors.insert(key, r);
    })
}
pub fn anchor_at(key: u64) -> Option<Rect> {
    S.with(|s| s.borrow().anchors.get(&key).copied())
}

/// Whether anything is still moving (keep repainting).
pub fn busy() -> bool {
    S.with(|s| {
        let s = s.borrow();
        s.tracks.values().any(|tr| s.now - tr.t0 < tr.dur || s.now - tr.a_t0 < 0.24)
    })
}

/// A point along a thrown arc from `a` to `b` at `t` (0..1), for things that fly between anchors.
pub fn arc_point(a: Pos2, b: Pos2, t: f32, height: f32) -> Pos2 {
    let e = ease(t);
    a + (b - a) * e - vec2(0.0, height * (t * std::f32::consts::PI).sin())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn r(x: f32, y: f32) -> Rect {
        Rect::from_min_size(egui::pos2(x, y), vec2(90.0, 110.0))
    }

    #[test]
    fn a_move_glides_and_lands() {
        frame(0.0, vec2(1000.0, 800.0));
        assert_eq!(place(uid(7), r(0.0, 0.0)), r(0.0, 0.0), "the first time, it's simply there");
        frame(0.5, vec2(1000.0, 800.0));
        let a = place(uid(7), r(600.0, 300.0));
        assert_eq!(a, r(0.0, 0.0), "the frame it moves, it hasn't gone anywhere yet");
        frame(0.6, vec2(1000.0, 800.0));
        let b = place(uid(7), r(600.0, 300.0));
        assert!(b.center().x > 100.0 && b.center().x < 650.0, "part way: {b:?}");
        assert!(busy());
        frame(1.4, vec2(1000.0, 800.0));
        assert_eq!(place(uid(7), r(600.0, 300.0)), r(600.0, 300.0), "and lands exactly");
        assert!(!busy());
    }

    #[test]
    fn new_things_fly_in_from_where_they_come_from_and_turn() {
        frame(0.0, vec2(1000.0, 800.0));
        assert!(!known(uid(9)));
        let deck = r(900.0, 700.0);
        assert_eq!(place_from(uid(9), r(100.0, 600.0), Some(deck)), deck);
        assert!(known(uid(9)));
        assert_eq!(tilt(uid(9), 0.0), 0.0);
        frame(0.1, vec2(1000.0, 800.0));
        let a = tilt(uid(9), 1.5);
        assert!(a.abs() < 1e-3, "turning starts from upright: {a}");
        frame(0.2, vec2(1000.0, 800.0));
        let b = tilt(uid(9), 1.5);
        assert!(b > 0.3 && b < 1.5, "{b}");
        frame(1.0, vec2(1000.0, 800.0));
        assert!((tilt(uid(9), 1.5) - 1.5).abs() < 1e-4);
    }

    #[test]
    fn a_resize_snaps_and_old_things_are_forgotten() {
        frame(0.0, vec2(1000.0, 800.0));
        place(uid(3), r(0.0, 0.0));
        frame(0.5, vec2(1000.0, 800.0));
        place(uid(3), r(500.0, 0.0));
        frame(0.55, vec2(1200.0, 800.0));
        assert_eq!(place(uid(3), r(500.0, 0.0)), r(500.0, 0.0), "a resize mid-flight lands it");
        frame(3.0, vec2(1200.0, 800.0));
        assert!(!known(uid(3)), "not drawn for a while: forgotten");
    }
}
