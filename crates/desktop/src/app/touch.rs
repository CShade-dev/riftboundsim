//! Fingers on the game board. A mouse uses egui's clicks and drags (app.rs); a finger needs more
//! than that, because a press that lasts is how you read a card, and it must never play one.
//!
//! One finger, one `Grip`, decided by what it does:
//! - a quick tap (short and still) is a click, exactly as before: select, target, choose;
//! - held still, the card under it shows large (`hold_reader`); sliding reads the others, and
//!   lifting does nothing;
//! - on a card in your hand the reader shows at once, and sliding along the hand reads the rest;
//!   pulling a card up out of the hand picks it up: drop it on the board to play it (on a target,
//!   on a battlefield or your base), or back in your hand to put it away;
//! - dragging your ready units moves them to where they're dropped.

use super::*;

/// A tap: lifted within this distance of where it went down...
pub(super) const TAP_SLOP: f32 = 10.0;
/// ...and this soon. Still for longer, it reads instead.
pub(super) const HOLD_READ: f64 = 0.35;
/// A finger on a card in your hand shows its reader after this long (a tap doesn't flash it).
pub(super) const HAND_READ: f64 = 0.12;

/// What a finger on the board has become.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum GripKind {
    /// just down: a tap if it lifts soon and close by
    Undecided,
    /// on your hand: the card under it shows large; sliding along the hand reads the others
    Hand,
    /// this hand card, pulled up out of the hand: dropping it on the board plays it
    Fling(u32),
    /// your ready units, dragged toward a battlefield or your base
    Move,
    /// held still: the card under it shows large, sliding reads others, lifting does nothing
    Read,
    /// slid off something that doesn't drag: lifting does nothing
    Idle,
}

/// The finger on the board, from the moment it goes down until it lifts.
#[derive(Clone, Copy, Debug)]
pub(super) struct Grip {
    pub origin: Pos2,
    pub at: Pos2,
    pub t0: f64,
    /// what it went down on
    pub start: Option<Hit>,
    pub kind: GripKind,
    /// the farthest it has been from `origin`
    pub moved: f32,
    /// the hand card under it (while in the hand): the one that comes up if it's pulled out
    pub card: Option<u32>,
}

impl Grip {
    /// The reader shows for whatever is under the finger.
    pub(super) fn reading(&self, now: f64) -> bool {
        match self.kind {
            GripKind::Read => true,
            GripKind::Hand => self.moved > TAP_SLOP || now - self.t0 >= HAND_READ,
            _ => false,
        }
    }
}

/// Where a finger went down, slid and lifted this frame (from the pointer events, which carry the
/// position even when the finger is gone by the end of the frame).
pub(super) fn finger(ctx: &egui::Context) -> (Option<Pos2>, Option<Pos2>, Option<Pos2>, bool) {
    ctx.input(|i| {
        let (mut down, mut up) = (None, None);
        for e in &i.events {
            if let egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, .. } = e {
                if *pressed {
                    down = Some(*pos);
                    up = None;
                } else {
                    up = Some(*pos);
                }
            }
        }
        (down, up, i.pointer.latest_pos(), i.pointer.primary_down())
    })
}

