//! Effects on the board: particles, light, bolts, beams, shots, rings, flashes and a shaking camera.
//!
//! Everything here is drawn in one textured mesh a frame: every particle, ring, bolt and beam is a
//! quad (or a strip of them) over one soft round texture, so a screenful of sparks costs a single
//! draw call. Light is *added* to what's below it: egui blends premultiplied colours, so a colour
//! with alpha 0 adds its RGB (the [`glow`] tint). Smoke and shards are ordinary see-through colour.
//!
//! Callers say what should happen and where ([`burst`] in a [`Style`], [`shot`], [`ring`], [`bolt`],
//! [`beam`], [`column`], [`flash`], [`shake`], ...), optionally at a later time ([`later`]); the
//! choreography (which card does what) lives in `app/cine.rs`. Like `motion`, the state is per
//! thread and advanced by [`frame`] once a frame; [`draw`] paints it. Nothing here touches the game.

use egui::{
    epaint::{Mesh, Vertex},
    pos2, vec2, Color32, ColorImage, Context, Painter, Pos2, Rect, Shape, TextureHandle, TextureOptions, Vec2,
};
use std::cell::RefCell;
use std::f32::consts::{PI, TAU};

/// How much the board does: everything, or a lighter version (no shake, fewer particles, no
/// splashes) for slower phones or people who'd rather not.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Quality {
    #[default]
    Full,
    Light,
}

/// The look of a burst: what kind of particles, how they move. Every champion, legend and spell
/// effect is one of these in its own colours (see `cine.rs`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    /// lightning from above, crackling sparks
    Storm,
    /// a fireball: embers rising, heat ring
    Flame,
    /// an explosion: flash, smoke, flying debris
    Blast,
    /// a spinning ring of runes, motes drawn in
    Arcane,
    /// a dark core that pulls in, purple tendrils
    Void,
    /// crossing slashes, steel sparks
    Blades,
    /// a swirling gust, long streaks
    Wind,
    /// petals and leaves drifting, soft light
    Bloom,
    /// ice shards, a frost ring
    Frost,
    /// a column of light, golden motes
    Radiance,
    /// smoke and a few bright sparks
    Shadow,
    /// muzzle flashes, ricochets
    Shots,
    /// a ground shockwave, rock shards, a heavy shake
    Quake,
    /// a splash of water, droplets
    Tide,
    /// a swirl of sand
    Sand,
    /// rings of sound, notes of light bouncing up
    Song,
    /// card shapes flying, a shimmer
    Cards,
    /// hextech: cyan arcs, small gears of light
    Hextech,
}

/// What flies in a [`shot`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// a glowing ball with a trail
    Orb,
    /// a fast streak (a bullet, an arrow, a bolt)
    Streak,
    /// a rocket: a bright head, a long smoke trail, a wobble
    Rocket,
    /// a meteor falling from above the board
    Meteor,
    /// a spinning blade or card
    Spinner,
}

#[derive(Clone, Copy)]
struct Part {
    p: Pos2,
    v: Vec2,
    /// px/s² downwards (negative rises)
    grav: f32,
    /// fraction of speed lost per second
    drag: f32,
    t0: f64,
    life: f32,
    s0: f32,
    s1: f32,
    c0: Color32,
    c1: Color32,
    /// added light (true) or see-through colour (false)
    add: bool,
    shape: Look,
    rot: f32,
    spin: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Dot,
    /// stretched along its speed
    Streak,
    /// a solid triangle (shard, petal, card corner)
    Shard,
    /// a flat card-shaped rectangle
    Card,
}

#[derive(Clone, Copy)]
enum Prim {
    Ring { c: Pos2, r0: f32, r1: f32, w: f32, col: Color32 },
    Bolt { a: Pos2, b: Pos2, w: f32, col: Color32, seed: u32 },
    Beam { a: Pos2, b: Pos2, w: f32, col: Color32 },
    Slash { c: Pos2, r: f32, a0: f32, a1: f32, w: f32, col: Color32 },
    Column { x: f32, y0: f32, y1: f32, w: f32, col: Color32 },
    Flash { col: Color32 },
    Rays { c: Pos2, len: f32, n: u32, col: Color32, seed: u32 },
    Glow { c: Pos2, r: f32, col: Color32 },
}

#[derive(Clone, Copy)]
struct Timed {
    prim: Prim,
    t0: f64,
    dur: f32,
}

#[derive(Clone, Copy)]
struct Shot {
    a: Pos2,
    b: Pos2,
    t0: f64,
    dur: f32,
    arc: f32,
    kind: Kind,
    c1: Color32,
    c2: Color32,
    size: f32,
    hit: Option<Hit>,
    last: Pos2,
    trail_acc: f32,
}

/// What happens where a shot lands.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub style: Style,
    pub c1: Color32,
    pub c2: Color32,
    /// 0.5 small .. 1 normal .. 2+ huge (size, particle count, shake)
    pub power: f32,
}

#[derive(Clone, Copy)]
enum Ev {
    Burst(Style, Pos2, Color32, Color32, f32),
    Shot(Shot),
    Prim(Timed),
    Shake(f32, f32),
}

struct State {
    now: f64,
    dt: f32,
    view: Rect,
    quality: Quality,
    parts: Vec<Part>,
    prims: Vec<Timed>,
    shots: Vec<Shot>,
    later: Vec<(f64, Ev)>,
    /// (start, strength px, seconds)
    shake: (f64, f32, f32),
    busy_until: f64,
    tex: Option<TextureHandle>,
    rng: u64,
    /// ambient motes: drift forever, re-seeded as they leave
    motes: Vec<Part>,
    mote_cols: [Color32; 2],
    mote_n: usize,
}

impl Default for State {
    fn default() -> Self {
        State {
            now: 0.0,
            dt: 0.0,
            view: Rect::NOTHING,
            quality: Quality::Full,
            parts: vec![],
            prims: vec![],
            shots: vec![],
            later: vec![],
            shake: (0.0, 0.0, 0.0),
            busy_until: 0.0,
            tex: None,
            rng: 0x9E37_79B9_7F4A_7C15,
            motes: vec![],
            mote_cols: [Color32::BLACK; 2],
            mote_n: 0,
        }
    }
}

thread_local! { static S: RefCell<State> = RefCell::new(State::default()); }

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    S.with(|s| f(&mut s.borrow_mut()))
}

