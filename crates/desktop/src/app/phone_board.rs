//! The game board on a phone. Same rules, same pieces, same taps as the desktop board; laid out for
//! a phone held upright (opponent at the top, the battlefields stacked in the middle, you and your
//! hand at the bottom) or sideways (the desktop's arrangement, with the side panel narrowed to a
//! column of controls). The desktop side panel's parts move: the card reader becomes press-and-hold,
//! the selection's buttons become a tray over your hand, the log, rules and leaving go in the drawer
//! (☰), and the latest event shows as a line over the battlefields.

use super::*;

/// What a selection can do right now (the desktop side panel's buttons): a message, then buttons.
pub(super) struct Tray {
    pub msg: String,
    pub col: Color32,
    pub btns: Vec<(String, Btn, (Color32, Color32), bool)>,
}

impl App {
    pub(super) fn sel_tray(&self, g: &Game) -> Option<Tray> {
        let mut t = Tray { msg: String::new(), col: WARN, btns: vec![] };
        match &self.sel {
            Sel::Card { card, info, hide, p: pr, mode, from_hidden, .. } => {
                let (m, c) = if !info.ok {
                    (info.reason.clone(), OPP)
                } else {
                    (
                        match mode {
                            Mode::Discard => "Pick a card to discard".into(),
                            Mode::Sac => "Pick a unit to kill (extra cost)".into(),
                            Mode::Tg => info
                                .tg
                                .as_ref()
                                .map(|t| format!("{} ({}/{})", t.prompt, pr.targets.len(), t.n.min(t.options.len())))
                                .unwrap_or_default(),
                            Mode::Loc => "Tap your base or a battlefield".into(),
                            Mode::HideBf => "Tap a battlefield to hide it at".into(),
                            _ => {
                                if from_hidden.is_some() {
                                    "Free from hiding".into()
                                } else {
                                    info.cost
                                        .as_ref()
                                        .map(|c| {
                                            format!(
                                                "Cost: {} Energy{}",
                                                c.energy,
                                                if c.power > 0 {
                                                    format!(
                                                        " + {} {} power",
                                                        c.power,
                                                        c.dom.map(|d| d.name()).unwrap_or("")
                                                    )
                                                } else {
                                                    String::new()
                                                }
                                            )
                                        })
                                        .unwrap_or_default()
                                }
                            }
                        },
                        WARN,
                    )
                };
                t.msg = m;
                t.col = c;
                if info.ok && info.can_accel && from_hidden.is_none() {
                    t.btns.push((
                        format!("{}Accelerate", if pr.accelerate { "✓ " } else { "" }),
                        Btn::Accel,
                        if pr.accelerate { selected() } else { slate() },
                        true,
                    ));
                }
                if info.ok && info.can_discount && !info.must_discount {
                    t.btns.push((
                        format!(
                            "{}{}",
                            if pr.discount { "✓ " } else { "" },
                            info.extra_label.clone().unwrap_or_else(|| {
                                let pm = &def(card.id).script.play;
                                if pm.paid_discount > 0 {
                                    format!("Discard {} for −{}", pm.discard_extra, pm.paid_discount)
                                } else {
                                    format!("Discard {}", pm.discard_extra)
                                }
                            })
                        ),
                        Btn::Disc,
                        if pr.discount { selected() } else { slate() },
                        true,
                    ));
                }
                if hide.is_ok() && *mode != Mode::HideBf {
                    t.btns.push(("Hide".into(), Btn::Hide, slate(), true));
                }
                t.btns.push(("Cancel".into(), Btn::Cancel, slate(), true));
                if info.ok && matches!(mode, Mode::Ready | Mode::Loc) {
                    t.btns.push((
                        if *mode == Mode::Loc {
                            "Play to Base"
                        } else if from_hidden.is_some() {
                            "Play from Hiding"
                        } else {
                            "Play"
                        }
                        .into(),
                        Btn::Play,
                        accent(),
                        true,
                    ));
                }
            }
            Sel::Units(us) => {
                let tot: i32 = us.iter().filter_map(|u| g.unit(*u)).map(|u| g.might(u)).sum();
                t.msg = format!(
                    "{} unit{} · {tot} Might · tap a battlefield",
                    us.len(),
                    if us.len() > 1 { "s" } else { "" }
                );
                t.btns.push(("Cancel".into(), Btn::Cancel, slate(), true));
            }
            Sel::Ability { tg, .. } => {
                t.msg = tg.prompt.clone();
                t.btns.push(("Cancel".into(), Btn::Cancel, slate(), true));
            }
            Sel::Inspect(id, _) => {
                t.msg = def(*id).name.to_string();
                t.col = GOLD2;
                t.btns.push(("Close".into(), Btn::Cancel, slate(), true));
            }
            Sel::None => return None,
        }
        Some(t)
    }

    /// The main button's state: (label, look, label colour, enabled, pulse).
    fn main_btn(&self, g: &Game, now: f64) -> (String, (Color32, Color32), Color32, bool, f32) {
        let (you, _) = self.seats();
        if g.winner.is_some() || g.phase == Phase::Mulligan || g.pending.is_some() {
            ("…".to_string(), slate(), DIM, false, 0.0)
        } else if g.has_priority(you) && (!g.chain.is_empty() || g.showdown.is_some()) {
            ("Pass".into(), accent(), ON_ACCENT, true, 0.0)
        } else if g.is_open_main(you) {
            let idle = !self.human_has_options(g) && g.movable_units(you).is_empty();
            (
                "End Turn".into(),
                accent(),
                ON_ACCENT,
                true,
                if idle { 0.45 + 0.35 * (now as f32 * 2.0).sin() } else { 0.0 },
            )
        } else {
            (if g.active == you { "Wait".into() } else { "Their Turn".into() }, slate(), DIM, false, 0.0)
        }
    }

    /// What the player is waiting on, when nothing is selected.
    fn hint(&self, g: &Game) -> String {
        let (you, foe) = self.seats();
        let who = if g.players.len() > 2 {
            let w = g.pending_req().map(|r| r.player()).or(g.priority).unwrap_or(g.active);
            g.players[w].name.clone()
        } else {
            self.foe_name()
        };
        if g.winner.is_some() {
            String::new()
        } else if g.has_priority(you) && !g.chain.is_empty() {
            if self.should_stop(g) {
                "Respond or pass".into()
            } else {
                "Passing…".into()
            }
        } else if g.has_priority(you) && g.showdown.is_some() {
            if self.should_stop(g) {
                "Showdown: play or pass".into()
            } else {
                "Passing…".into()
            }
        } else if g.is_open_main(you) {
            "Your turn".into()
        } else if g.priority == Some(foe) || g.players.len() > 2 {
            format!("{who} is thinking…")
        } else {
            String::new()
        }
    }