impl App {
    /// The game board's input from a finger (see the module notes). `hits` are this frame's.
    pub(super) fn touch_input(&mut self, ctx: &egui::Context, g: &mut Game, fr: &Frame, now: f64) {
        // a screenshot scene holds its finger where it put it
        if self.scene_finger.is_some() {
            if let (Some(p), Some(gr)) = (self.fake_at, self.grip.as_mut()) {
                gr.at = p;
            }
            return;
        }
        let tap = self.touch_tap(ctx, now);
        let (down, up, pos, held) = finger(ctx);
        let hits = &fr.hits;
        let hand_top = fr.hand_area.map(|r| r.top()).unwrap_or(f32::INFINITY);
        let locked = self.puzzle_locked();
        if let Some(o) = down {
            let start = phone::pick(o, hits);
            let card = match start {
                Some(Hit::Hand(u)) => Some(u),
                _ => None,
            };
            self.grip = Some(Grip {
                origin: o,
                at: o,
                t0: now,
                start,
                kind: if card.is_some() { GripKind::Hand } else { GripKind::Undecided },
                moved: 0.0,
                card,
            });
            self.drag = None;
        }
        let Some(mut gr) = self.grip else { return };
        let prev = gr.at;
        // where it is now: the lift if it lifted this frame
        if let Some(p) = up.or(pos) {
            gr.at = p;
            gr.moved = gr.moved.max((p - gr.origin).length());
        }
        let you = self.seats().0;
        match gr.kind {
            GripKind::Undecided => {
                if gr.moved > TAP_SLOP {
                    gr.kind = GripKind::Idle;
                    if let Some(Hit::Unit(uid)) = gr.start {
                        let mine = g.unit(uid).is_some_and(|u| u.ctrl == you && !u.exhausted);
                        if mine
                            && !locked
                            && g.pending.is_none()
                            && g.is_open_main(you)
                            && !matches!(self.sel, Sel::Card { .. } | Sel::Ability { .. })
                        {
                            let mut v = self.sel_units();
                            if !v.contains(&uid) {
                                v = vec![uid];
                            }
                            self.sel = Sel::Units(v);
                            self.drag = Some(Hit::Unit(uid));
                            gr.kind = GripKind::Move;
                        }
                    }
                } else if now - gr.t0 >= HOLD_READ {
                    gr.kind = GripKind::Read;
                }
            }
            GripKind::Hand => {
                // sliding along the hand moves to the card under the finger; heading up, it keeps
                // the one it has (a pull that drifts sideways doesn't swap cards on the way out)
                let d = gr.at - prev;
                let heading_up = d.y < 0.0 && -d.y > d.x.abs();
                if gr.at.y >= hand_top && !heading_up {
                    if let Some(Hit::Hand(u)) = phone::pick(gr.at, hits) {
                        gr.card = Some(u);
                    }
                }
                let pulled = gr.at.y < hand_top - 10.0 && gr.origin.y - gr.at.y > 20.0;
                if pulled && !locked && g.pending.is_none() && up.is_none() {
                    if let Some(c) = gr.card.and_then(|u| g.card_in_hand(you, u)) {
                        if !matches!(&self.sel, Sel::Card { card, from_hidden: None, .. } if card.uid == c.uid) {
                            self.select_card(g, c.clone(), None, now);
                        }
                        self.drag = Some(Hit::Hand(c.uid));
                        gr.kind = GripKind::Fling(c.uid);
                    }
                }
            }
            GripKind::Fling(u) => {
                // back down into the hand: put it away (and keep reading)
                if gr.at.y > hand_top + 6.0 || g.pending.is_some() {
                    self.drag = None;
                    if matches!(&self.sel, Sel::Card { card, .. } if card.uid == u) {
                        self.sel = Sel::None;
                    }
                    gr.kind = GripKind::Hand;
                }
            }
            GripKind::Move | GripKind::Read | GripKind::Idle => {}
        }
        if let Some(at) = up {
            self.grip = None;
            self.drag = None;
            match gr.kind {
                _ if tap.is_some() => match phone::pick(at, hits) {
                    Some(h) => self.on_hit(g, h, now, false),
                    None => {
                        if !matches!(self.sel, Sel::None) && g.pending.is_none() {
                            self.sel = Sel::None
                        }
                    }
                },
                GripKind::Fling(u) => self.fling_drop(g, u, at, hits, now),
                GripKind::Move => self.move_drop(g, at, hits, now),
                _ => {}
            }
        } else if !held && down.is_none() {
            // the finger went without a lift we saw (it left the window): nothing happens
            self.grip = None;
            self.drag = None;
        } else {
            self.grip = Some(gr);
        }
    }

    /// Where this frame's lift is a tap, if it is one (short, still, and not yet anything else).
    pub(super) fn touch_tap(&self, ctx: &egui::Context, now: f64) -> Option<Pos2> {
        let (down, up, _, _) = finger(ctx);
        let up = up?;
        if let Some(d) = down {
            return ((up - d).length() <= TAP_SLOP).then_some(up);
        }
        let gr = self.grip?;
        let moved = gr.moved.max((up - gr.origin).length());
        let open = matches!(gr.kind, GripKind::Undecided | GripKind::Hand);
        (open && moved <= TAP_SLOP && now - gr.t0 < HOLD_READ).then_some(up)
    }