impl State {
    fn rnd(&mut self) -> f32 {
        // xorshift64*
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        ((self.rng.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32) / (1u64 << 24) as f32
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.rnd()
    }
    fn dir(&mut self) -> Vec2 {
        let a = self.rnd() * TAU;
        vec2(a.cos(), a.sin())
    }
    fn cap(&self) -> usize {
        match self.quality {
            Quality::Full => 1800,
            Quality::Light => 500,
        }
    }
    /// fewer particles in the light version
    fn n(&self, n: f32) -> usize {
        let k = if self.quality == Quality::Light { 0.35 } else { 1.0 };
        (n * k).round().max(1.0) as usize
    }
    fn push(&mut self, p: Part) {
        if self.parts.len() < self.cap() {
            self.parts.push(p);
        }
    }
    fn prim(&mut self, prim: Prim, dur: f32) {
        let t0 = self.now;
        self.prims.push(Timed { prim, t0, dur });
        self.busy(t0 + dur as f64);
    }
    fn busy(&mut self, until: f64) {
        self.busy_until = self.busy_until.max(until);
    }
    #[allow(clippy::too_many_arguments)]
    fn spray(
        &mut self,
        at: Pos2,
        n: usize,
        speed: (f32, f32),
        life: (f32, f32),
        size: (f32, f32),
        c0: Color32,
        c1: Color32,
        shape: Look,
        grav: f32,
        drag: f32,
        add: bool,
    ) {
        let now = self.now;
        for _ in 0..n {
            let d = self.dir();
            let sp = self.range(speed.0, speed.1);
            let life = self.range(life.0, life.1);
            let s0 = self.range(size.0, size.1);
            let rot = self.rnd() * TAU;
            let spin = self.range(-6.0, 6.0);
            self.push(Part {
                p: at,
                v: d * sp,
                grav,
                drag,
                t0: now,
                life,
                s0,
                s1: s0 * 0.2,
                c0,
                c1,
                add,
                shape,
                rot,
                spin,
            });
        }
        self.busy(now + life.1 as f64);
    }

    fn burst(&mut self, style: Style, at: Pos2, c1: Color32, c2: Color32, power: f32) {
        let pw = power.clamp(0.3, 3.0);
        let n = |s: &Self, k: f32| s.n(k * pw);
        let white = Color32::WHITE;
        match style {
            Style::Storm => {
                for i in 0..(1 + (pw * 1.5) as usize).min(4) {
                    let dx = self.range(-40.0, 40.0) * pw;
                    let top = pos2(at.x + dx * 0.4 + self.range(-60.0, 60.0), self.view.top() - 10.0);
                    let seed = (self.rnd() * 1e6) as u32 + i as u32;
                    self.prim(
                        Prim::Bolt { a: top, b: at + vec2(dx * 0.2, 0.0), w: 7.0 * pw.sqrt(), col: c1, seed },
                        0.32,
                    );
                }
                self.prim(Prim::Flash { col: mix(c1, white, 0.4) }, 0.12);
                let k = n(self, 34.0);
                self.spray(at, k, (120.0, 520.0), (0.2, 0.55), (2.0, 5.0), white, c1, Look::Streak, 260.0, 2.5, true);
                self.prim(Prim::Ring { c: at, r0: 8.0, r1: 90.0 * pw, w: 10.0, col: c2 }, 0.35);
                self.prim(Prim::Glow { c: at, r: 70.0 * pw, col: c1 }, 0.3);
            }
            Style::Flame => {
                let k = n(self, 40.0);
                self.spray(
                    at,
                    k,
                    (60.0, 300.0),
                    (0.4, 1.0),
                    (6.0, 16.0),
                    mix(c1, white, 0.3),
                    c2,
                    Look::Dot,
                    -180.0,
                    1.8,
                    true,
                );
                let k = n(self, 16.0);
                self.spray(at, k, (200.0, 480.0), (0.3, 0.7), (2.0, 4.0), white, c1, Look::Streak, 220.0, 1.2, true);
                self.prim(Prim::Ring { c: at, r0: 10.0, r1: 80.0 * pw, w: 14.0, col: c1 }, 0.4);
                self.prim(Prim::Glow { c: at, r: 80.0 * pw, col: c1 }, 0.45);
            }
            Style::Blast => {
                self.prim(Prim::Flash { col: mix(c1, white, 0.6) }, 0.1 + 0.05 * pw);
                self.prim(Prim::Glow { c: at, r: 90.0 * pw, col: mix(c1, white, 0.5) }, 0.4);
                self.prim(Prim::Ring { c: at, r0: 10.0, r1: 95.0 * pw, w: 16.0, col: c1 }, 0.42);
                let k = n(self, 30.0);
                let hot = mix(c1, Color32::from_rgb(255, 200, 120), 0.5);
                self.spray(
                    at,
                    k,
                    (60.0, 220.0),
                    (0.35, 0.9),
                    (12.0, 30.0),
                    Color32::WHITE,
                    hot,
                    Look::Dot,
                    -80.0,
                    2.6,
                    true,
                );
                let k = n(self, 20.0);
                self.spray(at, k, (90.0, 300.0), (0.4, 1.0), (8.0, 20.0), c1, c2, Look::Dot, -60.0, 2.2, true);
                let k = n(self, 22.0);
                let smoke = Color32::from_rgb(40, 36, 34);
                self.spray(at, k, (40.0, 160.0), (0.7, 1.4), (14.0, 34.0), smoke, smoke, Look::Dot, -40.0, 1.5, false);
                let k = n(self, 26.0);
                self.spray(at, k, (300.0, 700.0), (0.3, 0.8), (2.0, 4.5), white, c2, Look::Streak, 500.0, 0.8, true);
                self.shake_(6.0 * pw, 0.35);
            }
            Style::Arcane => {
                for j in 0..3 {
                    let r = (28.0 + j as f32 * 22.0) * pw;
                    self.prim(
                        Prim::Ring { c: at, r0: r * 1.6, r1: r * 0.4, w: 4.0, col: if j % 2 == 0 { c1 } else { c2 } },
                        0.5,
                    );
                }
                let k = n(self, 36.0);
                let now = self.now;
                for _ in 0..k {
                    let d = self.dir();
                    let r = self.range(60.0, 140.0) * pw;
                    let life = self.range(0.35, 0.6);
                    let s0 = self.range(3.0, 6.0);
                    // drawn in: start out on a ring, fly to the middle
                    self.push(Part {
                        p: at + d * r,
                        v: -d * r / life,
                        grav: 0.0,
                        drag: 0.0,
                        t0: now,
                        life,
                        s0,
                        s1: s0 * 1.4,
                        c0: c2,
                        c1,
                        add: true,
                        shape: Look::Dot,
                        rot: 0.0,
                        spin: 0.0,
                    });
                }
                self.prim(Prim::Glow { c: at, r: 70.0 * pw, col: c1 }, 0.6);
                self.busy(now + 0.6);
            }
            Style::Void => {
                self.prim(Prim::Glow { c: at, r: 90.0 * pw, col: c1 }, 0.55);
                self.prim(Prim::Ring { c: at, r0: 120.0 * pw, r1: 6.0, w: 12.0, col: c2 }, 0.45);
                let k = n(self, 30.0);
                let now = self.now;
                for _ in 0..k {
                    let d = self.dir();
                    let r = self.range(50.0, 130.0) * pw;
                    let life = self.range(0.3, 0.55);
                    self.push(Part {
                        p: at + d * r,
                        v: (-d * r / life).rot90() * 0.4 - d * r / life,
                        grav: 0.0,
                        drag: 0.0,
                        t0: now,
                        life,
                        s0: 5.0,
                        s1: 1.0,
                        c0: c2,
                        c1,
                        add: true,
                        shape: Look::Streak,
                        rot: 0.0,
                        spin: 0.0,
                    });
                }
                let dark = Color32::from_rgb(20, 10, 30);
                let k = n(self, 10.0);
                self.spray(at, k, (20.0, 80.0), (0.6, 1.0), (16.0, 30.0), dark, dark, Look::Dot, -20.0, 1.0, false);
            }
            Style::Blades => {
                let a = self.rnd() * PI;
                for (j, col) in [(0, c1), (1, c2), (2, Color32::WHITE)] {
                    let r = (46.0 + 10.0 * j as f32) * pw;
                    let a0 = a + j as f32 * 1.9;
                    self.prim(Prim::Slash { c: at, r, a0, a1: a0 + 2.2, w: 9.0, col }, 0.22 + 0.04 * j as f32);
                }
                let k = n(self, 26.0);
                self.spray(at, k, (250.0, 650.0), (0.15, 0.4), (1.5, 3.5), white, c1, Look::Streak, 300.0, 1.5, true);
                self.shake_(3.0 * pw, 0.2);
            }
            Style::Wind => {
                let k = n(self, 34.0);
                let now = self.now;
                for _ in 0..k {
                    let r = self.range(20.0, 90.0) * pw;
                    let a = self.rnd() * TAU;
                    let p = at + vec2(a.cos(), a.sin()) * r;
                    // around the centre, a little outwards
                    let tang = vec2(-a.sin(), a.cos());
                    let life = self.range(0.35, 0.7);
                    let sp = self.range(250.0, 520.0);
                    let s0 = self.range(2.0, 4.0);
                    self.push(Part {
                        p,
                        v: tang * sp + vec2(a.cos(), a.sin()) * 60.0,
                        grav: -40.0,
                        drag: 1.5,
                        t0: now,
                        life,
                        s0,
                        s1: 0.5,
                        c0: c1,
                        c1: c2,
                        add: true,
                        shape: Look::Streak,
                        rot: 0.0,
                        spin: 0.0,
                    });
                }
                self.prim(Prim::Ring { c: at, r0: 20.0, r1: 110.0 * pw, w: 6.0, col: c2 }, 0.4);
                self.busy(now + 0.7);
            }
            Style::Bloom => {
                let k = n(self, 30.0);
                self.spray(at, k, (60.0, 220.0), (0.8, 1.6), (4.0, 9.0), c1, c2, Look::Shard, 40.0, 2.0, false);
                let k = n(self, 20.0);
                self.spray(
                    at,
                    k,
                    (20.0, 120.0),
                    (0.6, 1.2),
                    (4.0, 9.0),
                    mix(c2, white, 0.5),
                    c1,
                    Look::Dot,
                    -60.0,
                    1.5,
                    true,
                );
                self.prim(Prim::Glow { c: at, r: 80.0 * pw, col: c2 }, 0.6);
            }
            Style::Frost => {
                let ice = mix(c1, white, 0.5);
                let k = n(self, 22.0);
                self.spray(at, k, (180.0, 460.0), (0.35, 0.8), (4.0, 10.0), ice, c1, Look::Shard, 420.0, 1.0, false);
                let k = n(self, 22.0);
                self.spray(at, k, (30.0, 140.0), (0.5, 1.0), (3.0, 6.0), white, c2, Look::Dot, -30.0, 2.0, true);
                self.prim(Prim::Ring { c: at, r0: 10.0, r1: 100.0 * pw, w: 12.0, col: ice }, 0.45);
                self.prim(Prim::Glow { c: at, r: 70.0 * pw, col: c1 }, 0.4);
            }
            Style::Radiance => {
                self.prim(
                    Prim::Column { x: at.x, y0: self.view.top() - 20.0, y1: at.y + 30.0, w: 70.0 * pw.sqrt(), col: c1 },
                    0.55,
                );
                self.prim(Prim::Glow { c: at, r: 100.0 * pw, col: mix(c1, white, 0.3) }, 0.6);
                self.prim(Prim::Ring { c: at, r0: 10.0, r1: 110.0 * pw, w: 10.0, col: c2 }, 0.45);
                let k = n(self, 34.0);
                self.spray(
                    at,
                    k,
                    (30.0, 180.0),
                    (0.6, 1.3),
                    (3.0, 7.0),
                    mix(c1, white, 0.5),
                    c2,
                    Look::Dot,
                    -120.0,
                    1.5,
                    true,
                );
            }
            Style::Shadow => {
                let smoke = mix(c2, Color32::from_rgb(14, 10, 18), 0.8);
                let k = n(self, 24.0);
                self.spray(at, k, (30.0, 150.0), (0.6, 1.2), (14.0, 30.0), smoke, smoke, Look::Dot, -30.0, 1.6, false);
                let k = n(self, 18.0);
                self.spray(at, k, (120.0, 380.0), (0.25, 0.6), (2.0, 4.0), c1, c2, Look::Streak, 0.0, 2.0, true);
                self.prim(Prim::Glow { c: at, r: 60.0 * pw, col: c1 }, 0.4);
            }
            Style::Shots => {
                for _ in 0..self.n(5.0 * pw) {
                    let off = self.dir() * self.range(4.0, 26.0) * pw;
                    let col = mix(c1, white, 0.5);
                    self.prim(Prim::Glow { c: at + off, r: 26.0, col }, 0.12);
                }
                let k = n(self, 26.0);
                self.spray(at, k, (300.0, 800.0), (0.12, 0.35), (1.5, 3.0), white, c1, Look::Streak, 600.0, 0.5, true);
                self.prim(Prim::Ring { c: at, r0: 6.0, r1: 60.0 * pw, w: 6.0, col: c1 }, 0.25);
                self.shake_(2.5 * pw, 0.18);
            }
            Style::Quake => {
                self.prim(Prim::Ring { c: at, r0: 12.0, r1: 130.0 * pw, w: 20.0, col: c1 }, 0.5);
                self.prim(Prim::Ring { c: at, r0: 6.0, r1: 110.0 * pw, w: 10.0, col: c2 }, 0.38);
                let rock = mix(c2, Color32::from_rgb(70, 60, 50), 0.7);
                let k = n(self, 24.0);
                self.spray(at, k, (200.0, 520.0), (0.4, 0.9), (5.0, 12.0), rock, rock, Look::Shard, 900.0, 0.6, false);
                let dust = Color32::from_rgb(90, 80, 70);
                let k = n(self, 14.0);
                self.spray(at, k, (40.0, 140.0), (0.6, 1.1), (16.0, 28.0), dust, dust, Look::Dot, -10.0, 2.0, false);
                self.shake_(9.0 * pw, 0.45);
            }
            Style::Tide => {
                let water = mix(c1, white, 0.25);
                let k = n(self, 34.0);
                self.spray(at, k, (180.0, 460.0), (0.4, 0.9), (3.0, 7.0), water, c2, Look::Dot, 700.0, 0.6, true);
                self.prim(Prim::Ring { c: at, r0: 10.0, r1: 100.0 * pw, w: 12.0, col: c1 }, 0.45);
                self.prim(Prim::Ring { c: at, r0: 4.0, r1: 60.0 * pw, w: 6.0, col: water }, 0.55);
            }
            Style::Sand => {
                let k = n(self, 48.0);
                let now = self.now;
                for _ in 0..k {
                    let a = self.rnd() * TAU;
                    let r = self.range(6.0, 40.0) * pw;
                    let life = self.range(0.5, 1.0);
                    let tang = vec2(-a.sin(), a.cos());
                    let (sp, up, s0) = (self.range(180.0, 380.0), self.range(20.0, 80.0), self.range(1.5, 3.0));
                    self.push(Part {
                        p: at + vec2(a.cos(), a.sin()) * r,
                        v: tang * sp + vec2(0.0, -up),
                        grav: 30.0,
                        drag: 1.2,
                        t0: now,
                        life,
                        s0,
                        s1: 1.0,
                        c0: c1,
                        c1: c2,
                        add: true,
                        shape: Look::Dot,
                        rot: 0.0,
                        spin: 0.0,
                    });
                }
                self.prim(Prim::Glow { c: at, r: 70.0 * pw, col: c1 }, 0.5);
                self.busy(now + 1.0);
            }
            Style::Song => {
                for j in 0..3 {
                    let col = if j == 1 { c2 } else { c1 };
                    self.later_(
                        j as f64 * 0.12,
                        Ev::Prim(Timed {
                            prim: Prim::Ring { c: at, r0: 10.0, r1: 90.0 * pw, w: 5.0, col },
                            t0: 0.0,
                            dur: 0.5,
                        }),
                    );
                }
                let k = n(self, 18.0);
                self.spray(at, k, (60.0, 160.0), (0.7, 1.3), (5.0, 9.0), c1, c2, Look::Dot, -160.0, 1.2, true);
            }
            Style::Cards => {
                let k = n(self, 14.0);
                self.spray(at, k, (200.0, 480.0), (0.5, 0.9), (7.0, 10.0), c1, c2, Look::Card, 300.0, 1.0, false);
                let k = n(self, 20.0);
                self.spray(at, k, (60.0, 200.0), (0.3, 0.7), (3.0, 6.0), white, c1, Look::Dot, 0.0, 2.0, true);
                self.prim(Prim::Glow { c: at, r: 60.0 * pw, col: c1 }, 0.35);
            }
            Style::Hextech => {
                for _ in 0..self.n(3.0 * pw) {
                    let d = self.dir();
                    let seed = (self.rnd() * 1e6) as u32;
                    let len = self.range(50.0, 110.0) * pw;
                    self.prim(Prim::Bolt { a: at, b: at + d * len, w: 3.5, col: c1, seed }, 0.25);
                }
                self.prim(Prim::Ring { c: at, r0: 8.0, r1: 80.0 * pw, w: 7.0, col: c1 }, 0.35);
                self.prim(Prim::Glow { c: at, r: 60.0 * pw, col: c2 }, 0.35);
                let k = n(self, 22.0);
                self.spray(at, k, (100.0, 340.0), (0.25, 0.6), (2.0, 4.0), white, c1, Look::Streak, 120.0, 2.0, true);
            }
        }
    }

    fn shake_(&mut self, amp: f32, dur: f32) {
        if self.quality == Quality::Light {
            return;
        }
        let (t0, a, d) = self.shake;
        let left = (a * (1.0 - ((self.now - t0) as f32 / d.max(0.01)).clamp(0.0, 1.0))).max(0.0);
        if amp >= left {
            self.shake = (self.now, amp.min(16.0), dur);
        }
    }
    fn later_(&mut self, dt: f64, ev: Ev) {
        let t = self.now + dt;
        self.later.push((t, ev));
        self.busy(t + 0.3);
    }
    fn run(&mut self, ev: Ev) {
        let now = self.now;
        self.run_at(ev, now)
    }
    /// Start `ev` as if at `t` (when it was due: a slow frame mustn't push a shot's landing late).
    fn run_at(&mut self, ev: Ev, t: f64) {
        match ev {
            Ev::Burst(st, at, c1, c2, pw) => self.burst(st, at, c1, c2, pw),
            Ev::Shot(mut s) => {
                s.t0 = t;
                s.last = s.a;
                self.busy(s.t0 + s.dur as f64 + 0.4);
                self.shots.push(s);
            }
            Ev::Prim(mut p) => {
                p.t0 = t;
                self.busy(p.t0 + p.dur as f64);
                self.prims.push(p);
            }
            Ev::Shake(a, d) => self.shake_(a, d),
        }
    }

    fn step(&mut self) {
        let now = self.now;
        let dt = self.dt;
        // things that were scheduled for now
        let mut due = vec![];
        self.later.retain(|(t, ev)| {
            if *t <= now {
                due.push((*t, *ev));
                false
            } else {
                true
            }
        });
        due.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (t, ev) in due {
            self.run_at(ev, t);
        }
        // shots: fly, leave a trail, land
        let mut landed = vec![];
        let mut trail = vec![];
        for s in self.shots.iter_mut() {
            let t = ((now - s.t0) as f32 / s.dur).clamp(0.0, 1.0);
            let p = shot_at(s, t);
            let d = (p - s.last).length();
            s.trail_acc += d;
            let every = match s.kind {
                Kind::Rocket => 5.0,
                Kind::Meteor => 6.0,
                Kind::Orb => 7.0,
                _ => 10.0,
            };
            while s.trail_acc > every {
                s.trail_acc -= every;
                trail.push((p, s.last, s.kind, s.c1, s.c2, s.size));
            }
            s.last = p;
            if t >= 1.0 {
                if let Some(h) = s.hit {
                    landed.push((s.b, h));
                }
            }
        }
        self.shots.retain(|s| (now - s.t0) as f32 <= s.dur);
        for (p, from, kind, c1, c2, size) in trail {
            let back = (from - p).normalized();
            let r = self.range(-1.0, 1.0);
            match kind {
                Kind::Rocket | Kind::Meteor => {
                    let smoke = Color32::from_rgb(60, 55, 52);
                    let s0 = size * self.range(0.8, 1.4);
                    let (l1, l2) = (self.range(0.5, 0.9), self.range(0.15, 0.3));
                    self.push(Part {
                        p,
                        v: back * 40.0 + back.rot90() * r * 30.0,
                        grav: -30.0,
                        drag: 2.0,
                        t0: now,
                        life: l1,
                        s0,
                        s1: s0 * 2.4,
                        c0: smoke,
                        c1: smoke,
                        add: false,
                        shape: Look::Dot,
                        rot: 0.0,
                        spin: 0.0,
                    });
                    self.push(Part {
                        p,
                        v: back * 120.0 + back.rot90() * r * 60.0,
                        grav: 0.0,
                        drag: 3.0,
                        t0: now,
                        life: l2,
                        s0: size * 0.9,
                        s1: 1.0,
                        c0: Color32::WHITE,
                        c1,
                        add: true,
                        shape: Look::Dot,
                        rot: 0.0,
                        spin: 0.0,
                    });
                }
                _ => {
                    let life = self.range(0.18, 0.35);
                    self.push(Part {
                        p,
                        v: back * 30.0 + back.rot90() * r * 20.0,
                        grav: 0.0,
                        drag: 2.0,
                        t0: now,
                        life,
                        s0: size * 0.7,
                        s1: 0.5,
                        c0: c1,
                        c1: c2,
                        add: true,
                        shape: Look::Dot,
                        rot: 0.0,
                        spin: 0.0,
                    })
                }
            }
        }
        for (at, h) in landed {
            self.burst(h.style, at, h.c1, h.c2, h.power);
        }
        // particles
        for p in self.parts.iter_mut().chain(self.motes.iter_mut()) {
            p.v.y += p.grav * dt;
            p.v *= (1.0 - p.drag * dt).max(0.0);
            p.p += p.v * dt;
            p.rot += p.spin * dt;
        }
        self.parts.retain(|p| ((now - p.t0) as f32) < p.life);
        self.prims.retain(|t| ((now - t.t0) as f32) < t.dur);
        // ambient motes: keep the board's air moving
        let view = self.view;
        let want = self.mote_n;
        self.motes.retain(|m| ((now - m.t0) as f32) < m.life && view.expand(40.0).contains(m.p));
        while self.motes.len() < want {
            let x = self.range(view.left(), view.right());
            let y = self.range(view.top(), view.bottom());
            let col = if self.rnd() < 0.5 { self.mote_cols[0] } else { self.mote_cols[1] };
            let life = self.range(5.0, 11.0);
            // new motes start part-way through a life, so they don't all fade in together
            let age = self.range(0.0, life * 0.8) as f64;
            let p = Part {
                p: pos2(x, y),
                v: vec2(self.range(-6.0, 6.0), self.range(-18.0, -6.0)),
                grav: 0.0,
                drag: 0.0,
                t0: now - age,
                life,
                s0: self.range(1.5, 3.5),
                s1: self.range(1.5, 3.5),
                c0: col,
                c1: col,
                add: true,
                shape: Look::Dot,
                rot: 0.0,
                spin: 0.0,
            };
            self.motes.push(p);
        }
    }
}

fn shot_at(s: &Shot, t: f32) -> Pos2 {
    let e = match s.kind {
        // a meteor speeds up as it falls; a rocket kicks off then cruises
        Kind::Meteor => t * t,
        Kind::Rocket => 1.0 - (1.0 - t).powf(1.6),
        _ => t,
    };
    let mut p = s.a + (s.b - s.a) * e;
    p.y -= s.arc * (t * PI).sin();
    if s.kind == Kind::Rocket {
        let n = (s.b - s.a).normalized().rot90();
        p += n * (t * 18.0).sin() * 6.0 * (1.0 - t);
    }
    p
}

/// Light, added to what's below (premultiplied colour with alpha 0), at `a` of its strength.
pub fn glow(c: Color32, a: f32) -> Color32 {
    let a = a.clamp(0.0, 1.0);
    Color32::from_rgba_premultiplied((c.r() as f32 * a) as u8, (c.g() as f32 * a) as u8, (c.b() as f32 * a) as u8, 0)
}
/// Ordinary see-through colour at `a`.
fn see(c: Color32, a: f32) -> Color32 {
    let a = a.clamp(0.0, 1.0);
    Color32::from_rgba_premultiplied(
        (c.r() as f32 * a) as u8,
        (c.g() as f32 * a) as u8,
        (c.b() as f32 * a) as u8,
        (255.0 * a) as u8,
    )
}
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// The soft round texture everything is drawn with (made once).
fn texture(ctx: &Context, s: &mut State) -> egui::TextureId {
    if let Some(t) = &s.tex {
        return t.id();
    }
    let n = 64usize;
    let mut px = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        for x in 0..n {
            let dx = (x as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let dy = (y as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let d2 = (dx * dx + dy * dy).min(1.0);
            // bright middle, long soft edge
            let f = ((1.0 - d2).powf(2.2) * 0.85 + (1.0 - d2.sqrt()).max(0.0).powf(6.0) * 0.15).clamp(0.0, 1.0);
            let v = (f * 255.0) as u8;
            px.extend_from_slice(&[v, v, v, v]);
        }
    }
    let img = ColorImage::from_rgba_premultiplied([n, n], &px);
    let h = ctx.load_texture("vfx-soft", img, TextureOptions::LINEAR);
    let id = h.id();
    s.tex = Some(h);
    id
}

struct Out {
    mesh: Mesh,
}
impl Out {
    fn quad(&mut self, c: Pos2, ax: Vec2, ay: Vec2, col: Color32) {
        let i = self.mesh.vertices.len() as u32;
        let uv = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
        let ps = [c - ax - ay, c + ax - ay, c + ax + ay, c - ax + ay];
        for k in 0..4 {
            self.mesh.vertices.push(Vertex { pos: ps[k], uv: uv[k], color: col });
        }
        self.mesh.indices.extend_from_slice(&[i, i + 1, i + 2, i, i + 2, i + 3]);
    }
    fn tri(&mut self, ps: [Pos2; 3], col: Color32) {
        let i = self.mesh.vertices.len() as u32;
        for p in ps {
            self.mesh.vertices.push(Vertex { pos: p, uv: pos2(0.5, 0.5), color: col });
        }
        self.mesh.indices.extend_from_slice(&[i, i + 1, i + 2]);
    }
    /// A soft line from `a` to `b`, `w` wide (the texture's middle row across its width).
    fn line(&mut self, a: Pos2, b: Pos2, w: f32, col: Color32) {
        let d = b - a;
        let len = d.length();
        if len < 0.5 {
            return;
        }
        let n = d / len;
        let side = n.rot90() * (w / 2.0);
        let i = self.mesh.vertices.len() as u32;
        // u across the width, v at the middle (the round texture's profile); ends a little soft
        let cap = n * (w * 0.3);
        let ps = [a - cap - side, a - cap + side, b + cap + side, b + cap - side];
        let uv = [pos2(0.0, 0.35), pos2(1.0, 0.35), pos2(1.0, 0.65), pos2(0.0, 0.65)];
        for k in 0..4 {
            self.mesh.vertices.push(Vertex { pos: ps[k], uv: uv[k], color: col });
        }
        self.mesh.indices.extend_from_slice(&[i, i + 1, i + 2, i, i + 2, i + 3]);
    }
    /// An arc strip around `c` from angle `a0` to `a1` (radius `r`, `w` wide), fading at both ends.
    fn arc(&mut self, c: Pos2, r: f32, a0: f32, a1: f32, w: f32, col: Color32, taper: bool) {
        let segs = ((a1 - a0).abs() * r / 10.0).clamp(8.0, 64.0) as usize;
        let base = self.mesh.vertices.len() as u32;
        for k in 0..=segs {
            let t = k as f32 / segs as f32;
            let a = a0 + (a1 - a0) * t;
            let dir = vec2(a.cos(), a.sin());
            let ww = if taper { w * (t * PI).sin() } else { w };
            let fade = if taper { (t * PI).sin().powf(0.5) } else { 1.0 };
            let colk = scale(col, fade);
            self.mesh.vertices.push(Vertex { pos: c + dir * (r - ww / 2.0), uv: pos2(0.0, 0.5), color: colk });
            self.mesh.vertices.push(Vertex { pos: c + dir * (r + ww / 2.0), uv: pos2(1.0, 0.5), color: colk });
        }
        for k in 0..segs as u32 {
            let i = base + k * 2;
            self.mesh.indices.extend_from_slice(&[i, i + 1, i + 3, i, i + 3, i + 2]);
        }
    }
}
fn scale(c: Color32, k: f32) -> Color32 {
    let k = k.clamp(0.0, 1.0);
    Color32::from_rgba_premultiplied(
        (c.r() as f32 * k) as u8,
        (c.g() as f32 * k) as u8,
        (c.b() as f32 * k) as u8,
        (c.a() as f32 * k) as u8,
    )
}
fn hash(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x as f32 / u32::MAX as f32
}
/// A jagged path from `a` to `b`, the same for a few frames at a time (so a bolt flickers).
fn bolt_path(a: Pos2, b: Pos2, seed: u32, out: &mut Vec<Pos2>) {
    out.clear();
    let segs = (((b - a).length() / 22.0) as usize).clamp(4, 28);
    let n = (b - a).normalized().rot90();
    let len = (b - a).length();
    for k in 0..=segs {
        let t = k as f32 / segs as f32;
        let j = if k == 0 || k == segs { 0.0 } else { (hash(seed.wrapping_add(k as u32 * 7919)) - 0.5) * len * 0.12 };
        out.push(a + (b - a) * t + n * j * (t * PI).sin());
    }
}

// ------------------------------------------------------------------------------------------ API

/// Call once a frame before drawing (with the board's whole area).
pub fn frame(now: f64, view: Rect) {
    with(|s| {
        let dt = if s.now == 0.0 { 1.0 / 60.0 } else { (now - s.now).clamp(0.0, 0.1) as f32 };
        s.now = now;
        s.dt = dt;
        s.view = view;
        s.step();
    })
}

/// Paint everything over the board (call after the board's pieces, before pop-ups).
pub fn draw(p: &Painter) {
    with(|s| {
        if s.parts.is_empty() && s.prims.is_empty() && s.shots.is_empty() && s.motes.is_empty() {
            return;
        }
        let tex = texture(p.ctx(), s);
        let mut out = Out { mesh: Mesh::with_texture(tex) };
        let now = s.now;
        // the air first, behind the rest
        for m in &s.motes {
            let t = ((now - m.t0) as f32 / m.life).clamp(0.0, 1.0);
            let a = (t * PI).sin() * 0.55;
            let r = m.s0 * 3.0;
            out.quad(m.p, vec2(r, 0.0), vec2(0.0, r), glow(m.c0, a));
        }
        for t in &s.prims {
            let k = ((now - t.t0) as f32 / t.dur).clamp(0.0, 1.0);
            let fade = 1.0 - k;
            match t.prim {
                Prim::Ring { c, r0, r1, w, col } => {
                    let e = 1.0 - (1.0 - k).powi(3);
                    let r = r0 + (r1 - r0) * e;
                    let band = (w * 1.6 + r * 0.14) * (0.35 + 0.65 * fade);
                    out.arc(c, r.max(1.0), 0.0, TAU, band * 1.8, glow(col, fade.powf(1.5) * 0.45), false);
                    out.arc(
                        c,
                        r.max(1.0),
                        0.0,
                        TAU,
                        band * 0.6,
                        glow(mix(col, Color32::WHITE, 0.35), fade.powf(1.5)),
                        false,
                    );
                }
                Prim::Bolt { a, b, w, col, seed } => {
                    let mut pts = vec![];
                    // a new shape every 50 ms: the bolt crackles
                    let flick = ((now - t.t0) / 0.05) as u32;
                    bolt_path(a, b, seed.wrapping_add(flick * 104729), &mut pts);
                    let alpha = if k < 0.15 { 1.0 } else { fade.powf(0.7) };
                    for win in pts.windows(2) {
                        out.line(win[0], win[1], w * 3.2, glow(col, alpha * 0.55));
                        out.line(win[0], win[1], w, glow(mix(col, Color32::WHITE, 0.7), alpha));
                    }
                    // a branch or two
                    if pts.len() > 6 {
                        let i = 2 + (hash(seed ^ flick) * (pts.len() - 4) as f32) as usize;
                        let from = pts[i];
                        let dir = (b - a).normalized();
                        let to = from + (dir.rot90() * (hash(seed + 3) - 0.5) * 2.0 + dir) * (b - a).length() * 0.2;
                        let mut br = vec![];
                        bolt_path(from, to, seed ^ 0xABCD ^ flick, &mut br);
                        for win in br.windows(2) {
                            out.line(win[0], win[1], w * 0.6, glow(col, alpha * 0.8));
                        }
                    }
                }
                Prim::Beam { a, b, w, col } => {
                    let alpha = if k < 0.1 { k / 0.1 } else { fade.powf(0.6) };
                    let wob = 1.0 + 0.12 * ((now * 50.0) as f32).sin();
                    out.line(a, b, w * 3.0 * wob, glow(col, alpha * 0.45));
                    out.line(a, b, w * wob, glow(col, alpha));
                    out.line(a, b, w * 0.35, glow(Color32::WHITE, alpha));
                }
                Prim::Slash { c, r, a0, a1, w, col } => {
                    // the cut sweeps across, then fades
                    let sweep = (k / 0.45).min(1.0);
                    let end = a0 + (a1 - a0) * (1.0 - (1.0 - sweep).powi(2));
                    out.arc(c, r, a0, end, w * 2.6, glow(col, fade * 0.5), true);
                    out.arc(c, r, a0, end, w, glow(mix(col, Color32::WHITE, 0.6), fade), true);
                }
                Prim::Column { x, y0, y1, w, col } => {
                    let grow = (k / 0.25).min(1.0);
                    let a = pos2(x, y0);
                    let b = pos2(x, y0 + (y1 - y0) * grow);
                    let alpha = if k < 0.6 { 1.0 } else { (1.0 - k) / 0.4 };
                    out.line(a, b, w * 2.2, glow(col, alpha * 0.35));
                    out.line(a, b, w, glow(col, alpha * 0.8));
                    out.line(a, b, w * 0.3, glow(Color32::WHITE, alpha));
                }
                Prim::Flash { col } => {
                    let a = fade.powi(2) * 0.26;
                    let v = s.view;
                    let i = out.mesh.vertices.len() as u32;
                    let cg = glow(col, a);
                    for q in [v.left_top(), v.right_top(), v.right_bottom(), v.left_bottom()] {
                        out.mesh.vertices.push(Vertex { pos: q, uv: WHITE_UV_SOFT, color: cg });
                    }
                    out.mesh.indices.extend_from_slice(&[i, i + 1, i + 2, i, i + 2, i + 3]);
                }
                Prim::Rays { c, len, n, col, seed } => {
                    let a = if k < 0.2 { k / 0.2 } else { fade.powf(0.8) };
                    let spin = (now - t.t0) as f32 * 0.35;
                    for j in 0..n {
                        let ang = j as f32 / n as f32 * TAU + spin + hash(seed + j) * 0.3;
                        let l = len * (0.6 + 0.4 * hash(seed ^ (j * 31)));
                        let d = vec2(ang.cos(), ang.sin());
                        let w0 = l * (0.07 + 0.08 * hash(seed + j * 7));
                        // a wedge of light, bright at the middle, gone at its far end
                        let i = out.mesh.vertices.len() as u32;
                        let uv = WHITE_UV_SOFT;
                        out.mesh.vertices.push(Vertex { pos: c, uv, color: glow(col, a * 0.32) });
                        out.mesh.vertices.push(Vertex { pos: c + d * l + d.rot90() * w0, uv, color: glow(col, 0.0) });
                        out.mesh.vertices.push(Vertex { pos: c + d * l - d.rot90() * w0, uv, color: glow(col, 0.0) });
                        out.mesh.indices.extend_from_slice(&[i, i + 1, i + 2]);
                    }
                }
                Prim::Glow { c, r, col } => {
                    let a = if k < 0.12 { k / 0.12 } else { fade.powf(1.3) };
                    out.quad(c, vec2(r, 0.0), vec2(0.0, r), glow(col, a));
                    out.quad(c, vec2(r * 0.35, 0.0), vec2(0.0, r * 0.35), glow(mix(col, Color32::WHITE, 0.6), a * 0.8));
                }
            }
        }
        for p in &s.parts {
            let t = ((now - p.t0) as f32 / p.life).clamp(0.0, 1.0);
            let size = p.s0 + (p.s1 - p.s0) * t;
            let col = mix(p.c0, p.c1, t);
            let a = if t < 0.1 { t / 0.1 } else { (1.0 - t).powf(1.2) };
            let c = if p.add { glow(col, a) } else { see(col, a * 0.85) };
            match p.shape {
                Look::Dot => {
                    let k = if p.add { 1.7 } else { 1.2 };
                    out.quad(p.p, vec2(size * k, 0.0), vec2(0.0, size * k), c)
                }
                Look::Streak => {
                    let sp = p.v.length();
                    let dir = if sp > 1.0 { p.v / sp } else { vec2(1.0, 0.0) };
                    let len = size + sp * 0.035;
                    out.quad(p.p, dir * len, dir.rot90() * size * 0.7, c);
                }
                Look::Shard => {
                    let d = vec2(p.rot.cos(), p.rot.sin());
                    out.tri(
                        [p.p + d * size * 1.4, p.p + d.rot90() * size * 0.6, p.p - d.rot90() * size * 0.6],
                        see(col, a),
                    );
                }
                Look::Card => {
                    let d = vec2(p.rot.cos(), p.rot.sin()) * size;
                    let e = d.rot90() * 1.4;
                    let cc = see(col, a);
                    out.tri([p.p - d - e, p.p + d - e, p.p + d + e], cc);
                    out.tri([p.p - d - e, p.p + d + e, p.p - d + e], cc);
                }
            }
        }
        for sh in &s.shots {
            let t = ((now - sh.t0) as f32 / sh.dur).clamp(0.0, 1.0);
            let at = shot_at(sh, t);
            let dir = (shot_at(sh, (t + 0.02).min(1.0)) - at).normalized();
            let sz = sh.size;
            match sh.kind {
                Kind::Orb => {
                    out.quad(at, vec2(sz * 3.0, 0.0), vec2(0.0, sz * 3.0), glow(sh.c1, 0.7));
                    out.quad(at, vec2(sz, 0.0), vec2(0.0, sz), glow(Color32::WHITE, 1.0));
                }
                Kind::Streak => {
                    out.line(at - dir * sz * 6.0, at, sz * 1.6, glow(sh.c1, 0.9));
                    out.line(at - dir * sz * 3.0, at, sz * 0.6, glow(Color32::WHITE, 1.0));
                }
                Kind::Rocket | Kind::Meteor => {
                    let k = if sh.kind == Kind::Meteor { 1.8 } else { 1.0 };
                    out.quad(at, vec2(sz * 3.5 * k, 0.0), vec2(0.0, sz * 3.5 * k), glow(sh.c1, 0.8));
                    out.quad(at, vec2(sz * 1.4 * k, 0.0), vec2(0.0, sz * 1.4 * k), glow(Color32::WHITE, 1.0));
                    out.line(at - dir * sz * 5.0 * k, at, sz * 1.6 * k, glow(sh.c2, 0.8));
                }
                Kind::Spinner => {
                    let a = (now - sh.t0) as f32 * 22.0;
                    let d = vec2(a.cos(), a.sin()) * sz * 1.8;
                    out.line(at - d, at + d, sz * 0.9, glow(sh.c1, 1.0));
                    out.line(at - d.rot90(), at + d.rot90(), sz * 0.9, glow(sh.c2, 0.8));
                }
            }
        }
        if !out.mesh.vertices.is_empty() {
            p.add(Shape::mesh(out.mesh));
        }
    })
}
/// A point of the soft texture that's fully white (for flat fills in the same mesh).
const WHITE_UV_SOFT: Pos2 = pos2(0.5, 0.5);

/// Something flying from `a` to `b` over `dur` seconds (arcing `arc` px), landing as `hit`, starting
/// `delay` seconds from now.
#[allow(clippy::too_many_arguments)]
pub fn shot_later(
    delay: f64,
    kind: Kind,
    a: Pos2,
    b: Pos2,
    dur: f32,
    arc: f32,
    c1: Color32,
    c2: Color32,
    size: f32,
    hit: Option<Hit>,
) {
    with(|s| {
        let sh = Shot { a, b, t0: 0.0, dur, arc, kind, c1, c2, size, hit, last: a, trail_acc: 0.0 };
        if delay <= 0.0 {
            s.run(Ev::Shot(sh))
        } else {
            s.later_(delay, Ev::Shot(sh))
        }
    })
}
/// A burst `delay` seconds from now.
pub fn burst_later(delay: f64, style: Style, at: Pos2, c1: Color32, c2: Color32, power: f32) {
    with(|s| {
        if delay <= 0.0 {
            s.burst(style, at, c1, c2, power)
        } else {
            s.later_(delay, Ev::Burst(style, at, c1, c2, power))
        }
    })
}
fn prim_later(delay: f64, prim: Prim, dur: f32) {
    with(|s| {
        let t = Timed { prim, t0: 0.0, dur };
        if delay <= 0.0 {
            s.run(Ev::Prim(t))
        } else {
            s.later_(delay, Ev::Prim(t))
        }
    })
}
/// A ring of light spreading from `c` (radius `r0` to `r1`).
pub fn ring(delay: f64, c: Pos2, r0: f32, r1: f32, w: f32, col: Color32, dur: f32) {
    prim_later(delay, Prim::Ring { c, r0, r1, w, col }, dur)
}
/// A beam of light from `a` to `b`.
pub fn beam(delay: f64, a: Pos2, b: Pos2, w: f32, col: Color32, dur: f32) {
    prim_later(delay, Prim::Beam { a, b, w, col }, dur)
}
/// A column of light coming down at `x` from the top to `y1`.
pub fn column(delay: f64, x: f32, y1: f32, w: f32, col: Color32, dur: f32) {
    let top = with(|s| s.view.top()) - 20.0;
    prim_later(delay, Prim::Column { x, y0: top, y1, w, col }, dur)
}
/// The whole board lights up for a moment.
pub fn flash(delay: f64, col: Color32, dur: f32) {
    prim_later(delay, Prim::Flash { col }, dur)
}
/// Turning rays of light behind something (a champion's entrance).
pub fn rays(delay: f64, c: Pos2, len: f32, n: u32, col: Color32, dur: f32) {
    let seed = (c.x * 3.0 + c.y) as u32;
    prim_later(delay, Prim::Rays { c, len, n, col, seed }, dur)
}
/// A soft light at `c`.
pub fn bloom(delay: f64, c: Pos2, r: f32, col: Color32, dur: f32) {
    prim_later(delay, Prim::Glow { c, r, col }, dur)
}
/// Shake the board (`amp` px, for `dur` s); a stronger shake replaces a weaker one.
pub fn shake(delay: f64, amp: f32, dur: f32) {
    with(|s| if delay <= 0.0 { s.shake_(amp, dur) } else { s.later_(delay, Ev::Shake(amp, dur)) })
}
/// How far the board is shaken this frame.
pub fn shake_offset() -> Vec2 {
    with(|s| {
        let (t0, amp, dur) = s.shake;
        let k = ((s.now - t0) as f32 / dur.max(0.01)).clamp(0.0, 1.0);
        if k >= 1.0 || amp <= 0.0 {
            return Vec2::ZERO;
        }
        let a = amp * (1.0 - k).powi(2);
        let t = (s.now - t0) as f32;
        vec2((t * 61.0).sin() + (t * 23.0).cos() * 0.5, (t * 53.0).cos() + (t * 31.0).sin() * 0.5) * a * 0.66
    })
}
/// The air over the board: `n` drifting motes in these colours (0 for none).
pub fn ambient(n: usize, c1: Color32, c2: Color32) {
    with(|s| {
        s.mote_n = if s.quality == Quality::Light { n / 3 } else { n };
        s.mote_cols = [c1, c2];
        if s.mote_n == 0 {
            s.motes.clear();
        }
    })
}
/// Whether an effect is still playing (keep repainting; the AI waits for big ones: see `cine.rs`).
pub fn busy() -> bool {
    with(|s| s.now < s.busy_until || !s.later.is_empty() || !s.shots.is_empty())
}
pub fn set_quality(q: Quality) {
    with(|s| {
        s.quality = q;
        let cap = s.cap();
        s.parts.truncate(cap);
    })
}
pub fn quality() -> Quality {
    with(|s| s.quality)
}
/// Clear everything (a new game, a different screen).
pub fn clear() {
    with(|s| {
        s.parts.clear();
        s.prims.clear();
        s.shots.clear();
        s.later.clear();
        s.motes.clear();
        s.shake = (0.0, 0.0, 0.0);
        s.busy_until = 0.0;
    })
}
#[cfg(test)]
pub fn counts() -> (usize, usize, usize, usize) {
    with(|s| (s.parts.len(), s.prims.len(), s.shots.len(), s.later.len()))
}

/// A soft pool of light drawn straight away (the board's lighting, not a timed effect): `col` added
/// at strength `a` in an ellipse of half-size `r`.
pub fn light(p: &Painter, c: Pos2, r: Vec2, col: Color32, a: f32) {
    with(|s| {
        let tex = texture(p.ctx(), s);
        let mut out = Out { mesh: Mesh::with_texture(tex) };
        out.quad(c, vec2(r.x, 0.0), vec2(0.0, r.y), glow(col, a));
        p.add(Shape::mesh(out.mesh));
    })
}

/// Darkened edges: black at `a` at the rim of `r`, clear `w` points in.
pub fn vignette(p: &Painter, r: Rect, w: f32, a: f32) {
    let inner = r.shrink(w);
    let dark = Color32::from_rgba_premultiplied(0, 0, 0, (255.0 * a.clamp(0.0, 1.0)) as u8);
    let clear = Color32::TRANSPARENT;
    let mut m = Mesh::default();
    let o = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
    let i = [inner.left_top(), inner.right_top(), inner.right_bottom(), inner.left_bottom()];
    for v in o {
        m.colored_vertex(v, dark);
    }
    for v in i {
        m.colored_vertex(v, clear);
    }
    for k in 0..4u32 {
        let n = (k + 1) % 4;
        m.add_triangle(k, n, 4 + n);
        m.add_triangle(k, 4 + n, 4 + k);
    }
    p.add(Shape::mesh(m));
}

#[cfg(test)]
mod tests {
    use super::*;
    const STYLES: [Style; 18] = [
        Style::Storm,
        Style::Flame,
        Style::Blast,
        Style::Arcane,
        Style::Void,
        Style::Blades,
        Style::Wind,
        Style::Bloom,
        Style::Frost,
        Style::Radiance,
        Style::Shadow,
        Style::Shots,
        Style::Quake,
        Style::Tide,
        Style::Sand,
        Style::Song,
        Style::Cards,
        Style::Hextech,
    ];

    #[test]
    fn every_style_bursts_lands_and_clears_up() {
        let view = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0));
        let ctx = Context::default();
        clear();
        let mut t = 1.0;
        frame(t, view);
        for (i, st) in STYLES.iter().enumerate() {
            burst_later(0.0, *st, pos2(100.0 + i as f32 * 50.0, 400.0), Color32::RED, Color32::GOLD, 1.5);
        }
        shot_later(
            0.0,
            Kind::Rocket,
            pos2(10.0, 700.0),
            pos2(600.0, 200.0),
            0.4,
            80.0,
            Color32::RED,
            Color32::GOLD,
            6.0,
            Some(Hit { style: Style::Blast, c1: Color32::RED, c2: Color32::GOLD, power: 2.0 }),
        );
        assert!(busy());
        let (n, ..) = counts();
        assert!(n > 100 && n <= 1800, "{n} particles");
        // drawing works (and is one mesh)
        let _ = ctx.run_ui(Default::default(), |ui| {
            let p = ui.painter().clone();
            draw(&p);
        });
        // a few seconds later everything is gone
        for _ in 0..240 {
            t += 1.0 / 60.0;
            frame(t, view);
        }
        let (n, prims, shots, later) = counts();
        assert_eq!((n, prims, shots, later), (0, 0, 0, 0));
        assert!(!busy());
        assert_eq!(shake_offset(), Vec2::ZERO);
    }

    #[test]
    fn the_light_version_is_lighter_and_never_shakes() {
        let view = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 800.0));
        clear();
        set_quality(Quality::Light);
        frame(1.0, view);
        burst_later(0.0, Style::Quake, pos2(200.0, 400.0), Color32::RED, Color32::GOLD, 3.0);
        frame(1.02, view);
        assert_eq!(shake_offset(), Vec2::ZERO);
        let (light, ..) = counts();
        clear();
        set_quality(Quality::Full);
        frame(2.0, view);
        burst_later(0.0, Style::Quake, pos2(200.0, 400.0), Color32::RED, Color32::GOLD, 3.0);
        frame(2.02, view);
        let (full, ..) = counts();
        assert!(light * 2 < full, "light {light}, full {full}");
        assert_ne!(shake_offset(), Vec2::ZERO);
        clear();
    }

    #[test]
    fn particles_never_pass_the_cap() {
        let view = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 800.0));
        clear();
        frame(1.0, view);
        for _ in 0..200 {
            burst_later(0.0, Style::Blast, pos2(200.0, 400.0), Color32::RED, Color32::GOLD, 3.0);
        }
        assert!(counts().0 <= 1800);
        clear();
    }
}