    pub(super) fn draw_game_phone(
        &self,
        ctx: &egui::Context,
        p: &Painter,
        full: Rect,
        g: &Game,
        now: f64,
        fr: &mut Frame,
    ) {
        let (you, foe) = self.seats();
        let tall = self.form == Form::Tall;
        let replay = self.screen == Screen::Replay;
        let reveal = (replay && self.viewer.as_ref().is_some_and(|v| v.reveal)) || self.puzzle_reveal();
        let open = g.is_open_main(you) && !replay && !self.puzzle_locked();
        let multi = g.players.len() > 2;
        let targets = self.sel_targets();
        let picked = self.sel_picked();
        let sel_units = self.sel_units();
        // the place a dragged card or units would land on, lit up
        let over = self.drop_over(ctx, g);
        // ---------------- layout
        let ctl_w = if tall { 0.0 } else { 118.0 };
        let board = Rect::from_min_max(full.min, pos2(full.right() - ctl_w, full.bottom()));
        fr.board = Some(board);
        let ctl = Rect::from_min_max(pos2(board.right(), full.top()), full.max);
        // upright, the bases and the hand grow with the screen (an SE to a Pro Max)
        let fh = full.height();
        let (top_h, base_h, bar_h, hand_h) = if tall {
            (56.0, (fh * 0.105).clamp(66.0, 84.0), 58.0, if replay { 96.0 } else { (fh * 0.19).clamp(108.0, 156.0) })
        } else {
            (30.0, 64.0, 0.0, 78.0)
        };
        // a replay upright: its controls along the bottom, under the hand
        let rep_h = if replay && tall { self.replay_bar_h() } else { 0.0 };
        let uh = if tall { 64.0 } else { 54.0 };
        let uw = uh * 92.0 / 112.0;
        let k = uh / 112.0;
        let top = Rect::from_min_size(board.min, vec2(board.width(), top_h));
        let opp_base = Rect::from_min_size(pos2(board.left(), top.bottom()), vec2(board.width(), base_h));
        let hand = Rect::from_min_max(
            pos2(board.left(), board.bottom() - rep_h - hand_h),
            pos2(board.right(), board.bottom() - rep_h),
        );
        let bar = Rect::from_min_max(pos2(board.left(), hand.top() - bar_h), pos2(board.right(), hand.top()));
        let my_base = Rect::from_min_max(pos2(board.left(), bar.top() - base_h), pos2(board.right(), bar.top()));
        // a puzzle's goal: a strip over the battlefields upright, a box in the control column sideways
        let pz_h = if self.puzzle.is_some() && !replay && tall { 36.0 } else { 0.0 };
        let pz_area = if tall {
            Rect::from_min_max(
                pos2(board.left() + 6.0, opp_base.bottom() + 2.0),
                pos2(board.right() - 6.0, opp_base.bottom() + 2.0 + pz_h),
            )
        } else {
            Rect::from_min_max(pos2(ctl.left() + 4.0, ctl.top() + 96.0), pos2(ctl.right() - 4.0, ctl.bottom() - 74.0))
        };
        let bf_area = Rect::from_min_max(
            pos2(board.left() + 6.0, opp_base.bottom() + 4.0 + pz_h),
            pos2(board.right() - 6.0, my_base.top() - 4.0),
        );
        let unit_stats = |u: &Unit| -> UnitStats {
            let mut kws = vec![];
            let a = g.assault(u);
            if a > 0 {
                kws.push(if a > 1 { "ASSAULT 2" } else { "ASSAULT" });
            }
            if g.shield(u) > 0 {
                kws.push("SHIELD");
            }
            if g.ganking(u) {
                kws.push("GANK");
            }
            if u.temporary {
                kws.push("TEMP");
            }
            UnitStats { might: g.might(u), base: def(u.id).might, damage: u.damage, exhausted: u.exhausted, kws }
        };
        let draw_units = |fr: &mut Frame, units: Vec<&Unit>, row: Rect| {
            if units.is_empty() {
                return;
            }
            let gap = 5.0;
            // an exhausted unit lies sideways, so it takes a wider slot
            let slot = |u: &Unit| if u.exhausted { uh } else { uw };
            let total: f32 = units.iter().map(|u| slot(u)).sum::<f32>() + (units.len() as f32 - 1.0) * gap;
            // sideways units are only as tall as a unit is wide
            let tallest = if units.iter().all(|u| u.exhausted) { uw } else { uh };
            let scale = ((row.width() - 8.0) / total).min(row.height() / tallest).min(1.0);
            let mut x = row.center().x - total * scale / 2.0;
            for u in units {
                let sw = slot(u) * scale;
                let c = pos2(x + sw / 2.0, row.center().y);
                let r = Rect::from_center_size(c, vec2(uw, uh) * scale);
                let hit = Rect::from_center_size(c, if u.exhausted { vec2(uh, uw) } else { vec2(uw, uh) } * scale);
                let key = motion::uid(u.uid);
                let vr = motion::place(key, r);
                let turn = motion::tilt(key, if u.exhausted { std::f32::consts::FRAC_PI_2 } else { 0.0 });
                let pop =
                    if vr == r { self.pops.get(&u.uid).map(|t| ((now - t) / 0.45).min(1.0) as f32) } else { None };
                let sc = pop.map(|t| 0.3 + 0.7 * ease_back(t)).unwrap_or(1.0);
                let (jolt, flash) =
                    super::jolt(self.jolts.get(&u.uid).filter(|&&t| now >= t).map(|t| (now - t) as f32));
                let mine = u.ctrl == you;
                let can =
                    mine && open && !u.exhausted && matches!(self.sel, Sel::None | Sel::Units(_) | Sel::Inspect(..));
                let glow_c = if picked.contains(&u.uid) {
                    Some(Color32::WHITE)
                } else if targets.contains(&u.uid) {
                    Some(WARN)
                } else if can {
                    Some(OK)
                } else {
                    None
                };
                let hov = self.cur_hover == Some(Hit::Unit(u.uid));
                if !self.cine.hides(u.uid, now) {
                    unit_token(
                        p,
                        vr.translate(jolt),
                        u.id,
                        &unit_stats(u),
                        UnitLook {
                            glow: glow_c,
                            selected: sel_units.contains(&u.uid),
                            scale: sc,
                            alpha: 0.0,
                            mine,
                            hover: hov,
                            ring: if multi && !mine { Some(table_ui::seat_col(g, you, u.ctrl)) } else { None },
                            turn: Some(turn),
                            flash,
                        },
                    );
                }
                fr.hits.push((hit, Hit::Unit(u.uid), false));
                fr.rects.insert(u.uid, vr);
                fr.ids.insert(u.uid, u.id);
                x += sw + gap * scale;
            }
        };
        // a base: units in the middle, gear at the right, the legend (sideways: in the control column) at the left
        let base = |fr: &mut Frame, r: Rect, pi: usize, col: Color32, dest: bool, legend: bool| {
            printed_zone(p, r.shrink2(vec2(4.0, 2.0)), col, dest, now);
            let gw = if g.players[pi].gear.is_empty() {
                0.0
            } else {
                g.players[pi].gear.len().div_ceil(2) as f32 * 0.0 + 64.0 * (r.height() / 84.0)
            };
            let lw = if legend { (r.height() - 10.0) / 1.4 + 8.0 } else { 0.0 };
            if legend {
                self.portrait(
                    p,
                    pos2(r.left() + 6.0 + (r.height() - 10.0) / 2.8, r.center().y),
                    r.height() - 10.0,
                    g,
                    pi,
                    fr,
                );
            }
            let ur = Rect::from_min_max(
                pos2(r.left() + 6.0 + lw, r.top() + 2.0),
                pos2(r.right() - 6.0 - gw, r.bottom() - 2.0),
            );
            let mut us: Vec<&Unit> = g.players[pi].base.iter().collect();
            us.sort_by_key(|u| u.uid);
            draw_units(fr, us, ur);
            if gw > 0.0 {
                self.gear_row(
                    p,
                    g,
                    pi,
                    Rect::from_min_max(pos2(r.right() - 4.0 - gw, r.top()), pos2(r.right() - 4.0, r.bottom())),
                    fr,
                    &targets,
                    k * 1.3,
                );
            }
            // the trash: a tab in the corner (tap to look through it; banished cards are next to it)
            let pl = &g.players[pi];
            let tb = Rect::from_min_size(
                pos2(r.left() + 6.0 + lw, r.bottom() - 18.0),
                vec2(if pl.banished.is_empty() { 52.0 } else { 98.0 }, 16.0),
            );
            p.rect_filled(tb, 8.0, alpha(BG0, 0.85));
            outline_rr(p, tb, 8.0, 0.0, Stroke::new(1.0, alpha(GOLD_DK, 0.8)));
            let bt = Btn::Pile(pi as u8, 0);
            p.text(
                pos2(tb.left() + 26.0, tb.center().y),
                Align2::CENTER_CENTER,
                format!("Trash {}", pl.trash.len()),
                bold(9.0),
                if self.cur_hover == Some(Hit::Btn(bt)) { GOLD2 } else { DIM },
            );
            fr.hits.push((Rect::from_min_size(tb.min, vec2(52.0, 16.0)).expand2(vec2(4.0, 7.0)), Hit::Btn(bt), false));
            if !pl.banished.is_empty() {
                let bb = Btn::Pile(pi as u8, 1);
                p.text(
                    pos2(tb.left() + 75.0, tb.center().y),
                    Align2::CENTER_CENTER,
                    format!("Ban {}", pl.banished.len()),
                    bold(9.0),
                    if self.cur_hover == Some(Hit::Btn(bb)) { GOLD2 } else { DIM },
                );
                fr.hits.push((
                    Rect::from_min_size(tb.min + vec2(52.0, 0.0), vec2(46.0, 16.0)).expand2(vec2(4.0, 7.0)),
                    Hit::Btn(bb),
                    false,
                ));
            }
        };
        // ---------------- the arena: the cloth, the battlefields' landscapes behind their zones, light
        cine::arena(p, board, g, now, true);
        // ---------------- the top bar: the drawer, then the opponent(s): portrait, name, what they hold, their score
        grad_rr(p, top, 0.0, 0.0, Color32::from_rgb(34, 36, 42), Color32::from_rgb(14, 16, 20));
        p.line_segment([top.left_bottom(), top.right_bottom()], Stroke::new(1.5, alpha(GOLD, 0.55)));
        let mrad = (top_h * 0.3).clamp(11.0, 17.0);
        // (its tap area runs down past a short sideways bar, never up off the screen)
        let mb = Rect::from_min_max(
            pos2(top.left() + 3.0, top.top()),
            pos2(top.left() + 13.0 + mrad * 2.0, top.bottom().max(top.top() + 40.0)),
        );
        {
            let on = self.cur_hover == Some(Hit::Btn(Btn::PhDrawer)) || self.ph.drawer;
            let c = pos2(mb.center().x, top.center().y + if pressed(mb) { 1.5 } else { 0.0 });
            medallion(p, c, mrad, on);
            let col = if on { GOLD2 } else { TXT };
            let w = mrad * 0.45;
            for dy in [-0.32f32, 0.0, 0.32] {
                p.line_segment([c + vec2(-w, dy * mrad), c + vec2(w, dy * mrad)], Stroke::new(1.8, col));
            }
            let unread = self.mp.as_ref().map_or(0, |m| m.unread);
            if unread > 0 {
                p.circle_filled(c + vec2(mrad * 0.72, -mrad * 0.72), 4.5, OPP);
            }
            fr.hits.push((mb, Hit::Btn(Btn::PhDrawer), false));
        }
        let others: Vec<usize> = (1..g.players.len()).map(|j| (you + j) % g.players.len()).collect();
        let ow = (top.right() - mb.right() - 6.0) / others.len() as f32;
        for (j, &o) in others.iter().enumerate() {
            let r = Rect::from_min_size(pos2(mb.right() + 4.0 + j as f32 * ow, top.top()), vec2(ow - 4.0, top_h));
            let pl = &g.players[o];
            let sc = if multi { table_ui::seat_col(g, you, o) } else { OPP };
            let active = g.active == o && g.phase == Phase::Main;
            if active {
                glow(
                    p,
                    Rect::from_min_size(pos2(r.left() + 8.0, r.bottom() - 2.0), vec2(r.width() - 16.0, 2.0)),
                    1.0,
                    0.0,
                    sc,
                    8.0,
                    0.6,
                );
                p.rect_filled(
                    Rect::from_min_size(pos2(r.left() + 8.0, r.bottom() - 3.0), vec2(r.width() - 16.0, 3.0)),
                    1.5,
                    sc,
                );
            }
            let mut x = r.left() + 4.0;
            if tall && !multi {
                let ph = top_h - 10.0;
                self.portrait(p, pos2(x + ph / 2.8, r.center().y), ph, g, o, fr);
                x += ph / 1.4 + 8.0;
            }
            let name = if multi {
                pl.name.clone()
            } else if self.mp.is_some() {
                self.foe_name()
            } else if self.goldfish.is_some() {
                "Goldfish".into()
            } else {
                "Opponent".into()
            };
            let nm = if g.out.get(o).copied().unwrap_or(false) { format!("{name} · out") } else { name };
            let grad = if tall {
                if multi {
                    14.0
                } else {
                    18.0
                }
            } else {
                12.0
            };
            let gc = pos2(r.right() - grad - 5.0, r.center().y);
            let pulse = self.score_pulse.get(o).map_or(9.0, |t| now - t);
            score_gem(
                p,
                gc,
                grad,
                pl.points,
                g.victory(),
                sc,
                if (0.0..0.8).contains(&pulse) { 1.0 - pulse as f32 / 0.8 } else { 0.0 },
            );
            motion::anchor(motion::spot(motion::SCORE, o), Rect::from_center_size(gc, vec2(grad, grad) * 2.0));
            motion::anchor(
                motion::spot(motion::DECK, o),
                Rect::from_center_size(pos2(r.left() + 30.0, r.center().y), vec2(40.0, 56.0)),
            );
            let room = gc.x - grad - 10.0 - x;
            let ready = pl.runes.iter().filter(|r| !r.exhausted).count();
            let mut stats = vec![
                (Mini::Hand, pl.hand.len().to_string()),
                (Mini::Rune, format!("{ready}/{}", pl.runes.len())),
                (Mini::Deck, pl.deck.len().to_string()),
            ];
            // XP goes second, where it can't be squeezed out
            if rb_engine::ai::uses_xp(g, o, false) {
                stats.insert(1, (Mini::Xp(pl.xp > 0), pl.xp.to_string()));
                fr.tip(
                    Rect::from_min_size(pos2(x, r.center().y), vec2(room, r.height() / 2.0)),
                    super::xp_tip(pl.xp, false),
                );
            }
            if tall {
                text_rot(
                    p,
                    pos2(x, r.center().y - 10.0),
                    Align2::LEFT_CENTER,
                    &clip_text(p, &nm, bold(13.0), room),
                    bold(13.0),
                    sc,
                    0.0,
                );
                hud_stats(p, pos2(x, r.center().y + 10.0), &stats, 1.0, room);
            } else {
                let nw = text_rot(
                    p,
                    pos2(x, r.center().y),
                    Align2::LEFT_CENTER,
                    &clip_text(p, &nm, bold(12.0), room * 0.4),
                    bold(12.0),
                    sc,
                    0.0,
                )
                .width();
                hud_stats(p, pos2(x + nw + 12.0, r.center().y), &stats, 0.92, room - nw - 12.0);
            }
            fr.tip(r, format!("{} · {} points of {} · {} cards in hand", nm, pl.points, g.victory(), pl.hand.len()));
        }
        // ---------------- bases: the opponent's (or, at a table, each other player's units in one row)
        if multi {
            let cw = opp_base.width() / others.len() as f32;
            for (j, &o) in others.iter().enumerate() {
                let r = Rect::from_min_size(
                    pos2(opp_base.left() + j as f32 * cw, opp_base.top()),
                    vec2(cw, opp_base.height()),
                );
                base(fr, r, o, table_ui::seat_col(g, you, o), false, false);
            }
        } else {
            base(fr, opp_base, foe, OPP, false, !tall);
        }
        let base_dest = self.dest_ok(g, Dest::Base);
        base(fr, my_base, you, ME, base_dest, !tall);
        if over == Some(Dest::Base) {
            p.rect_filled(my_base.shrink2(vec2(4.0, 2.0)), 8.0, alpha(OK, 0.16));
        }
        fr.hits.insert(0, (my_base, Hit::Base, false));
        // ---------------- battlefields: stacked when upright (side by side with three), side by side sideways
        let nb = g.bfs.len();
        let stack = tall && nb <= 2;
        let gap = 6.0;
        for (i, b) in g.bfs.iter().enumerate() {
            let r = if stack {
                let h = (bf_area.height() - gap * (nb as f32 - 1.0)) / nb as f32;
                Rect::from_min_size(
                    pos2(bf_area.left(), bf_area.top() + i as f32 * (h + gap)),
                    vec2(bf_area.width(), h),
                )
            } else {
                let w = (bf_area.width() - gap * (nb as f32 - 1.0)) / nb as f32;
                Rect::from_min_size(
                    pos2(bf_area.left() + i as f32 * (w + gap), bf_area.top()),
                    vec2(w, bf_area.height()),
                )
            };
            let sd = g.showdown.as_ref().filter(|s| s.bf == i);
            let dest = self.dest_ok(g, Dest::Bf(i));
            let edge = match b.ctrl {
                Some(c) if c == you => ME,
                Some(c) if multi => table_ui::seat_col(g, you, c),
                Some(_) => OPP,
                None => alpha(GOLD, 0.45),
            };
            if sd.is_some() {
                glow(p, r, 10.0, 0.0, WARN, 14.0, 0.65 + 0.35 * (now as f32 * 4.0).sin());
            }
            if dest {
                glow(p, r, 10.0, 0.0, OK, if over == Some(Dest::Bf(i)) { 22.0 } else { 14.0 }, 0.8);
            }
            // the battlefield card's art is the ground the units stand on
            shadow(p, r, 10.0, 0.0, 1.0);
            grad_rr(p, r, 10.0, 0.0, Color32::from_rgb(34, 36, 42), Color32::from_rgb(14, 16, 20));
            if let Some((t, sz)) = crate::art::get_cid(b.id) {
                tex_rr(
                    p,
                    r,
                    10.0,
                    0.0,
                    t,
                    arena_uv(sz, r.width() / r.height()),
                    Color32::from_rgba_premultiplied(150, 150, 150, 255),
                );
            }
            let band = r.height() * 0.4;
            grad_rr(
                p,
                Rect::from_min_max(r.min, pos2(r.max.x, r.min.y + band)),
                10.0,
                0.0,
                alpha(Color32::BLACK, 0.5),
                alpha(Color32::BLACK, 0.0),
            );
            grad_rr(
                p,
                Rect::from_min_max(pos2(r.min.x, r.max.y - band), r.max),
                10.0,
                0.0,
                alpha(Color32::BLACK, 0.0),
                alpha(Color32::BLACK, 0.5),
            );
            if b.ctrl.is_some() {
                glow(p, r.shrink(2.0), 9.0, 0.0, edge, 5.0, 0.35);
            }
            zone_frame(
                p,
                r,
                10.0,
                if dest {
                    OK
                } else if b.ctrl.is_some() {
                    edge
                } else {
                    alpha(Color32::from_rgb(230, 220, 200), 0.25)
                },
                if b.ctrl.is_some() || dest { 1.8 } else { 1.0 },
                b.ctrl.is_some(),
            );
            // a showdown here: light pours down on it
            if sd.is_some() {
                let pulse = 0.75 + 0.25 * (now as f32 * 3.0).sin();
                crate::vfx::light(
                    p,
                    r.center_top() + vec2(0.0, r.height() * 0.2),
                    vec2(r.width() * 0.32, r.height() * 0.75),
                    WARN,
                    0.14 * pulse,
                );
            }
            if over == Some(Dest::Bf(i)) {
                p.rect_filled(r, 10.0, alpha(OK, 0.16));
            }
            fr.hits.push((r, Hit::Bf(i), false));
            motion::anchor(motion::spot(motion::BF, i), r);
            // the band across the middle: name, who holds it, a hidden card
            let mid_h = if tall { 28.0 } else { 24.0 };
            let mid = Rect::from_center_size(r.center(), vec2(r.width() - 18.0, mid_h));
            p.add(egui::Shape::convex_polygon(
                rr_points(mid, mid_h / 2.0, 0.0),
                alpha(Color32::from_rgb(10, 12, 16), 0.78),
                Stroke::new(1.0, alpha(if b.ctrl.is_some() { edge } else { GOLD }, 0.5)),
            ));
            let bd = def(b.id);
            let mut nx = mid.left() + 5.0;
            if let Some(c) = b.ctrl {
                let tab = if c == you {
                    "YOU".to_string()
                } else if multi {
                    g.players[c].name.chars().take(6).collect::<String>().to_uppercase()
                } else {
                    "OPP".into()
                };
                let tw = p.layout_no_wrap(tab.clone(), bold(9.5), TXT).size().x + 10.0;
                let cr = Rect::from_min_size(pos2(nx, mid.center().y - 9.0), vec2(tw + 4.0, 18.0));
                p.rect_filled(cr, 9.0, if c == you { ME } else { edge });
                p.text(cr.center(), Align2::CENTER_CENTER, tab, bold(9.5), Color32::from_rgb(18, 19, 22));
                nx = cr.right() + 6.0;
            }
            if b.ctrl.is_none() {
                nx += 7.0;
            }
            let fd_w = if b.facedown.is_some() { mid_h * 0.72 + 8.0 } else { 0.0 };
            text_rot(
                p,
                pos2(nx, mid.center().y),
                Align2::LEFT_CENTER,
                &clip_text(p, bd.name, display(13.0), mid.right() - nx - fd_w - 6.0),
                display(13.0),
                GOLD2,
                0.0,
            );
            if let Some(f) = &b.facedown {
                let fr_r = Rect::from_center_size(
                    pos2(mid.right() - fd_w / 2.0 - 2.0, mid.center().y),
                    vec2(mid_h * 0.72, mid_h),
                );
                let mine = f.owner == you;
                let ok = mine && g.play_info(you, &f.card, Some(i)).ok;
                if ok && !replay {
                    glow(p, fr_r, 4.0, 0.0, OK, 8.0, 0.9);
                }
                if mine || reveal {
                    card_face(p, fr_r, f.card.id, CardLook { glow: Some(HIDE), dim: true, ..Default::default() });
                } else {
                    card_back(p, fr_r, 0.0);
                }
                fr.hits.push((fr_r.expand(4.0), Hit::Fd(i), false));
            }
            let top_row = Rect::from_min_max(r.min + vec2(2.0, 2.0), pos2(r.right() - 2.0, mid.top() - 1.0));
            let bot_row = Rect::from_min_max(pos2(r.left() + 2.0, mid.bottom() + 1.0), r.max - vec2(2.0, 2.0));
            draw_units(
                fr,
                b.units.iter().filter(|u| if multi { u.ctrl != you } else { u.ctrl == foe }).collect(),
                top_row,
            );
            draw_units(fr, b.units.iter().filter(|u| u.ctrl == you).collect(), bot_row);
            if multi && !g.bf_open(you, i) && g.winner.is_none() {
                label(p, pos2(r.right() - 8.0, r.top() + 10.0), Align2::RIGHT_CENTER, "Closed", 9.0, DIM);
            }
            if let Some(s) = sd {
                let lab = format!(
                    "{} · {}",
                    if s.combat { "Combat" } else { "Showdown" },
                    if !g.chain.is_empty() {
                        "chain".to_string()
                    } else if s.focus == you {
                        "your focus".into()
                    } else {
                        "their focus".into()
                    }
                );
                let lw = p.layout_no_wrap(lab.clone(), bold(11.0), TXT).size().x + 18.0;
                let lr = Rect::from_center_size(pos2(r.center().x, r.top() + 2.0), vec2(lw, 20.0));
                p.rect_filled(lr, 10.0, WARN);
                p.text(lr.center(), Align2::CENTER_CENTER, lab, bold(11.0), Color32::from_rgb(43, 32, 0));
            }
            // forecast for the selected units
            if !sel_units.is_empty() && dest {
                let us: Vec<&Unit> = sel_units.iter().filter_map(|id| g.unit(*id)).collect();
                let theirs: Vec<&Unit> = b.units.iter().filter(|u| u.ctrl != you).collect();
                let (txt, col) = if !theirs.is_empty() {
                    let f = sim_combat(g, &us, &theirs, i);
                    let (l, c) = if f.att_wins {
                        ("WIN", OK)
                    } else if f.att_surv == 0 && f.def_surv > 0 {
                        ("LOSE", OPP)
                    } else if f.def_dead + f.att_dead > 0 {
                        ("TRADE", WARN)
                    } else {
                        ("BOUNCE", WARN)
                    };
                    (format!("{} vs {} · {l}", f.att_dmg, f.def_dmg), c)
                } else if b.ctrl != Some(you) {
                    (format!("CONQUER{}", if g.team_scored(you, i) { "" } else { " +1" }), OK)
                } else {
                    ("REINFORCE".into(), WARN)
                };
                let fr_r = Rect::from_center_size(
                    pos2(r.center().x, mid.center().y),
                    vec2((r.width() - 20.0).min(170.0), mid_h - 4.0),
                );
                p.rect_filled(fr_r, fr_r.height() / 2.0, alpha(BG0, 0.95));
                outline_rr(p, fr_r, fr_r.height() / 2.0, 0.0, Stroke::new(1.2, col));
                p.text(fr_r.center(), Align2::CENTER_CENTER, txt, bold(12.0), col);
            }
        }
        // ---------------- you: legend, points, runes, the main button (upright: a bar over the hand)
        let (lab, look, txtc, enabled, pulse) = self.main_btn(g, now);
        let my_pulse = self.score_pulse.get(you).map_or(0.0, |t| {
            let d = now - t;
            if (0.0..0.8).contains(&d) {
                1.0 - d as f32 / 0.8
            } else {
                0.0
            }
        });
        if tall {
            grad_rr(p, bar, 0.0, 0.0, Color32::from_rgb(34, 36, 42), Color32::from_rgb(14, 16, 20));
            p.line_segment([bar.left_top(), bar.right_top()], Stroke::new(1.5, alpha(GOLD, 0.55)));
            p.line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0, alpha(GOLD_DK, 0.6)));
            let ph = bar_h - 10.0;
            self.portrait(p, pos2(bar.left() + 6.0 + ph / 2.8, bar.center().y), ph, g, you, fr);
            let pl = &g.players[you];
            let grad = 18.0;
            let gc = pos2(bar.left() + 16.0 + ph / 1.4 + grad, bar.center().y);
            score_gem(p, gc, grad, pl.points, g.victory(), ME, my_pulse);
            motion::anchor(motion::spot(motion::SCORE, you), Rect::from_center_size(gc, vec2(grad, grad) * 2.0));
            motion::anchor(
                motion::spot(motion::DECK, you),
                Rect::from_center_size(pos2(bar.left() + 6.0 + ph / 2.8, bar.center().y), vec2(ph / 1.4, ph)),
            );
            let x = gc.x + grad + 12.0;
            let mbr = Rect::from_min_max(
                pos2(bar.right() - 122.0, bar.top() + 7.0),
                pos2(bar.right() - 6.0, bar.bottom() - 7.0),
            );
            super::rune_row(
                p,
                Rect::from_min_max(pos2(x - 4.0, bar.top() + 5.0), pos2(mbr.left() - 6.0, bar.center().y + 1.0)),
                &pl.runes,
                1.0,
                false,
            );
            let ready = pl.runes.iter().filter(|r| !r.exhausted).count();
            // the second line: what you're waiting on (responding, the opponent thinking), else your counts
            let h = if replay || !matches!(self.sel, Sel::None) { String::new() } else { self.hint(g) };
            if !h.is_empty() && !g.is_open_main(you) {
                text_rot(
                    p,
                    pos2(x, bar.center().y + 12.0),
                    Align2::LEFT_CENTER,
                    &clip_text(p, &h, bold(12.0), mbr.left() - x - 6.0),
                    bold(12.0),
                    if g.has_priority(you) { WARN } else { DIM },
                    0.0,
                );
            } else {
                let mut st = vec![
                    (Mini::Rune, format!("{ready}/{}", pl.runes.len())),
                    (Mini::Deck, pl.deck.len().to_string()),
                    (Mini::Trash, pl.trash.len().to_string()),
                ];
                if rb_engine::ai::uses_xp(g, you, true) {
                    st.insert(0, (Mini::Xp(pl.xp > 0), pl.xp.to_string()));
                    fr.tip(
                        Rect::from_min_size(pos2(x, bar.center().y), vec2(mbr.left() - x, bar.height() / 2.0)),
                        super::xp_tip(pl.xp, true),
                    );
                }
                hud_stats(p, pos2(x, bar.center().y + 12.0), &st, 0.9, mbr.left() - x - 6.0);
            }
            if !replay {
                button_look(p, mbr, &lab, look, txtc, self.cur_hover == Some(Hit::Btn(Btn::Main)), enabled, pulse);
                if enabled {
                    fr.hits.push((mbr, Hit::Btn(Btn::Main), false));
                }
            }
        } else {
            // the control column: your score and runes, what's going on, the main button
            grad_rr(p, ctl, 0.0, 0.0, Color32::from_rgb(34, 36, 42), Color32::from_rgb(14, 16, 20));
            p.line_segment([ctl.left_top(), ctl.left_bottom()], Stroke::new(1.5, alpha(GOLD, 0.5)));
            let pl = &g.players[you];
            let gc = pos2(ctl.left() + 28.0, ctl.top() + 27.0);
            score_gem(p, gc, 17.0, pl.points, g.victory(), ME, my_pulse);
            motion::anchor(motion::spot(motion::SCORE, you), Rect::from_center_size(gc, vec2(34.0, 34.0)));
            motion::anchor(
                motion::spot(motion::DECK, you),
                Rect::from_center_size(pos2(ctl.center().x, ctl.bottom() - 30.0), vec2(40.0, 56.0)),
            );
            label(p, pos2(gc.x + 26.0, ctl.top() + 17.0), Align2::LEFT_CENTER, "You", 10.0, ME);
            let ready = pl.runes.iter().filter(|r| !r.exhausted).count();
            let mut st = vec![(Mini::Deck, pl.deck.len().to_string())];
            if rb_engine::ai::uses_xp(g, you, true) {
                st.insert(0, (Mini::Xp(pl.xp > 0), pl.xp.to_string()));
            }
            hud_stats(p, pos2(gc.x + 26.0, ctl.top() + 37.0), &st, 0.85, ctl.right() - gc.x - 30.0);
            super::rune_row(
                p,
                Rect::from_min_max(pos2(ctl.left() + 6.0, ctl.top() + 50.0), pos2(ctl.right() - 6.0, ctl.top() + 70.0)),
                &pl.runes,
                1.0,
                false,
            );
            let _ = ready;
            if !replay {
                let mbr = Rect::from_min_max(
                    pos2(ctl.left() + 8.0, ctl.bottom() - 54.0),
                    pos2(ctl.right() - 8.0, ctl.bottom() - 8.0),
                );
                button_look(p, mbr, &lab, look, txtc, self.cur_hover == Some(Hit::Btn(Btn::Main)), enabled, pulse);
                if enabled {
                    fr.hits.push((mbr, Hit::Btn(Btn::Main), false));
                }
            }
        }
        // ---------------- the hand
        // (sideways, the cards are bigger and peek up from the bottom edge, as in a card game held
        // sideways; the one you touch rises all the way)
        let hand_r = if tall {
            hand.shrink2(vec2(4.0, 0.0))
        } else {
            Rect::from_min_max(hand.min + vec2(4.0, 0.0), hand.max + vec2(-4.0, 34.0))
        };
        self.draw_hand(p, hand_r, g, now, fr, if tall { 0.76 } else { 0.56 });
        // ---------------- the selection's tray (or what's going on)
        // (while a card is being dragged, the words by the finger say what letting go does)
        if !replay && !matches!(self.drag, Some(Hit::Hand(_))) {
            let tray = self.sel_tray(g);
            match tray {
                Some(t) if tall => {
                    // over the bar: the message, then the buttons in a row (two rows when there are many)
                    let n = t.btns.len();
                    let rows = if n > 3 { 2 } else { 1 };
                    let h = 26.0 + rows as f32 * 44.0;
                    let tr = Rect::from_min_max(
                        pos2(board.left() + 4.0, bar.bottom() - h),
                        pos2(board.right() - 4.0, bar.bottom()),
                    );
                    panel(p, tr, 8.0, alpha(t.col, 0.7));
                    text_rot(
                        p,
                        pos2(tr.left() + 10.0, tr.top() + 14.0),
                        Align2::LEFT_CENTER,
                        &clip_text(p, &t.msg, bold(12.5), tr.width() - 20.0),
                        bold(12.5),
                        t.col,
                        0.0,
                    );
                    let per = n.div_ceil(rows);
                    for (j, (lab, b, look, en)) in t.btns.iter().enumerate() {
                        let (row, c) = (j / per, j % per);
                        let in_row = if row + 1 == rows { n - row * per } else { per };
                        let w = (tr.width() - 16.0 - 6.0 * (in_row as f32 - 1.0)) / in_row as f32;
                        let r = Rect::from_min_size(
                            pos2(tr.left() + 8.0 + c as f32 * (w + 6.0), tr.top() + 26.0 + row as f32 * 44.0),
                            vec2(w, 38.0),
                        );
                        button_look(
                            p,
                            r,
                            lab,
                            *look,
                            if *look == accent() { ON_ACCENT } else { TXT },
                            self.cur_hover == Some(Hit::Btn(*b)),
                            *en,
                            0.0,
                        );
                        if *en {
                            fr.hits.push((r, Hit::Btn(*b), false));
                        }
                    }
                }
                Some(t) => {
                    let mut y = ctl.top() + 74.0;
                    y += text_wrap(
                        p,
                        pos2(ctl.left() + 8.0, y),
                        ctl.width() - 16.0,
                        &t.msg,
                        bold(11.5),
                        t.col,
                        0.0,
                        ctl.center(),
                    ) + 6.0;
                    let room = ctl.bottom() - 60.0;
                    let bh = ((room - y) / t.btns.len().max(1) as f32 - 4.0).clamp(26.0, 36.0);
                    for (lab, b, look, en) in t.btns.iter() {
                        if y + bh > room {
                            break;
                        }
                        let r = Rect::from_min_size(pos2(ctl.left() + 8.0, y), vec2(ctl.width() - 16.0, bh));
                        button_look(
                            p,
                            r,
                            lab,
                            *look,
                            if *look == accent() { ON_ACCENT } else { TXT },
                            self.cur_hover == Some(Hit::Btn(*b)),
                            *en,
                            0.0,
                        );
                        if *en {
                            fr.hits.push((r, Hit::Btn(*b), false));
                        }
                        y += bh + 4.0;
                    }
                }
                None => {
                    let h = self.hint(g);
                    if !h.is_empty() {
                        // (upright, the bar under the board says it)
                        if tall {
                        } else {
                            text_wrap(
                                p,
                                pos2(ctl.left() + 8.0, ctl.top() + 74.0),
                                ctl.width() - 16.0,
                                &h,
                                bold(11.5),
                                DIM,
                                0.0,
                                ctl.center(),
                            );
                        }
                    }
                }
            }
        }
        // ---------------- the chain, over the battlefields
        if !g.chain.is_empty() {
            let n = g.chain.len().min(4);
            let w = (bf_area.width() - 40.0).min(320.0);
            let r = Rect::from_min_size(
                pos2(bf_area.center().x - w / 2.0, bf_area.top() + 4.0),
                vec2(w, 20.0 + n as f32 * 24.0),
            );
            panel(p, r, 10.0, GOLD);
            label(p, pos2(r.left() + 12.0, r.top() + 10.0), Align2::LEFT_CENTER, "Chain", 9.5, GOLD2);
            for (row, (j, it)) in g.chain.iter().enumerate().rev().take(n).enumerate() {
                let rr =
                    Rect::from_min_size(pos2(r.left() + 6.0, r.top() + 18.0 + row as f32 * 24.0), vec2(w - 12.0, 22.0));
                p.rect_filled(
                    Rect::from_min_size(rr.min + vec2(1.0, 3.0), vec2(3.0, rr.height() - 6.0)),
                    1.5,
                    if it.pi == you { ME } else { OPP },
                );
                let tn = if it.targets.is_empty() {
                    String::new()
                } else {
                    format!(" → {}", it.targets.iter().map(|t| g.name_of(*t)).collect::<Vec<_>>().join(", "))
                };
                text_rot(
                    p,
                    pos2(rr.left() + 9.0, rr.center().y),
                    Align2::LEFT_CENTER,
                    &clip_text(p, &format!("{}{tn}", it.name), bold(12.0), rr.width() - 14.0),
                    bold(12.0),
                    if row == 0 { TXT } else { DIM },
                    0.0,
                );
                fr.hits.push((rr, Hit::Chain(j), false));
            }
        }
        // ---------------- the latest event, briefly, over the battlefields
        if let Some(t) = self.toasts.last().filter(|t| now - t.t0 < 4.0 && g.chain.is_empty()) {
            let age = (now - t.t0) as f32;
            let a = if age < 0.2 {
                age / 0.2
            } else if age > 3.3 {
                ((4.0 - age) / 0.7).max(0.0)
            } else {
                1.0
            };
            let w = (bf_area.width() - 30.0).min(360.0);
            let gal = p.layout(t.text.clone(), body(12.5), alpha(TXT, a), w - 30.0);
            let r = Rect::from_center_size(pos2(bf_area.center().x, bf_area.center().y), gal.size() + vec2(24.0, 14.0));
            p.rect_filled(r, 12.0, alpha(BG0, 0.92 * a));
            outline_rr(p, r, 12.0, 0.0, Stroke::new(1.0, alpha(GOLD_DK, a)));
            p.rect_filled(
                Rect::from_min_size(r.min + vec2(4.0, 7.0), vec2(3.0, r.height() - 14.0)),
                1.5,
                alpha(t.color, a),
            );
            p.galley(r.min + vec2(14.0, 7.0), gal, alpha(TXT, a));
            if let Some(c) = t.card {
                fr.hits.push((r, Hit::Peek(c), false));
            }
        }
        // ---------------- motion: effects, deaths, damage, a spell's card, an entrance, the opponent's play, the turn
        self.draw_cine(p, board, bf_area, g, now, fr);
        if !replay && !self.puzzle_locked() && self.drag.is_none() {
            self.ability_bubbles(p, board, g, fr);
        }
        self.draw_drag(ctx, p, board, g, now, fr);
        // ---------------- a replay: its controls
        if replay {
            self.draw_step_badge(p, fr);
            self.draw_replay_bar(p, full, board, ctl, g, now, fr);
        }
        // ---------------- modal layers
        if replay {
        } else if self.puzzle_locked() {
        } else if g.winner.is_some() {
            if self.puzzle.is_none() {
                self.draw_game_over(p, full, g, now, fr);
            }
        } else if g.phase == Phase::Mulligan && !g.mull[you] {
            self.draw_mulligan(p, full, g, now, fr);
        } else if let Some(req) = g.pending_req().filter(|r| r.player() == you && !self.cine.holds_prompt(now)) {
            self.draw_prompt(p, full, g, req, now, fr);
        }
        if self.puzzle.is_some() && !replay && !self.ph.drawer && self.overlay.is_none() {
            self.draw_puzzle_layer(p, full, pz_area, g, fr);
        }
        if self.ph.drawer {
            fr.cover();
            self.draw_drawer(p, full, g, fr);
        } else if let Some(o) = self.overlay {
            fr.cover();
            self.draw_overlay(p, full, g, o, fr);
        }
        self.hold_reader(ctx, p, full, g);
    }

    /// How tall the replay's strip is upright: its controls, and the momentum graph when there is one.
    fn replay_bar_h(&self) -> f32 {
        if self.viewer_has_momentum() {
            214.0
        } else {
            98.0
        }
    }

    /// A replay's controls: upright a strip along the bottom, sideways the control column.
    fn draw_replay_bar(&self, p: &Painter, full: Rect, board: Rect, ctl: Rect, g: &Game, _now: f64, fr: &mut Frame) {
        let (you, _) = self.seats();
        let Some(v) = &self.viewer else { return };
        let (sp, stxt) = v.describe().unwrap_or((you, "The opening hands. Step forward to watch the game.".into()));
        let col = if v.at == 0 {
            GOLD_DK
        } else if sp == you {
            ME
        } else {
            OPP
        };
        let btns: [(&str, Btn, bool, bool); 6] = [
            ("« Turn", Btn::RTurn(-1), v.at > 0, false),
            ("‹ Back", Btn::RStep(-1), v.at > 0, false),
            (if v.playing.is_some() { "Pause" } else { "Play" }, Btn::RPlay, true, v.playing.is_some()),
            ("Next ›", Btn::RStep(1), v.at < v.last(), false),
            ("Turn »", Btn::RTurn(1), v.at < v.last(), false),
            ("Their Hand", Btn::RReveal, true, v.reveal),
        ];
        let btn = |fr: &mut Frame, r: Rect, lab: &str, b: Btn, en: bool, on: bool| {
            button_look(
                p,
                r,
                lab,
                if on { selected() } else { slate() },
                if en { TXT } else { DIM },
                self.cur_hover == Some(Hit::Btn(b)),
                en,
                0.0,
            );
            if en {
                fr.hits.push((r, Hit::Btn(b), false));
            }
        };
        if self.form == Form::Tall {
            let r = Rect::from_min_max(
                pos2(board.left(), full.bottom() - self.replay_bar_h()),
                pos2(board.right(), full.bottom()),
            );
            grad_rr(p, r, 0.0, 0.0, Color32::from_rgb(34, 36, 42), Color32::from_rgb(14, 16, 20));
            p.line_segment([r.left_top(), r.right_top()], Stroke::new(1.5, alpha(GOLD, 0.55)));
            p.rect_filled(Rect::from_min_size(r.min + vec2(8.0, 8.0), vec2(3.0, 34.0)), 1.5, col);
            let gal = p.layout(clean(&stxt), body(12.0), TXT, r.width() - 80.0);
            p.galley(pos2(r.left() + 18.0, r.top() + 8.0), gal, TXT);
            text_rot(
                p,
                pos2(r.right() - 10.0, r.top() + 14.0),
                Align2::RIGHT_CENTER,
                &format!("{} / {}", v.at, v.last()),
                figure(12.0),
                DIM,
                0.0,
            );
            if self.viewer_has_momentum() {
                let gr = Rect::from_min_size(pos2(r.left() + 8.0, r.top() + 48.0), vec2(r.width() - 16.0, 44.0));
                // the step's grade, what was better, and on to your next key move
                let vy = gr.bottom() + 5.0;
                self.draw_verdict(p, pos2(r.left() + 10.0, vy + 5.0), r.width() - 140.0, 14.0, fr);
                self.draw_next_key(p, Rect::from_min_size(pos2(r.right() - 118.0, vy), vec2(110.0, 32.0)), fr);
                if let Some(t) = self.step_verdict().and_then(|j| self.step_better(&j)) {
                    let f = body(12.0);
                    let t = clip_text(p, &clean(&t), f.clone(), r.width() - 20.0);
                    text_rot(p, pos2(r.left() + 10.0, vy + 45.0), Align2::LEFT_CENTER, &t, f, TXT, 0.0);
                }
                if let Some(v) = self.draw_replay_momentum(p, gr, fr) {
                    let c = if v >= 0.5 { ME } else { OPP };
                    let t = format!("{:.0}%", v * 100.0);
                    text_rot(p, pos2(r.right() - 10.0, r.top() + 32.0), Align2::RIGHT_CENTER, &t, bold(13.0), c, 0.0);
                }
            }
            let w = (r.width() - 16.0 - 5.0 * 4.0) / 6.0;
            for (j, (lab, b, en, on)) in btns.iter().enumerate() {
                btn(
                    fr,
                    Rect::from_min_size(pos2(r.left() + 8.0 + j as f32 * (w + 4.0), r.bottom() - 46.0), vec2(w, 38.0)),
                    lab,
                    *b,
                    *en,
                    *on,
                );
            }
        } else {
            let x = ctl.left() + 8.0;
            let w = ctl.width() - 16.0;
            let mut y = ctl.top() + 74.0;
            text_rot(
                p,
                pos2(x, y),
                Align2::LEFT_CENTER,
                &format!("Move {} / {}", v.at, v.last()),
                bold(11.0),
                col,
                0.0,
            );
            y += 10.0;
            if self.viewer_has_momentum() {
                y += self.draw_verdict(p, pos2(x, y), w, 11.0, fr) + 3.0;
            }
            let stxt = match self.step_verdict().and_then(|j| self.step_better(&j)) {
                Some(b) => format!("{stxt}\n{b}"),
                None => stxt,
            };
            let gal = p.layout(clean(&stxt), body(10.5), TXT, w);
            let gh = gal.size().y.min(ctl.bottom() - 3.0 * 36.0 - 16.0 - y);
            p.with_clip_rect(Rect::from_min_size(pos2(x, y), vec2(w, gh.max(0.0)))).galley(pos2(x, y), gal, TXT);
            let bw = (w - 4.0) / 2.0;
            for (j, (lab, b, en, on)) in btns.iter().enumerate() {
                let (row, c) = (j / 2, j % 2);
                btn(
                    fr,
                    Rect::from_min_size(
                        pos2(x + c as f32 * (bw + 4.0), ctl.bottom() - 3.0 * 36.0 - 6.0 + row as f32 * 36.0),
                        vec2(bw, 32.0),
                    ),
                    lab,
                    *b,
                    *en,
                    *on,
                );
            }
        }
        let _ = g;
    }

    /// The drawer (☰): the game log, rules, chat with a friend, sound, and ways out.
    fn draw_drawer(&self, p: &Painter, full: Rect, g: &Game, fr: &mut Frame) {
        p.rect_filled(full, 0.0, alpha(Color32::BLACK, 0.6));
        fr.hits.push((full, Hit::Btn(Btn::PhDrawer), true));
        let (you, _) = self.seats();
        let replay = self.screen == Screen::Replay;
        let unread = self.mp.as_ref().map_or(0, |m| m.unread);
        let armed = self.mp.as_ref().is_some_and(|m| m.leave_armed);
        let t_armed = self.table.as_ref().is_some_and(|t| t.concede_armed);
        let out = g.out.get(you).copied().unwrap_or(false) || g.winner.is_some();
        let mut items: Vec<(String, Btn)> = vec![("Game Log".into(), Btn::Log)];
        if self.puzzle.is_some() && !replay {
            if self.puzzle_reveal() {
                items.push(("Their Hand".into(), Btn::PzHand));
            }
            items.push(("Rules".into(), Btn::Help));
            items.push(("Restart".into(), Btn::PzRestart));
            items.push(("Show Solution".into(), Btn::PzShow));
            items.push(("Back to Puzzles".into(), Btn::PzBack));
        } else if replay {
            if self.viewer_has_momentum() {
                items.push(("Recap".into(), Btn::Recap));
            }
            if self.replay_from_game {
                items.push(("Back to the Game".into(), Btn::RBack));
            } else {
                items.push(("Back to Replays".into(), Btn::RBack));
                items.push(("Main Menu".into(), Btn::Menu));
            }
        } else if self.table_game() {
            items.push(("Rules".into(), Btn::Help));
            if !out {
                items.push((if t_armed { "Concede? Tap Again" } else { "Concede" }.into(), Btn::Concede));
            }
            items.push(("Main Menu".into(), Btn::Menu));
        } else if self.mp.is_some() {
            items.push((if unread > 0 { format!("Chat ({unread})") } else { "Chat".into() }, Btn::Chat));
            items.push(("Rules".into(), Btn::Help));
            items.push((if armed { "Concede? Tap Again" } else { "Concede" }.into(), Btn::Concede));
        } else {
            items.push(("Rules".into(), Btn::Help));
            items.push(("Main Menu".into(), Btn::Menu));
        }
        let w = (full.width() - 32.0).min(320.0);
        let h = 70.0 + items.len() as f32 * 50.0 + 56.0;
        let r = Rect::from_min_size(full.min + vec2(8.0, 8.0), vec2(w, h.min(full.height() - 16.0)));
        panel(p, r, 10.0, GOLD_DK);
        text_rot(p, pos2(r.left() + 18.0, r.top() + 26.0), Align2::LEFT_CENTER, "Game", display(19.0), GOLD2, 0.0);
        let turn = if self.puzzle.is_some() {
            "Puzzle".to_string()
        } else if g.active == you {
            format!("Your turn {}", g.players[you].turns)
        } else {
            format!("{}'s turn", if g.players.len() > 2 { g.players[g.active].name.clone() } else { self.foe_name() })
        };
        text_rot(p, pos2(r.right() - 16.0, r.top() + 26.0), Align2::RIGHT_CENTER, &turn, body(12.0), DIM, 0.0);
        let mut y = r.top() + 52.0;
        for (lab, b) in &items {
            let br = Rect::from_min_size(pos2(r.left() + 12.0, y), vec2(w - 24.0, 42.0));
            let red_it = matches!(b, Btn::Concede) && (armed || t_armed);
            button_look(
                p,
                br,
                lab,
                if red_it { red() } else { slate() },
                TXT,
                self.cur_hover == Some(Hit::Btn(*b)),
                true,
                0.0,
            );
            fr.hits.push((br, Hit::Btn(*b), true));
            y += 50.0;
        }
        label(p, pos2(r.left() + 18.0, y + 18.0), Align2::LEFT_CENTER, "Sound", 10.0, DIM);
        let n0 = fr.hits.len();
        self.sound_widget(p, pos2(r.right() - 16.0, y + 5.0), true, fr);
        for h in &mut fr.hits[n0..] {
            h.2 = true;
        }
    }

    /// Press and hold a card (on the board, in your hand, in a prompt) to read it, large, on the
    /// other half of the screen from your finger.
    pub(super) fn hold_reader(&self, ctx: &egui::Context, p: &Painter, full: Rect, g: &Game) {
        if !phone::touch() || self.drag.is_some() {
            return;
        }
        // in a game a finger reads as touch.rs decides: at once on your hand, after a still moment
        // elsewhere, and on whatever it slides to after that
        let held = if self.screen == Screen::Game {
            let now = ctx.input(|i| i.time);
            self.grip.is_some_and(|gr| gr.reading(now))
        } else {
            ctx.input(|i| {
                i.pointer.primary_down()
                    && i.pointer.time_since_last_movement() > 0.4
                    && i.pointer.press_start_time().is_some_and(|t| i.time - t > 0.4)
            })
        };
        if !held {
            return;
        }
        let Some(at) = self.fake_at.or_else(|| ctx.input(|i| i.pointer.latest_pos())) else { return };
        let reveal = self.screen == Screen::Replay && self.viewer.as_ref().is_some_and(|v| v.reveal);
        let Some(h) = self.cur_hover else { return };
        let Some(id) = self.hit_card(g, h, reveal) else { return };
        let live = match h {
            Hit::Unit(u) | Hit::Gear(u) | Hit::Pick(u) => live_of(g, u),
            _ => None,
        };
        self.reader_overlay(p, full, at, id, live.as_ref());
    }
    /// What's being dragged, under the finger: a card (big, lifted clear of the finger, with a line
    /// saying what letting go does), or an arrow to where units or a targeted card would go.
    fn draw_drag(&self, ctx: &egui::Context, p: &Painter, board: Rect, g: &Game, now: f64, fr: &Frame) {
        let you = self.seats().0;
        let Some(pt) = self.pointer_at(ctx) else { return };
        let aiming = matches!(self.sel, Sel::Card { mode: Mode::Tg | Mode::Sac, .. });
        let card_up = matches!(self.drag, Some(Hit::Hand(_))) && !aiming;
        if let Some(src) = self.arrow_source(fr) {
            if (self.drag.is_some() && !card_up)
                || (!phone::touch() && !matches!(self.sel, Sel::Card { mode: Mode::Ready, .. }))
            {
                arrow_curve(p, src, pt, if matches!(self.sel, Sel::Units(_)) { ME } else { WARN }, now);
            }
        }
        let over = phone::pick(pt, &self.last_hits);
        let dest = self.drop_dest(g, pt, &self.last_hits);
        let hint = self.fling_hint(g, over, dest);
        // the card rides above the finger, so the finger doesn't hide it
        let mut top = pt.y - 26.0;
        if let (Some(Hit::Hand(uid)), true) = (self.drag, card_up) {
            if let Some(c) = g.card_in_hand(you, uid) {
                let ok = hint.as_ref().is_some_and(|h| h.1 == OK);
                let sz = vec2(96.0, 134.0);
                let mut r = Rect::from_center_size(pt - vec2(0.0, sz.y / 2.0 + 30.0), sz);
                r = r.translate(vec2(0.0, (board.top() + 34.0 - r.top()).max(0.0)));
                let r = motion::place(motion::uid(uid), r);
                shadow(p, r, 8.0, 0.0, 1.0);
                card_face(
                    p,
                    r,
                    c.id,
                    CardLook {
                        glow: Some(if ok { OK } else { WARN }),
                        angle: ((pt.x - board.center().x) / board.width()) * 0.12,
                        ..Default::default()
                    },
                );
                top = r.top();
            }
        }
        if let Some((txt, col)) = hint {
            let f = bold(12.5);
            let w = p.layout_no_wrap(txt.clone(), f.clone(), TXT).size().x + 24.0;
            let w = w.min(board.width() - 12.0);
            // over the card, or under the finger when the card is up against the top
            let y = if top - 18.0 < board.top() + 64.0 { pt.y + 46.0 } else { top - 18.0 };
            let c = pos2(pt.x.clamp(board.left() + 6.0 + w / 2.0, board.right() - 6.0 - w / 2.0), y);
            let r = Rect::from_center_size(c, vec2(w, 26.0));
            p.rect_filled(r, 13.0, alpha(BG0, 0.94));
            outline_rr(p, r, 13.0, 0.0, Stroke::new(1.2, col));
            text_rot(p, r.center(), Align2::CENTER_CENTER, &clip_text(p, &txt, f.clone(), w - 16.0), f, col, 0.0);
        }
    }

    /// The selected unit's, gear's or legend's abilities, as buttons beside it (over it when there's
    /// room, else under it). One you can't use now says why when tapped.
    fn ability_bubbles(&self, p: &Painter, board: Rect, g: &Game, fr: &mut Frame) {
        let you = self.seats().0;
        let src = match &self.sel {
            Sel::Units(us) if us.len() == 1 => us[0],
            Sel::Inspect(_, Some(uid)) if g.obj(*uid).is_some_and(|o| o.1 == you) => *uid,
            _ => return,
        };
        let es = g.abilities_of(src);
        if es.is_empty() {
            return;
        }
        let legend = (0..g.players.len()).find(|pi| g.players[*pi].legend.uid == src);
        let Some(at) = fr.hits.iter().rev().find(|h| match h.1 {
            Hit::Unit(u) | Hit::Gear(u) => u == src,
            Hit::Legend(pi) => Some(pi) == legend,
            _ => false,
        }) else {
            return;
        };
        let at = at.0;
        let f = bold(13.0);
        let labels: Vec<String> = es.iter().map(super::ab_label).collect();
        let w = labels
            .iter()
            .map(|l| p.layout_no_wrap(l.clone(), f.clone(), TXT).size().x + 30.0)
            .fold(120.0f32, f32::max)
            .min(board.width() - 12.0);
        let (h, gap) = (40.0, 6.0);
        let stack = es.len() as f32 * (h + gap) - gap;
        let above = at.top() - 8.0 - stack >= board.top() + 4.0;
        let y0 = if above { at.top() - 8.0 - stack } else { at.bottom() + 8.0 };
        let x = at.center().x.clamp(board.left() + 6.0 + w / 2.0, board.right() - 6.0 - w / 2.0);
        for (j, (e, lab)) in es.iter().zip(labels).enumerate() {
            let ok = g.ability_info(you, e).is_ok();
            let r = Rect::from_center_size(pos2(x, y0 + j as f32 * (h + gap) + h / 2.0), vec2(w, h));
            let b = Btn::Ab(fr.abil.len());
            fr.abil.push(e.clone());
            shadow(p, r, 10.0, 0.0, 1.0);
            button_look(
                p,
                r,
                &clip_text(p, &lab, f.clone(), w - 16.0),
                if ok { accent() } else { slate() },
                if ok { ON_ACCENT } else { DIM },
                self.cur_hover == Some(Hit::Btn(b)),
                true,
                0.0,
            );
            fr.hits.push((r, Hit::Btn(b), false));
        }
    }

    /// A card's reader beside (not under) the finger at `at`.
    pub(super) fn reader_overlay(&self, p: &Painter, full: Rect, at: Pos2, id: Cid, live: Option<&Live>) {
        let tall = full.height() >= full.width();
        let w = if tall { (full.width() - 40.0).min(300.0) } else { (full.width() * 0.36).min(270.0) };
        let mut r = if tall {
            let top = at.y > full.center().y;
            Rect::from_min_size(
                pos2(full.center().x - w / 2.0, if top { full.top() + 10.0 } else { full.center().y + 10.0 }),
                vec2(w, full.height() / 2.0 - 20.0),
            )
        } else {
            let left = at.x > full.center().x;
            Rect::from_min_size(
                pos2(if left { full.left() + 10.0 } else { full.right() - w - 10.0 }, full.top() + 8.0),
                vec2(w, full.height() - 16.0),
            )
        };
        r = r.intersect(full);
        let bg = r.expand(6.0);
        p.rect_filled(bg, 8.0, alpha(BG0, 0.96));
        p.rect_stroke(bg, 8.0, Stroke::new(1.0, GOLD_DK), egui::StrokeKind::Inside);
        let cp = p.with_clip_rect(bg);
        card_reader(&cp, r, id, live);
    }
}