    /// The place on the board under `pos`: a battlefield (or its hidden card, or a unit standing on
    /// it), or your base (or something of yours in it).
    pub(super) fn drop_dest(&self, g: &Game, pos: Pos2, hits: &[(Rect, Hit, bool)]) -> Option<Dest> {
        let you = self.seats().0;
        let modal = hits.iter().any(|h| h.2);
        for (r, h, m) in hits.iter().rev() {
            if !r.contains(pos) || (modal && !m) {
                continue;
            }
            match *h {
                Hit::Bf(i) | Hit::Fd(i) => return Some(Dest::Bf(i)),
                Hit::Base => return Some(Dest::Base),
                Hit::Unit(u) | Hit::Gear(u) => match g.loc_of(u) {
                    Some(Loc::Bf(i)) => return Some(Dest::Bf(i)),
                    Some(Loc::Base(pi)) if pi == you => return Some(Dest::Base),
                    _ => {}
                },
                Hit::Legend(pi) if pi == you => return Some(Dest::Base),
                _ => {}
            }
        }
        None
    }

    /// Where the pointer is (or pretends to be, for screenshots).
    pub(super) fn pointer_at(&self, ctx: &egui::Context) -> Option<Pos2> {
        self.fake_at.or_else(|| ctx.pointer_hover_pos())
    }

    /// The place a dragged card or units would land on now (for the drop highlight).
    pub(super) fn drop_over(&self, ctx: &egui::Context, g: &Game) -> Option<Dest> {
        self.drag?;
        let pos = self.pointer_at(ctx)?;
        let d = self.drop_dest(g, pos, &self.last_hits)?;
        self.dest_ok(g, d).then_some(d)
    }

    /// A hand card let go on the board (`at`, above the hand: a drop back in the hand never gets here).
    fn fling_drop(&mut self, g: &mut Game, u: u32, at: Pos2, hits: &[(Rect, Hit, bool)], now: f64) {
        let dest = self.drop_dest(g, at, hits);
        let target = match phone::pick(at, hits) {
            Some(h @ (Hit::Unit(x) | Hit::Gear(x))) if self.sel_targets().contains(&x) => Some(h),
            _ => None,
        };
        let Sel::Card { card, info, p, mode, touched, .. } = &mut self.sel else { return };
        if card.uid != u {
            return;
        }
        if !info.ok {
            let why = if info.reason.is_empty() { "Can't play that now".to_string() } else { info.reason.clone() };
            self.sel = Sel::None;
            return self.toast(why, OPP, now);
        }
        // dropped where it can go: that's where it goes, whatever it still needs first
        let legal = dest.filter(|d| info.locs.as_ref().is_some_and(|l| l.contains(d)));
        if !matches!(mode, Mode::Tg | Mode::Sac) {
            if let Some(d) = legal {
                p.loc = Some(d);
            }
        }
        *touched = true;
        match *mode {
            Mode::Tg | Mode::Sac => {
                // on a target: that's it; elsewhere it stays up, waiting for a tap on one
                if let Some(h) = target {
                    self.on_hit(g, h, now, false);
                }
            }
            Mode::Loc => {
                if legal.is_some() {
                    let a = self.advance(g, true, now);
                    self.finish(g, a, now);
                } else if dest.is_some() {
                    self.toast("It can't go there".into(), OPP, now);
                }
            }
            Mode::Ready => {
                let a = self.commit_action();
                self.finish(g, a, now);
            }
            // an extra cost to pay first (a card to discard): it stays up for that
            _ => {}
        }
    }

    /// Ready units let go at `at`.
    fn move_drop(&mut self, g: &mut Game, at: Pos2, hits: &[(Rect, Hit, bool)], now: f64) {
        match self.drop_dest(g, at, hits) {
            Some(d) if self.dest_ok(g, d) => {
                let h = match d {
                    Dest::Bf(i) => Hit::Bf(i),
                    Dest::Base => Hit::Base,
                };
                self.on_hit(g, h, now, true);
            }
            // back where they stand (or nowhere): still selected, for a tap on a battlefield
            Some(d) if self.sel_units().iter().any(|u| here(g, *u) != Some(d)) => {
                self.toast("Those units can't move there".into(), OPP, now);
            }
            _ => {}
        }
    }