impl App {
    /// The log, the piles and the rules on a phone: a sheet over the board with Close at the top,
    /// no preview column (hold a card to read it).
    pub(super) fn draw_overlay_phone(&self, p: &Painter, full: Rect, g: &Game, o: Btn, fr: &mut Frame) {
        let (you, foe) = self.seats();
        p.rect_filled(full, 0.0, alpha(Color32::BLACK, 0.7));
        fr.hits.push((Rect::NOTHING, Hit::Btn(Btn::Cancel), true));
        let r = full.shrink2(vec2(6.0, 6.0));
        panel(p, r, 12.0, GOLD_DK);
        let title_s = match o {
            Btn::Log => "Game Log".to_string(),
            Btn::Pile(pi, k) => format!(
                "{} {}",
                if pi as usize == you { "Your" } else { "Opponent's" },
                if k == 0 { "Trash" } else { "Banished" }
            ),
            _ => "How This Sim Plays".to_string(),
        };
        text_rot(p, r.min + vec2(16.0, 26.0), Align2::LEFT_CENTER, &title_s, display(20.0), GOLD2, 0.0);
        self.modal_btn(
            p,
            Rect::from_min_size(pos2(r.right() - 96.0, r.top() + 8.0), vec2(86.0, 36.0)),
            "Close",
            Btn::CloseOverlay,
            slate(),
            true,
            fr,
        );
        let top = r.top() + 54.0;
        match o {
            Btn::Log => {
                let clip = Rect::from_min_max(pos2(r.left() + 12.0, top), pos2(r.right() - 12.0, r.bottom() - 30.0));
                self.log_rows(p, clip, &g.log, self.log_scroll, None, 13.5, 40.0, fr, true);
                text_rot(
                    p,
                    pos2(r.center().x, r.bottom() - 15.0),
                    Align2::CENTER_CENTER,
                    "Drag to scroll · hold a card to read it",
                    body(11.5),
                    DIM,
                    0.0,
                );
            }
            Btn::Pile(pi, kind) => {
                let (pi, kind) = (pi as usize, kind);
                let zone = |q: usize, k: u8| if k == 0 { &g.players[q].trash } else { &g.players[q].banished };
                let tw = (r.width() - 24.0 - 6.0) / 2.0;
                for (j, (q, k)) in [(you, 0u8), (you, 1), (foe, 0), (foe, 1)].into_iter().enumerate() {
                    let b = Btn::Pile(q as u8, k);
                    let tr = Rect::from_min_size(
                        pos2(r.left() + 12.0 + (j % 2) as f32 * (tw + 6.0), top + (j / 2) as f32 * 40.0),
                        vec2(tw, 34.0),
                    );
                    let lab = format!(
                        "{} {} ({})",
                        if q == you { "Your" } else { "Opp." },
                        if k == 0 { "Trash" } else { "Banished" },
                        zone(q, k).len()
                    );
                    button_look(
                        p,
                        tr,
                        &lab,
                        if q == pi && k == kind { selected() } else { slate() },
                        if q == you { mix(ME, TXT, 0.5) } else { mix(OPP, TXT, 0.5) },
                        self.cur_hover == Some(Hit::Btn(b)),
                        true,
                        0.0,
                    );
                    fr.hits.push((tr, Hit::Btn(b), true));
                }
                let grid =
                    Rect::from_min_max(pos2(r.left() + 12.0, top + 88.0), pos2(r.right() - 12.0, r.bottom() - 12.0));
                let cards = zone(pi, kind);
                if cards.is_empty() {
                    text_rot(p, grid.center(), Align2::CENTER_CENTER, "Nothing here yet.", body(15.0), DIM, 0.0);
                    return;
                }
                let cols = if full.width() > full.height() { 6 } else { 3 };
                let gap = 8.0;
                let cw = (grid.width() - gap * (cols as f32 - 1.0)) / cols as f32;
                let ch = cw * 1.4;
                let rows = cards.len().div_ceil(cols);
                let max_off = (rows as f32 * (ch + gap) - gap - grid.height()).max(0.0);
                self.scroll_max.set(max_off);
                let off = self.log_scroll.min(max_off);
                let pc = p.with_clip_rect(grid);
                for (i, c) in cards.iter().rev().enumerate() {
                    let cr = Rect::from_min_size(
                        pos2(
                            grid.left() + (i % cols) as f32 * (cw + gap),
                            grid.top() + (i / cols) as f32 * (ch + gap) - off,
                        ),
                        vec2(cw, ch),
                    );
                    if cr.bottom() < grid.top() || cr.top() > grid.bottom() {
                        continue;
                    }
                    card_face(
                        &pc,
                        cr,
                        c.id,
                        CardLook {
                            glow: (self.cur_hover == Some(Hit::Peek(c.id))).then_some(GOLD2),
                            ..Default::default()
                        },
                    );
                    fr.hits.push((cr.intersect(grid), Hit::Peek(c.id), true));
                }
            }
            _ => {
                let fb = Rect::from_min_max(
                    pos2(r.left() + 12.0, r.bottom() - 56.0),
                    pos2(r.right() - 12.0, r.bottom() - 12.0),
                );
                self.modal_btn(
                    p,
                    fb,
                    &format!("{}Full control: stop on my own spells too", if self.full_control { "✓ " } else { "" }),
                    Btn::FullCtl,
                    if self.full_control { selected() } else { slate() },
                    true,
                    fr,
                );
                let light = self.sound.settings.light_fx;
                let fx = fb.translate(vec2(0.0, -(fb.height() + 8.0)));
                self.modal_btn(
                    p,
                    fx,
                    if light { "Effects: Light (calmer, quicker)" } else { "Effects: Full" },
                    Btn::FxLight,
                    if light { slate() } else { selected() },
                    true,
                    fr,
                );
                let clip = Rect::from_min_max(pos2(r.left() + 16.0, top), pos2(r.right() - 16.0, fx.top() - 10.0));
                let text = if phone::touch() {
                    HELP_TEXT
                        .replace("Click ", "Tap ")
                        .replace("click ", "tap ")
                        .replace(": click its card", ": tap its card")
                        .replace(
                            "or drag it there.",
                            "or pull it up out of your hand and let go on its target or place (back in your hand puts it away). Hold any card to read it; lifting your finger then does nothing.",
                        )
                } else {
                    HELP_TEXT.to_string()
                };
                let gal = p.layout(text, body(13.5), TXT, clip.width());
                let max_off = (gal.size().y - clip.height()).max(0.0);
                self.scroll_max.set(max_off);
                p.with_clip_rect(clip).galley(pos2(clip.left(), clip.top() - self.log_scroll.min(max_off)), gal, TXT);
            }
        }
    }
}

// ------------------------------------------------------------------ the board's game-style pieces

/// The table's cloth: a deep gradient, a warm pool of light and a faint rune circle under the
/// battlefields.
pub(super) fn score_gem(p: &Painter, c: Pos2, rad: f32, pts: i32, goal: i32, col: Color32, pulse: f32) {
    use std::f32::consts::{PI, TAU};
    if pulse > 0.0 {
        for j in 0..3 {
            p.circle_stroke(
                c,
                rad + 5.0 + j as f32 * 5.0 * (1.0 - pulse),
                Stroke::new(2.0, alpha(GOLD2, 0.45 * pulse)),
            );
        }
    }
    p.circle_filled(c, rad + 5.0, Color32::from_rgb(9, 10, 12));
    let n = goal.max(1) as usize;
    let gap = if n > 9 { 0.05 } else { 0.08 };
    for i in 0..n {
        let a0 = -PI / 2.0 + TAU * i as f32 / n as f32 + gap;
        let a1 = -PI / 2.0 + TAU * (i + 1) as f32 / n as f32 - gap;
        let arc: Vec<Pos2> = (0..=6)
            .map(|k| {
                let a = a0 + (a1 - a0) * k as f32 / 6.0;
                c + vec2(a.cos(), a.sin()) * (rad + 2.5)
            })
            .collect();
        let on = (i as i32) < pts;
        p.add(egui::Shape::line(
            arc,
            Stroke::new(3.2, if on { mix(col, GOLD2, 0.4) } else { Color32::from_rgb(45, 48, 56) }),
        ));
    }
    medallion(p, c, rad - 1.5, pulse > 0.0);
    text_rot(p, c + vec2(0.0, 0.5), Align2::CENTER_CENTER, &pts.to_string(), figure((rad * 1.1).max(12.0)), GOLD2, 0.0);
}