    /// The words beside a card being dragged: what letting go does here.
    pub(super) fn fling_hint(&self, g: &Game, over: Option<Hit>, dest: Option<Dest>) -> Option<(String, Color32)> {
        let Some(GripKind::Fling(_)) = self.grip.map(|gr| gr.kind) else { return None };
        let Sel::Card { info, mode, .. } = &self.sel else { return None };
        if !info.ok {
            return Some((
                if info.reason.is_empty() { "Can't play that now".into() } else { info.reason.clone() },
                OPP,
            ));
        }
        let ok = |d: Dest| self.dest_ok(g, d);
        Some(match mode {
            Mode::Tg | Mode::Sac => match over {
                Some(Hit::Unit(x) | Hit::Gear(x)) if self.sel_targets().contains(&x) => {
                    (if *mode == Mode::Sac { "Kill this one" } else { "Choose this" }.into(), OK)
                }
                _ => (if *mode == Mode::Sac { "Drop on a unit to kill" } else { "Drop on a target" }.into(), WARN),
            },
            Mode::Loc => match dest {
                Some(d) if ok(d) => ("Play here".into(), OK),
                _ => ("Drop on your base or a battlefield".into(), WARN),
            },
            Mode::Discard => ("Let go, then pick a card to discard".into(), WARN),
            _ => ("Let go to play".into(), OK),
        })
    }
}

/// Where a unit stands, as a place to move to.
fn here(g: &Game, uid: u32) -> Option<Dest> {
    match g.loc_of(uid)? {
        Loc::Bf(i) => Some(Dest::Bf(i)),
        Loc::Base(_) => Some(Dest::Base),
    }
}

impl App {
    /// Screenshot scenes on the board scene (RB_FINGER): a unit card pulled up over a battlefield
    /// (`card`), a spell aimed at an enemy (`aim`), a finger reading a hand card (`read`), your
    /// legend's abilities beside it (`ability`).
    pub(super) fn scene_finger(&mut self, k: &str) {
        let you = self.seats().0;
        let Some(g) = self.g.as_mut() else { return };
        for _ in 0..4 {
            let uid = g.uid();
            g.players[you].runes.push(Rune { uid, dom: Dom::Fury, exhausted: false });
        }
        let hold = |g: &mut Game, name: &str| {
            let uid = g.uid();
            g.players[you].hand.push(Card { uid, id: Cid::named(name) });
            uid
        };
        let grip = |kind: GripKind, card: Option<u32>| Grip {
            origin: pos2(0.0, 2000.0),
            at: Pos2::ZERO,
            t0: -10.0,
            start: card.map(Hit::Hand),
            kind,
            moved: 400.0,
            card,
        };
        match k {
            "card" | "aim" => {
                let (name, aim) = if k == "card" {
                    ("Blazing Scorcher", Hit::Bf(0))
                } else {
                    let foe = g.bfs[1].units.first().map(|u| u.uid).unwrap_or_default();
                    ("Void Seeker", Hit::Unit(foe))
                };
                let c = hold(g, name);
                let card = g.players[you].hand.last().cloned().unwrap();
                let g2 = g.clone();
                self.select_card(&g2, card, None, 0.0);
                self.drag = Some(Hit::Hand(c));
                self.grip = Some(grip(GripKind::Fling(c), Some(c)));
                self.scene_finger = Some(aim);
            }
            "read" => {
                let c = hold(g, "Chemtech Enforcer");
                self.grip = Some(grip(GripKind::Hand, Some(c)));
                self.scene_finger = Some(Hit::Hand(c));
            }
            "ability" => {
                g.players[you].legend.id = Cid::named("Viktor, Herald of the Arcane");
                let l = &g.players[you].legend;
                self.sel = Sel::Inspect(l.id, Some(l.uid));
            }
            _ => {}
        }
    }
}