/// Little icons for a HUD's counts.
#[derive(Clone, Copy)]
pub(super) enum Mini {
    Hand,
    Rune,
    Deck,
    Trash,
    /** lit when there's some */
    Xp(bool),
}
fn mini_back(p: &Painter, r: Rect) {
    grad_rr(p, r, 1.5, 0.0, Color32::from_rgb(56, 80, 136), Color32::from_rgb(33, 35, 41));
    outline_rr(p, r, 1.5, 0.0, Stroke::new(1.0, GOLD));
}
fn mini(p: &Painter, c: Pos2, m: Mini, k: f32) {
    let sz = vec2(8.5, 12.0) * k;
    match m {
        Mini::Hand => {
            mini_back(p, Rect::from_center_size(c + vec2(-2.0, 1.0) * k, sz));
            mini_back(p, Rect::from_center_size(c + vec2(2.0, -1.0) * k, sz));
        }
        Mini::Deck => {
            for dy in [2.5f32, 1.0, -0.5] {
                mini_back(p, Rect::from_center_size(c + vec2(0.0, dy) * k, sz));
            }
        }
        Mini::Rune => {
            let q =
                vec![c + vec2(0.0, -6.5) * k, c + vec2(5.0, 0.0) * k, c + vec2(0.0, 6.5) * k, c + vec2(-5.0, 0.0) * k];
            p.add(egui::Shape::convex_polygon(q, mix(GOLD, GOLD2, 0.3), Stroke::new(1.0, GOLD2)));
            p.add(egui::Shape::convex_polygon(
                vec![c + vec2(0.0, -3.0) * k, c + vec2(2.2, 0.0) * k, c + vec2(0.0, 3.0) * k, c + vec2(-2.2, 0.0) * k],
                GOLD2,
                Stroke::NONE,
            ));
        }
        Mini::Xp(on) => super::xp_hex(p, c, 6.0 * k, on),
        Mini::Trash => {
            let r = Rect::from_center_size(c + vec2(0.0, 1.0) * k, vec2(9.0, 10.0) * k);
            p.rect_filled(r, 1.5, Color32::from_rgb(76, 81, 94));
            p.line_segment(
                [r.left_top() + vec2(-1.5, -1.5) * k, r.right_top() + vec2(1.5, -1.5) * k],
                Stroke::new(1.5, Color32::from_rgb(140, 146, 158)),
            );
        }
    }
}
/// A row of counts with their icons, from `at` (its left, vertically centred), as many as fit.
pub(super) fn hud_stats(p: &Painter, at: Pos2, items: &[(Mini, String)], k: f32, max_w: f32) {
    let mut x = at.x;
    for (m, t) in items {
        let tw = p.layout_no_wrap(t.clone(), bold(11.5 * k), TXT).size().x;
        if x + 14.0 * k + tw > at.x + max_w {
            break;
        }
        mini(p, pos2(x + 5.0 * k, at.y), *m, k);
        text_rot(
            p,
            pos2(x + 13.0 * k, at.y),
            Align2::LEFT_CENTER,
            t,
            bold(11.5 * k),
            if matches!(m, Mini::Xp(true)) { super::XP_COL } else { TXT },
            0.0,
        );
        x += 13.0 * k + tw + 11.0 * k;
    }
}

/// "YOUR TURN": a gold-ruled band that springs in over the battlefields, holds, and fades.
pub(super) fn turn_banner(p: &Painter, c: Pos2, w: f32, txt: &str, col: Color32, t: f32) {
    let a = if t < 0.15 {
        t / 0.15
    } else if t > 0.72 {
        ((1.0 - t) / 0.28).max(0.0)
    } else {
        1.0
    };
    let s = if t < 0.3 { 0.6 + 0.4 * ease_back((t / 0.3).min(1.0)) } else { 1.0 };
    let h = 62.0 * s;
    let r = Rect::from_center_size(c, vec2(w, h));
    for j in 0..4 {
        let e = j as f32 * 6.0;
        p.rect_filled(r.expand2(vec2(0.0, e)), 0.0, alpha(Color32::BLACK, 0.14 * a));
    }
    grad_rr(p, r, 0.0, 0.0, alpha(Color32::from_rgb(30, 24, 14), 0.9 * a), alpha(Color32::from_rgb(10, 8, 6), 0.9 * a));
    let half = w * 0.5 * s;
    for y in [r.top(), r.bottom()] {
        p.line_segment([pos2(c.x - half, y), pos2(c.x + half, y)], Stroke::new(2.0, alpha(GOLD, a)));
        let d = pos2(c.x, y);
        p.add(egui::Shape::convex_polygon(
            vec![d + vec2(0.0, -5.0), d + vec2(5.0, 0.0), d + vec2(0.0, 5.0), d + vec2(-5.0, 0.0)],
            alpha(GOLD2, a),
            Stroke::NONE,
        ));
    }
    glow(p, Rect::from_center_size(c, vec2(w * 0.5, 10.0)), 5.0, 0.0, col, 26.0 * s, 0.35 * a);
    text_rot(p, c + vec2(0.0, 2.0), Align2::CENTER_CENTER, txt, display(34.0 * s), alpha(Color32::BLACK, 0.7 * a), 0.0);
    text_rot(p, c, Align2::CENTER_CENTER, txt, display(34.0 * s), alpha(mix(col, GOLD2, 0.35), a), 0.0);
}
