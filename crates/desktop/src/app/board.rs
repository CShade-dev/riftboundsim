//! The desktop game screen: the table, the hands, the side rail; and the pieces both forms share
//! (unit rows, rune rows, score medallions, XP badges).

use super::*;

/// A hover tip under (or above) the area it explains, kept on screen.
pub(super) fn draw_tip(p: &Painter, full: Rect, at: Pos2, area: Rect, text: &str) {
    let gal = p.layout(text.to_string(), body(13.0), TXT, 320.0);
    let sz = gal.size() + vec2(20.0, 14.0);
    let mut pos = pos2(at.x - 12.0, area.bottom() + 6.0);
    if pos.y + sz.y > full.bottom() - 4.0 {
        pos.y = area.top() - 6.0 - sz.y;
    }
    pos.x = pos.x.clamp(full.left() + 4.0, full.right() - sz.x - 4.0);
    let r = Rect::from_min_size(pos, sz);
    p.rect_filled(r.expand(1.0), 6.0, alpha(Color32::BLACK, 0.5));
    p.rect_filled(r, 5.0, Color32::from_rgb(21, 23, 27));
    p.rect_stroke(r, 5.0, Stroke::new(1.0, GOLD_DK), egui::StrokeKind::Inside);
    p.galley(r.min + vec2(10.0, 7.0), gal, TXT);
}

/// What a unit or gear on the board is doing now, for the card reader.
pub(crate) fn live_of(g: &Game, uid: u32) -> Option<Live> {
    if let Some(u) = g.unit(uid) {
        let mut notes: Vec<String> = vec![];
        if u.exhausted {
            notes.push("Exhausted".into());
        }
        if u.stunned {
            notes.push("Stunned".into());
        }
        if u.buff {
            notes.push("Buff".into());
        }
        if u.temporary {
            notes.push("Temporary".into());
        }
        let a = g.assault(u);
        if a > 0 && def(u.id).assault == 0 {
            notes.push(format!("Assault {a}"));
        }
        if g.shield(u) > 0 && def(u.id).shield == 0 {
            notes.push(format!("Shield {}", g.shield(u)));
        }
        if g.ganking(u) && !def(u.id).ganking {
            notes.push("Ganking".into());
        }
        for e in g.players.iter().flat_map(|p| p.gear.iter()).filter(|e| e.attached == Some(uid)) {
            notes.push(format!("+ {}", def(e.id).short));
        }
        if u.orig_id.is_some() {
            notes.push(format!("Copy of {}", def(u.id).short));
        }
        return Some(Live { might: Some((g.might(u), def(u.id).might)), damage: u.damage, notes });
    }
    if let Some(e) = g.gear(uid) {
        let mut notes: Vec<String> = vec![];
        if e.exhausted {
            notes.push("Exhausted".into());
        }
        if let Some(t) = e.attached {
            notes.push(format!("On {}", g.name_of(t)));
        }
        if e.temporary {
            notes.push("Temporary".into());
        }
        return Some(Live { might: None, damage: 0, notes });
    }
    None
}

/// Behind every screen: the table's cloth, a shade darker than in a game.
pub(super) fn background(p: &Painter, r: Rect, _now: f64, _phone: bool) {
    mat(p, r.expand(2.0));
    p.rect_filled(r.expand(2.0), 0.0, alpha(Color32::BLACK, 0.22));
}

// ============================================================================ drawing
impl App {
    pub(super) fn draw_game(&self, ctx: &egui::Context, p: &Painter, full: Rect, g: &Game, now: f64, fr: &mut Frame) {
        if self.form.phone() {
            return self.draw_game_phone(ctx, p, full, g, now, fr);
        }
        let (you, foe) = self.seats();
        // the place a dragged card or units would land on, lit up
        let over = self.drop_over(ctx, g);
        let sw = 310.0;
        let board = Rect::from_min_max(full.min, pos2(full.max.x - sw, full.max.y));
        let side = Rect::from_min_max(pos2(board.max.x, full.min.y), full.max);
        let k = (board.height() / 900.0).clamp(0.72, 1.25);
        mat(p, board);
        let uw = 92.0 * k;
        let uh = 112.0 * k;
        let top_h = 74.0 * k;
        let bot_h = 214.0 * k;
        let base_h = uh + 26.0 * k;
        let opp_bar = Rect::from_min_size(board.min, vec2(board.width(), top_h));
        let opp_base = Rect::from_min_size(pos2(board.min.x, opp_bar.max.y), vec2(board.width(), base_h));
        let bottom = Rect::from_min_max(pos2(board.min.x, board.max.y - bot_h), board.max);
        let my_base = Rect::from_min_max(pos2(board.min.x, bottom.min.y - base_h), pos2(board.max.x, bottom.min.y));
        // a puzzle's goal gets a strip of its own over the battlefields
        let pz_h = if self.puzzle.is_some() && self.screen != Screen::Replay { 50.0 } else { 0.0 };
        let pz_strip = Rect::from_min_max(
            pos2(board.min.x + 14.0, opp_base.max.y + 4.0),
            pos2(board.max.x - 14.0, opp_base.max.y + 4.0 + pz_h),
        );
        let bf_area = Rect::from_min_max(
            pos2(board.min.x + 14.0, opp_base.max.y + 6.0 + pz_h),
            pos2(board.max.x - 14.0, my_base.min.y - 6.0),
        );
        let targets = self.sel_targets();
        let picked = self.sel_picked();
        let sel_units = self.sel_units();
        // watching a replay: nothing is playable, and the AI's cards can be shown
        let replay = self.screen == Screen::Replay;
        let reveal = (replay && self.viewer.as_ref().is_some_and(|v| v.reveal)) || self.puzzle_reveal();
        let open = g.is_open_main(you) && !replay && !self.puzzle_locked();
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
            if def(u.id).deathknell {
                kws.push("DEATHKNELL");
            }
            if u.temporary {
                kws.push("TEMP");
            }
            if !g.abilities_of(u.uid).is_empty() {
                kws.push("ABILITY");
            }
            UnitStats { might: g.might(u), base: def(u.id).might, damage: u.damage, exhausted: u.exhausted, kws }
        };
        let draw_units = |fr: &mut Frame, units: Vec<&Unit>, row: Rect| {
            let gap = 10.0 * k;
            // an exhausted unit lies sideways, so it takes a wider slot
            let slot = |u: &Unit| if u.exhausted { uh } else { uw };
            let total: f32 = units.iter().map(|u| slot(u)).sum::<f32>() + (units.len() as f32 - 1.0).max(0.0) * gap;
            let scale = if total > row.width() - 20.0 { (row.width() - 20.0) / total } else { 1.0 };
            let mut x = row.center().x - total * scale / 2.0;
            for u in units {
                let sw = slot(u) * scale;
                let c = pos2(x + sw / 2.0, row.center().y);
                let r = Rect::from_center_size(c, vec2(uw, uh) * scale);
                let hit = Rect::from_center_size(c, if u.exhausted { vec2(uh, uw) } else { vec2(uw, uh) } * scale);
                let key = motion::uid(u.uid);
                let vr = motion::place(key, r);
                let turn = motion::tilt(key, if u.exhausted { std::f32::consts::FRAC_PI_2 } else { 0.0 });
                // a unit that flew in from a hand lands; one that appeared from nowhere grows in place
                let pop =
                    if vr == r { self.pops.get(&u.uid).map(|t| ((now - t) / 0.45).min(1.0) as f32) } else { None };
                let sc = pop.map(|t| 0.3 + 0.7 * ease_back(t)).unwrap_or(1.0);
                let (jolt, flash) = jolt(self.jolts.get(&u.uid).map(|t| (now - t) as f32));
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
                unit_token(
                    p,
                    vr.translate(jolt),
                    u.id,
                    &unit_stats(u),
                    UnitLook {
                        glow: glow_c,
                        selected: sel_units.contains(&u.uid),
                        scale: sc * if hov { 1.04 } else { 1.0 },
                        alpha: 0.0,
                        mine,
                        hover: hov,
                        ring: if g.players.len() > 2 && !mine {
                            Some(table_ui::seat_col(g, you, u.ctrl))
                        } else {
                            None
                        },
                        turn: Some(turn),
                        flash,
                    },
                );
                fr.hits.push((hit, Hit::Unit(u.uid), false));
                fr.rects.insert(u.uid, vr);
                fr.ids.insert(u.uid, u.id);
                x += sw + gap * scale;
            }
        };
        let multi = g.players.len() > 2;
        // ---------------- the other players (free-for-all / 2v2): a column each, bar over base
        if multi {
            let n = g.players.len();
            let others: Vec<usize> = (1..n).map(|j| (you + j) % n).collect();
            let area = Rect::from_min_max(board.min, pos2(board.max.x, opp_base.max.y));
            let cw = (area.width() - 14.0 * (others.len() as f32 + 1.0)) / others.len() as f32;
            for (j, &o) in others.iter().enumerate() {
                let col = Rect::from_min_size(
                    pos2(area.left() + 14.0 + j as f32 * (cw + 14.0), area.top() + 6.0),
                    vec2(cw, area.height() - 8.0),
                );
                let sc = table_ui::seat_col(g, you, o);
                let pl = &g.players[o];
                let bar = Rect::from_min_size(col.min, vec2(cw, top_h - 10.0));
                let active = g.active == o && g.phase == Phase::Main;
                panel(p, bar, 12.0, alpha(sc, if active { 0.95 } else { 0.5 }));
                if active {
                    glow(p, bar, 3.0, 0.0, sc, 10.0, 0.55 + 0.25 * (now as f32 * 3.0).sin());
                }
                let lh = bar.height() - 10.0;
                let pc = pos2(bar.left() + 8.0 + lh / 2.8, bar.center().y);
                self.portrait(p, pc, lh, g, o, fr);
                let tx = pc.x + lh / 2.8 + 10.0;
                let ally = g.mode == rb_engine::game::Mode::Duo && g.same_team(o, you);
                let tag = if g.out[o] {
                    format!("{} · OUT", pl.name)
                } else if ally {
                    format!("ALLY · {}", pl.name)
                } else {
                    pl.name.clone()
                };
                label(
                    p,
                    pos2(tx, bar.top() + 13.0 * k),
                    Align2::LEFT_CENTER,
                    &clip_text(p, &tag, bold(11.0), bar.right() - tx - 70.0),
                    11.0,
                    sc,
                );
                // points: a number and small pips
                let v = g.victory();
                let step = ((bar.right() - tx - 50.0) / v as f32).min(13.0 * k);
                for pi_ in 0..v {
                    let c = pos2(tx + 4.0 + pi_ as f32 * step, bar.top() + 32.0 * k);
                    let on = pi_ < pl.points;
                    p.add(egui::Shape::convex_polygon(
                        vec![
                            c + vec2(0.0, -5.0) * k,
                            c + vec2(4.5, 0.0) * k,
                            c + vec2(0.0, 5.0) * k,
                            c + vec2(-4.5, 0.0) * k,
                        ],
                        if on { GOLD } else { Color32::from_rgb(21, 23, 26) },
                        Stroke::new(1.0, alpha(GOLD_DK, 0.9)),
                    ));
                }
                let pulse = self.score_pulse.get(o).map_or(9.0, |t| now - t);
                text_rot(
                    p,
                    pos2(bar.right() - 10.0, bar.top() + 22.0 * k),
                    Align2::RIGHT_CENTER,
                    &pl.points.to_string(),
                    figure(if (0.0..0.8).contains(&pulse) { 26.0 } else { 22.0 } * k),
                    GOLD2,
                    0.0,
                );
                let info = format!(
                    "{} in hand · {}/{} runes · deck {}{}",
                    pl.hand.len(),
                    pl.runes.iter().filter(|r| !r.exhausted).count(),
                    pl.runes.len(),
                    pl.deck.len(),
                    if rb_engine::ai::uses_xp(g, o, false) { format!(" · {} XP", pl.xp) } else { String::new() }
                );
                text_rot(
                    p,
                    pos2(tx, bar.bottom() - 11.0 * k),
                    Align2::LEFT_CENTER,
                    &clip_text(p, &info, body(11.5 * k), bar.right() - tx - 8.0),
                    body(11.5 * k),
                    DIM,
                    0.0,
                );
                // their base: units, then gear on the right; their trash opens from a small tab
                let base = Rect::from_min_max(pos2(col.left(), bar.bottom() + 4.0), col.max);
                zone(p, base, "", sc, false, now);
                let gw = (pl.gear.len().min(4) as f32 * 0.5).ceil() * 2.0 * 30.0 * k;
                let ur = Rect::from_min_max(base.min, pos2(base.max.x - gw.max(0.0), base.max.y));
                let mut ou: Vec<&Unit> = pl.base.iter().collect();
                ou.sort_by_key(|u| u.uid);
                draw_units(fr, ou, ur.shrink2(vec2(4.0, 0.0)));
                if gw > 0.0 {
                    self.gear_row(
                        p,
                        g,
                        o,
                        Rect::from_min_max(pos2(base.max.x - gw, base.min.y), base.max),
                        fr,
                        &targets,
                        k * 0.8,
                    );
                }
                let tb = Rect::from_min_size(pos2(base.left() + 4.0, base.top() + 3.0), vec2(56.0 * k, 16.0 * k));
                let bt = Btn::Pile(o as u8, 0);
                p.rect_filled(tb, 2.0, alpha(BG0, 0.85));
                p.text(
                    tb.center(),
                    Align2::CENTER_CENTER,
                    format!("TRASH {}", pl.trash.len()),
                    bold(9.0 * k.max(0.9)),
                    if self.cur_hover == Some(Hit::Btn(bt)) { GOLD2 } else { DIM },
                );
                fr.hits.push((tb, Hit::Btn(bt), false));
            }
        }
        // ---------------- opponent bar + hand backs
        if !multi {
            self.player_bar(p, opp_bar, g, foe, now, fr, k);
            let n = g.players[foe].hand.len();
            let cw = 46.0 * k;
            let chh = 64.0 * k;
            let hx = opp_bar.left() + 360.0 * k + (opp_bar.width() - 360.0 * k - 440.0 * k) / 2.0;
            for i in 0..n {
                let off = i as f32 - (n as f32 - 1.0) / 2.0;
                let r = Rect::from_center_size(
                    pos2(hx + off * cw * 0.62, opp_bar.top() + chh * 0.32 + off.abs() * 1.5),
                    vec2(cw, chh),
                );
                let r = motion::place_from(
                    motion::uid(g.players[foe].hand[i].uid),
                    r,
                    motion::anchor_at(motion::spot(motion::DECK, foe)),
                );
                if reveal {
                    let c = &g.players[foe].hand[i];
                    card_face(
                        p,
                        r,
                        c.id,
                        CardLook {
                            angle: off * 0.06,
                            glow: (self.cur_hover == Some(Hit::Peek(c.id))).then_some(GOLD2),
                            ..Default::default()
                        },
                    );
                    fr.hits.push((r, Hit::Peek(c.id), false));
                } else {
                    card_back(p, r, off * 0.06);
                }
            }
            // ---------------- bases
            if !multi {
                printed_zone(p, opp_base.shrink2(vec2(14.0, 6.0)), OPP, false, now);
            }
            let mut ou: Vec<&Unit> = g.players[foe].base.iter().collect();
            ou.sort_by_key(|u| u.uid);
            draw_units(fr, ou, opp_base.shrink2(vec2(180.0 * k, 0.0)));
            self.gear_row(
                p,
                g,
                foe,
                Rect::from_min_max(pos2(opp_base.max.x - 130.0 * k, opp_base.min.y), opp_base.max),
                fr,
                &targets,
                k,
            );
            self.piles(
                p,
                g,
                foe,
                Rect::from_min_max(opp_base.min, pos2(opp_base.min.x + 180.0 * k, opp_base.max.y)),
                fr,
                k,
            );
        }
        let base_dest = self.dest_ok(g, Dest::Base);
        printed_zone(p, my_base.shrink2(vec2(14.0, 6.0)), ME, base_dest, now);
        if over == Some(Dest::Base) {
            p.rect_filled(my_base.shrink2(vec2(14.0, 6.0)), 10.0, alpha(OK, 0.14));
        }
        fr.hits.push((my_base, Hit::Base, false));
        let mu: Vec<&Unit> = g.players[you].base.iter().collect();
        draw_units(fr, mu, my_base.shrink2(vec2(180.0 * k, 0.0)));
        self.gear_row(
            p,
            g,
            you,
            Rect::from_min_max(pos2(my_base.max.x - 130.0 * k, my_base.min.y), my_base.max),
            fr,
            &targets,
            k,
        );
        self.piles(p, g, you, Rect::from_min_max(my_base.min, pos2(my_base.min.x + 180.0 * k, my_base.max.y)), fr, k);
        // ---------------- battlefields
        let nb = g.bfs.len() as f32;
        let gap = 18.0;
        let bw = (bf_area.width() - gap * (nb - 1.0)) / nb;
        for (i, b) in g.bfs.iter().enumerate() {
            let r = Rect::from_min_size(
                pos2(bf_area.min.x + i as f32 * (bw + gap), bf_area.min.y),
                vec2(bw, bf_area.height()),
            );
            let sd = g.showdown.as_ref().filter(|s| s.bf == i);
            let dest = self.dest_ok(g, Dest::Bf(i));
            let edge = match b.ctrl {
                Some(c) if c == you => ME,
                Some(c) if multi => table_ui::seat_col(g, you, c),
                Some(_) => OPP,
                None => alpha(GOLD, 0.45),
            };
            if sd.is_some() {
                glow(p, r, 12.0, 0.0, WARN, 18.0, 0.65 + 0.35 * (now as f32 * 4.0).sin());
            }
            if dest {
                glow(p, r, 12.0, 0.0, OK, 16.0, 0.8);
            }
            // the battlefield card's art is the ground the units stand on
            shadow(p, r, 12.0, 0.0, 1.0);
            grad_rr(p, r, 12.0, 0.0, Color32::from_rgb(34, 36, 42), Color32::from_rgb(14, 16, 20));
            if let Some((t, sz)) = crate::art::get_cid(b.id) {
                tex_rr(
                    p,
                    r,
                    12.0,
                    0.0,
                    t,
                    arena_uv(sz, r.width() / r.height()),
                    Color32::from_rgba_premultiplied(150, 150, 150, 255),
                );
            }
            // shade the rows the units stand in, so they read over the art
            let band = r.height() * 0.42;
            grad_rr(
                p,
                Rect::from_min_max(r.min, pos2(r.max.x, r.min.y + band)),
                12.0,
                0.0,
                alpha(Color32::BLACK, 0.55),
                alpha(Color32::BLACK, 0.0),
            );
            grad_rr(
                p,
                Rect::from_min_max(pos2(r.min.x, r.max.y - band), r.max),
                12.0,
                0.0,
                alpha(Color32::BLACK, 0.0),
                alpha(Color32::BLACK, 0.55),
            );
            // who holds it: the edge lights in their colour
            if b.ctrl.is_some() {
                glow(p, r.shrink(2.0), 10.0, 0.0, edge, 6.0, 0.35);
            }
            outline_rr(
                p,
                r,
                12.0,
                0.0,
                Stroke::new(
                    if b.ctrl.is_some() || dest { 2.0 } else { 1.0 },
                    if dest {
                        OK
                    } else if b.ctrl.is_some() {
                        edge
                    } else {
                        alpha(Color32::from_rgb(230, 220, 200), 0.25)
                    },
                ),
            );
            if over == Some(Dest::Bf(i)) {
                p.rect_filled(r, 12.0, alpha(OK, 0.14));
            }
            fr.hits.push((r, Hit::Bf(i), false));
            motion::anchor(motion::spot(motion::BF, i), r);
            let mid_h = 52.0 * k;
            let mid = Rect::from_center_size(r.center(), vec2(r.width() - 2.0, mid_h));
            let bd = def(b.id);
            // the name on a plate in the middle, its rules under it; who holds it on a tab at the left
            let short = strip_reminder(bd.text);
            let tw = (r.width() * 0.62).min(520.0 * k);
            let tg = balanced(p, &short, body(11.5 * k), alpha(TXT, 0.85), tw);
            let nw = p.layout_no_wrap(bd.name.to_string(), display(20.0 * k), GOLD2).size().x;
            let plate = Rect::from_center_size(
                mid.center(),
                vec2(nw.max(tg.size().x) + 40.0 * k, 26.0 * k + tg.size().y + 8.0 * k),
            );
            p.add(egui::Shape::convex_polygon(
                rr_points(plate, plate.height().min(22.0 * k), 0.0),
                alpha(Color32::from_rgb(10, 12, 16), 0.78),
                Stroke::new(1.0, alpha(if b.ctrl.is_some() { edge } else { GOLD }, 0.55)),
            ));
            text_rot(
                p,
                pos2(plate.center().x, plate.top() + 15.0 * k),
                Align2::CENTER_CENTER,
                bd.name,
                display(20.0 * k),
                GOLD2,
                0.0,
            );
            p.galley(pos2(plate.center().x - tg.size().x / 2.0, plate.top() + 28.0 * k), tg, alpha(TXT, 0.85));
            if let Some(c) = b.ctrl {
                let tab = if c == you {
                    "YOURS".to_string()
                } else if multi {
                    g.players[c].name.chars().take(8).collect::<String>().to_uppercase()
                } else {
                    "THEIRS".into()
                };
                let tw = p.layout_no_wrap(tab.clone(), ui_font(11.0 * k), TXT).size().x + 18.0;
                let cr = Rect::from_min_size(pos2(r.left() + 10.0, r.top() + 10.0), vec2(tw, 20.0 * k));
                p.add(egui::Shape::convex_polygon(rr_points(cr, 10.0 * k, 0.0), edge, Stroke::NONE));
                p.text(cr.center(), Align2::CENTER_CENTER, tab, ui_font(11.0 * k), Color32::from_rgb(18, 19, 22));
            }
            if let Some(f) = &b.facedown {
                let fr_r = Rect::from_center_size(pos2(r.right() - 34.0 * k, mid.center().y), vec2(36.0, 50.0) * k);
                let mine = f.owner == you;
                let ok = mine && g.play_info(you, &f.card, Some(i)).ok;
                if ok && !replay {
                    glow(p, fr_r, 5.0, 0.0, OK, 10.0, 0.9);
                }
                if mine || reveal {
                    card_face(p, fr_r, f.card.id, CardLook { glow: Some(HIDE), dim: true, ..Default::default() });
                } else {
                    card_back(p, fr_r, 0.0);
                    p.text(fr_r.center(), Align2::CENTER_CENTER, "?", figure(18.0 * k), GOLD2);
                }
                fr.hits.push((fr_r, Hit::Fd(i), false));
            }
            let top_row = Rect::from_min_max(r.min, pos2(r.max.x, mid.min.y));
            let bot_row = Rect::from_min_max(pos2(r.min.x, mid.max.y), r.max);
            draw_units(
                fr,
                b.units.iter().filter(|u| if multi { u.ctrl != you } else { u.ctrl == foe }).collect(),
                top_row,
            );
            // closed to you: two others are fighting there (or your teammate's units are)
            if multi && !g.bf_open(you, i) && g.winner.is_none() {
                let lr = Rect::from_min_size(pos2(r.right() - 84.0, r.top() + 8.0), vec2(76.0, 20.0));
                p.rect_filled(lr, 2.0, alpha(BG0, 0.9));
                p.rect_stroke(lr, 2.0, Stroke::new(1.0, alpha(DIM, 0.8)), egui::StrokeKind::Inside);
                p.text(lr.center(), Align2::CENTER_CENTER, "CLOSED", bold(10.0), DIM);
            }
            draw_units(fr, b.units.iter().filter(|u| u.ctrl == you).collect(), bot_row);
            if let Some(s) = sd {
                let lab = format!(
                    "{}  ·  {}",
                    if s.combat { "COMBAT" } else { "SHOWDOWN" },
                    if !g.chain.is_empty() {
                        "CHAIN".to_string()
                    } else if s.focus == you {
                        "YOUR FOCUS".into()
                    } else if multi {
                        format!("{}'S FOCUS", g.players[s.focus].name.to_uppercase())
                    } else {
                        "OPPONENT'S FOCUS".into()
                    }
                );
                let lr = Rect::from_center_size(pos2(r.center().x, r.top()), vec2(230.0, 26.0));
                button_look(p, lr, &lab, selected(), Color32::from_rgb(43, 32, 0), false, true, 0.0);
            }
            // forecast for selected units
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
                let fr_r = Rect::from_center_size(pos2(r.center().x, r.bottom() - 18.0), vec2(200.0, 28.0));
                p.rect_filled(fr_r, 2.0, alpha(BG0, 0.9));
                p.rect_stroke(fr_r, 2.0, Stroke::new(1.0, col), egui::StrokeKind::Inside);
                p.text(fr_r.center(), Align2::CENTER_CENTER, txt, bold(13.0), col);
            }
        }
        // ---------------- my bar + hand
        let my_panel = Rect::from_min_size(pos2(bottom.min.x, bottom.min.y + 10.0), vec2(300.0 * k, bot_h - 20.0));
        self.player_panel(p, my_panel, g, you, now, fr, k);
        let hand_area = Rect::from_min_max(pos2(my_panel.max.x + 10.0, bottom.min.y), bottom.max);
        self.draw_hand(p, hand_area, g, now, fr, k);
        // ---------------- sidebar
        if replay {
            self.draw_replay_side(p, side, g, now, fr);
        } else {
            self.draw_side(ctx, p, side, g, now, fr);
        }
        // ---------------- overlays: death ghosts, floats, arrow, drag ghost, spotlight, banner, toasts
        for gh in &self.ghosts {
            burn_away(p, gh.rect, gh.id, gh.mine, ((now - gh.t0) / 0.75) as f32, gh.seed);
        }
        self.draw_sparks(p, now);
        for f in &self.floats {
            if let Some(r) = fr.rects.get(&f.uid).or(self.rects.get(&f.uid)) {
                let t = ((now - f.t0) / 1.1) as f32;
                let pos = r.center() - vec2(0.0, 30.0 * t + 10.0);
                text_rot(
                    p,
                    pos + vec2(2.0, 2.0),
                    Align2::CENTER_CENTER,
                    &f.text,
                    figure(30.0 * (1.0 + 0.3 * (1.0 - t))),
                    alpha(Color32::BLACK, (1.0 - t) * 0.8),
                    0.0,
                );
                text_rot(
                    p,
                    pos,
                    Align2::CENTER_CENTER,
                    &f.text,
                    figure(30.0 * (1.0 + 0.3 * (1.0 - t))),
                    alpha(f.color, 1.0 - t),
                    0.0,
                );
            }
        }
        let aiming = matches!(self.sel, Sel::Card { mode: Mode::Tg | Mode::Sac, .. });
        let card_up = matches!(self.drag, Some(Hit::Hand(_))) && !aiming;
        if let Some(src) = self.arrow_source(fr) {
            if let Some(pt) = self.pointer_at(ctx) {
                if !card_up && (!matches!(self.sel, Sel::Card { mode: Mode::Ready, .. }) || self.drag.is_some()) {
                    arrow_curve(p, src, pt, if matches!(self.sel, Sel::Units(_)) { ME } else { WARN }, now);
                }
            }
        }
        if let (Some(Hit::Hand(uid)), Some(pt)) = (self.drag, self.pointer_at(ctx)) {
            if let Some(c) = g.card_in_hand(you, uid) {
                if card_up {
                    card_face(
                        p,
                        Rect::from_center_size(pt, vec2(120.0, 168.0)),
                        c.id,
                        CardLook { glow: Some(OK), alpha: 0.85, ..Default::default() },
                    );
                }
            }
        }
        if let Some((id, t0)) = self.spot {
            let t = ((now - t0) / 1.4) as f32;
            if t < 1.0 {
                let a = if t < 0.15 {
                    t / 0.15
                } else if t > 0.8 {
                    (1.0 - t) / 0.2
                } else {
                    1.0
                };
                let sz = vec2(220.0, 308.0) * (0.85 + 0.15 * a);
                let r = Rect::from_center_size(pos2(board.center().x, board.center().y - 20.0), sz);
                card_face(p, r, id, CardLook { glow: Some(OPP), alpha: a, ..Default::default() });
                text_rot(
                    p,
                    r.center_top() - vec2(0.0, 20.0),
                    Align2::CENTER_CENTER,
                    "OPPONENT PLAYS",
                    bold(15.0),
                    alpha(OPP, a),
                    0.0,
                );
            }
        }
        if let Some((txt, col, t0)) = &self.banner {
            let t = ((now - t0) / 1.2) as f32;
            if t < 1.0 {
                let a = if t < 0.2 {
                    t / 0.2
                } else if t > 0.7 {
                    (1.0 - t) / 0.3
                } else {
                    1.0
                };
                let r = Rect::from_center_size(bf_area.center(), vec2(board.width(), 80.0));
                p.rect_filled(r, 0.0, alpha(Color32::BLACK, 0.55 * a));
                p.line_segment([r.left_top(), r.right_top()], Stroke::new(2.0, alpha(*col, a)));
                p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(2.0, alpha(*col, a)));
                text_rot(p, r.center(), Align2::CENTER_CENTER, txt, display(54.0), alpha(*col, a), 0.0);
            }
        }
        // ---------------- modal layers (a replay shows whose choice it is instead)
        if replay {
            let msg = if g.winner.is_some() {
                None
            } else if g.phase == Phase::Mulligan {
                Some(("Mulligan: both players choose cards to set aside".to_string(), GOLD2))
            } else {
                g.pending_req().map(|r| {
                    (
                        format!(
                            "{} choosing: {}",
                            if r.player() == you {
                                "You are".to_string()
                            } else if multi {
                                format!("{} is", g.players[r.player()].name)
                            } else {
                                "Opponent is".into()
                            },
                            clean(r.prompt())
                        ),
                        if r.player() == you {
                            ME
                        } else if multi {
                            table_ui::seat_col(g, you, r.player())
                        } else {
                            OPP
                        },
                    )
                })
            };
            if let Some((t, col)) = msg {
                let gw = p.layout_no_wrap(t.clone(), bold(14.0), TXT).size().x.min(bf_area.width() - 40.0);
                let r = Rect::from_center_size(pos2(bf_area.center().x, bf_area.top() + 4.0), vec2(gw + 36.0, 30.0));
                p.rect_filled(r, 2.0, alpha(BG0, 0.94));
                p.rect_stroke(r, 2.0, Stroke::new(1.2, col), egui::StrokeKind::Inside);
                text_rot(p, r.center(), Align2::CENTER_CENTER, &clip_text(p, &t, bold(14.0), gw), bold(14.0), col, 0.0);
            }
        } else if self.puzzle_locked() {
        } else if g.winner.is_some() {
            if self.puzzle.is_none() {
                self.draw_game_over(p, full, g, now, fr);
            }
        } else if g.phase == Phase::Mulligan && !g.mull[you] {
            self.draw_mulligan(p, full, g, now, fr);
        } else if let Some(req) = g.pending_req().filter(|r| r.player() == you) {
            self.draw_prompt(p, full, g, req, now, fr);
        }
        if self.puzzle.is_some() && !replay {
            self.draw_puzzle_layer(p, full, pz_strip, g, fr);
        }
        if let Some(o) = self.overlay {
            fr.cover();
            self.draw_overlay(p, full, g, o, fr);
        }
    }
    /// Points in flight from a battlefield to the scorer's tally.
    pub(super) fn draw_sparks(&self, p: &Painter, now: f64) {
        for &(bf, pi, t0) in &self.sparks {
            let (Some(a), Some(b)) =
                (motion::anchor_at(motion::spot(motion::BF, bf)), motion::anchor_at(motion::spot(motion::SCORE, pi)))
            else {
                continue;
            };
            let t = ((now - t0) / 0.6) as f32;
            if !(0.0..1.0).contains(&t) {
                continue;
            }
            draw::spark(p, motion::arc_point(a.center(), b.center(), t, 80.0), GOLD2, t);
        }
    }
    pub(super) fn arrow_source(&self, fr: &Frame) -> Option<Pos2> {
        match &self.sel {
            Sel::Card {
                card,
                mode: Mode::Tg | Mode::Sac | Mode::Loc | Mode::HideBf | Mode::Ready,
                from_hidden,
                ..
            } => fr
                .hits
                .iter()
                .find(|h| h.1 == Hit::Hand(card.uid) || from_hidden.is_some_and(|i| h.1 == Hit::Fd(i)))
                .map(|h| h.0.center_top() + vec2(0.0, 30.0)),
            Sel::Ability { entry, .. } => fr
                .rects
                .get(&entry.payer)
                .map(|r| r.center())
                .or_else(|| fr.hits.iter().find(|h| matches!(h.1, Hit::Legend(_))).map(|h| h.0.center())),
            Sel::Units(us) => {
                let pts: Vec<Pos2> = us.iter().filter_map(|u| fr.rects.get(u)).map(|r| r.center()).collect();
                if pts.is_empty() {
                    None
                } else {
                    Some(pts.iter().fold(Pos2::ZERO, |a, b| a + b.to_vec2()) / pts.len() as f32)
                }
            }
            _ => None,
        }
    }
    /// Mute on/off, or a volume step (1-5: 20% to 100%; choosing a step also unmutes).
    pub(super) fn sound_btn(&mut self, b: Btn) {
        let mut st = self.sound.settings;
        match b {
            Btn::SoundMute => st.muted = !st.muted,
            Btn::SoundVol(k) => {
                st.volume = (k.clamp(1, 5) as f32) / 5.0;
                st.muted = false;
            }
            _ => return,
        }
        self.sound.set(st);
        if !st.muted {
            self.sound.play(crate::sound::Sfx::Click);
        }
    }
    /// A speaker (click: mute) with five volume bars to its left when `bars`; `right_top` is its top-right corner.
    pub(super) fn sound_widget(&self, p: &Painter, right_top: Pos2, bars: bool, fr: &mut Frame) {
        let st = self.sound.settings;
        // (on a phone the same control, with finger-sized targets that don't overlap)
        let ph = self.form.phone();
        let (sw, sh) = if ph { (40.0, 40.0) } else { (30.0, 26.0) };
        let sr = Rect::from_min_size(right_top - vec2(sw, (sh - 26.0) / 2.0), vec2(sw, sh));
        let hov = self.cur_hover == Some(Hit::Btn(Btn::SoundMute));
        let col = if hov {
            GOLD2
        } else if st.muted {
            DIM
        } else {
            TXT
        };
        // the speaker: a box and a cone
        let c = sr.center() + vec2(-4.0, 0.0);
        p.rect_filled(Rect::from_center_size(c + vec2(-4.0, 0.0), vec2(5.0, 8.0)), 1.0, col);
        p.add(egui::Shape::convex_polygon(
            vec![c + vec2(-2.0, -4.0), c + vec2(4.0, -8.0), c + vec2(4.0, 8.0), c + vec2(-2.0, 4.0)],
            col,
            Stroke::NONE,
        ));
        if st.muted {
            for d in [1.0f32, -1.0] {
                p.line_segment([c + vec2(7.0, -4.0 * d), c + vec2(13.0, 4.0 * d)], Stroke::new(1.6, OPP));
            }
        } else {
            for (k, r) in [5.0f32, 9.0].iter().enumerate() {
                if k == 0 || st.volume > 0.5 {
                    let pts: Vec<Pos2> = (0..=8)
                        .map(|i| {
                            let a = -0.8 + 1.6 * i as f32 / 8.0;
                            c + vec2(4.0 + r * a.cos(), r * a.sin())
                        })
                        .collect();
                    p.add(egui::Shape::line(pts, Stroke::new(1.4, col)));
                }
            }
        }
        fr.hits.push((sr, Hit::Btn(Btn::SoundMute), false));
        if bars {
            let lit = if st.muted { 0 } else { (st.volume * 5.0).round() as u8 };
            for k in 1..=5u8 {
                let (h, x, hit) = if ph {
                    let sl = sr.left() - 4.0 - (6 - k) as f32 * 20.0;
                    (
                        6.0 + k as f32 * 4.0,
                        sl + 6.5,
                        Rect::from_min_max(pos2(sl, sr.top()), pos2(sl + 20.0, sr.bottom())),
                    )
                } else {
                    let x = sr.left() - 6.0 - (5 - k) as f32 * 8.0 - 5.0;
                    (5.0 + k as f32 * 3.0, x, Rect::from_min_max(pos2(x - 2.0, sr.top()), pos2(x + 7.0, sr.bottom())))
                };
                let bar = Rect::from_min_size(
                    pos2(x, sr.center().y + if ph { 13.0 } else { 9.0 } - h),
                    vec2(if ph { 7.0 } else { 5.0 }, h),
                );
                let hv = self.cur_hover == Some(Hit::Btn(Btn::SoundVol(k)));
                p.rect_filled(
                    bar,
                    1.0,
                    if k <= lit {
                        if hv {
                            GOLD2
                        } else {
                            GOLD
                        }
                    } else if hv {
                        alpha(GOLD2, 0.6)
                    } else {
                        alpha(DIM, 0.4)
                    },
                );
                fr.hits.push((hit, Hit::Btn(Btn::SoundVol(k)), false));
            }
        }
    }
    /// Gear as small cards, two to a row; exhausted gear is turned and dimmed like units.
    pub(super) fn gear_row(&self, p: &Painter, g: &Game, pi: usize, r: Rect, fr: &mut Frame, targets: &[u32], k: f32) {
        let (you, _) = self.seats();
        let n = g.players[pi].gear.len();
        let rows = n.div_ceil(2).max(1) as f32;
        let ch = ((r.height() - 12.0) / rows - 6.0).min(64.0 * k);
        let cw = ch / 1.4;
        for (j, x) in g.players[pi].gear.iter().enumerate() {
            let c = pos2(
                r.center().x + if j % 2 == 0 { -1.0 } else { 1.0 } * (cw / 2.0 + 4.0),
                r.top() + 8.0 + ch / 2.0 + (j / 2) as f32 * (ch + 6.0),
            );
            let gr = Rect::from_center_size(c, vec2(cw, ch));
            let usable = pi == you
                && self.screen != Screen::Replay
                && g.abilities_of(x.uid).iter().any(|e| g.ability_info(you, e).is_ok());
            let hov = self.cur_hover == Some(Hit::Gear(x.uid));
            let glow_c = if targets.contains(&x.uid) {
                Some(WARN)
            } else if usable {
                Some(OK)
            } else if hov {
                Some(GOLD2)
            } else {
                None
            };
            card_face(
                p,
                gr,
                x.id,
                CardLook {
                    glow: glow_c,
                    angle: if x.exhausted { 0.16 } else { 0.0 },
                    dim: x.exhausted,
                    ribbon: x.temporary.then_some("TEMP"),
                    ..Default::default()
                },
            );
            fr.hits.push((gr, Hit::Gear(x.uid), false));
            fr.rects.insert(x.uid, gr);
        }
    }
    /// Trash and banished cards, side by side: the top card face up with the count on it. Click to look through them.
    /// A player's deck and trash (and banished cards, if any) as piles at the end of their base.
    pub(super) fn piles(&self, p: &Painter, g: &Game, pi: usize, r: Rect, fr: &mut Frame, k: f32) {
        let pl = &g.players[pi];
        let ch = (r.height() - 22.0).min(74.0 * k);
        let cw = ch / 1.4;
        let mut x = r.left() + 22.0;
        let cy = r.center().y;
        let deck = Rect::from_center_size(pos2(x + cw / 2.0, cy), vec2(cw, ch));
        pile(p, deck, pl.deck.len(), None, false);
        fr.tip(deck, format!("Deck: {} cards", pl.deck.len()));
        motion::anchor(motion::spot(motion::DECK, pi), deck);
        x += cw + 12.0 * k;
        for (j, cards) in [&pl.trash, &pl.banished].into_iter().enumerate() {
            if j == 1 && cards.is_empty() {
                continue;
            }
            let b = Btn::Pile(pi as u8, j as u8);
            let hov = self.cur_hover == Some(Hit::Btn(b));
            let cr = Rect::from_center_size(pos2(x + cw / 2.0, cy), vec2(cw, ch));
            pile(p, cr, cards.len(), cards.last().map(|c| c.id), hov);
            fr.tip(cr, format!("{}: {} cards", if j == 0 { "Trash" } else { "Banished" }, cards.len()));
            fr.hits.push((cr.expand(3.0), Hit::Btn(b), false));
            x += cw + 12.0 * k;
        }
    }
    /// The opponent across the table: their legend, their score, their champion if it's still in
    /// its zone, and their runes (turned sideways when spent).
    pub(super) fn player_bar(&self, p: &Painter, r: Rect, g: &Game, pi: usize, now: f64, fr: &mut Frame, k: f32) {
        let pl = &g.players[pi];
        let pr = Rect::from_min_size(r.min + vec2(14.0, 6.0), vec2(360.0 * k, r.height() - 10.0));
        let lh = pr.height() - 2.0;
        let c = pos2(pr.left() + 4.0 + lh / 2.8, pr.center().y);
        self.portrait(p, c, lh, g, pi, fr);
        let grad = (lh * 0.3).min(22.0);
        let gc = pos2(c.x + lh / 2.8 + 14.0 + grad, pr.center().y);
        let pulse = now - self.score_pulse.get(pi).copied().unwrap_or(-10.0);
        phone_board::score_gem(
            p,
            gc,
            grad,
            pl.points,
            g.victory(),
            OPP,
            if (0.0..0.8).contains(&pulse) { 1.0 - pulse as f32 / 0.8 } else { 0.0 },
        );
        motion::anchor(motion::spot(motion::SCORE, pi), Rect::from_center_size(gc, vec2(grad, grad) * 2.0));
        let tx = gc.x + grad + 14.0;
        let who = if self.mp.is_some() {
            self.foe_name()
        } else if self.goldfish.is_some() {
            "Goldfish".into()
        } else {
            def(pl.legend.id).short.to_string()
        };
        let nr = text_rot(
            p,
            pos2(tx, pr.center().y - 9.0 * k),
            Align2::LEFT_CENTER,
            &who,
            display(17.0 * k),
            mix(OPP, TXT, 0.35),
            0.0,
        );
        if rb_engine::ai::uses_xp(g, pi, false) {
            let br = xp_badge(p, pos2(nr.right() + 10.0, nr.center().y), pl.xp, k, false);
            fr.tip(br, xp_tip(pl.xp, false));
        }
        hud_icons(p, pos2(tx, pr.center().y + 13.0 * k), pl.hand.len(), k);
        fr.tip(
            Rect::from_min_max(pos2(tx, pr.center().y), pos2(pr.right(), pr.bottom())),
            format!("{} cards in hand", pl.hand.len()),
        );
        // the right side: the champion in its zone, then the runes
        let rr = Rect::from_min_max(pos2(r.max.x - 14.0 - 430.0 * k, pr.min.y), pos2(r.max.x - 14.0, pr.max.y));
        let mut right = rr.right();
        if let Some(ch) = &pl.champion {
            let cr = Rect::from_min_size(pos2(right - lh / 1.4, rr.top() + 1.0), vec2(lh / 1.4, lh));
            card_face(p, cr, ch.id, CardLook { ribbon: Some("CHAMPION"), ..Default::default() });
            fr.hits.push((cr, Hit::Peek(ch.id), false));
            right = cr.left() - 14.0;
        }
        rune_row(p, Rect::from_min_max(rr.min, pos2(right, rr.max.y)), &pl.runes, k, true);
    }
    /// You: your legend, score and runes.
    pub(super) fn player_panel(&self, p: &Painter, r: Rect, g: &Game, pi: usize, now: f64, fr: &mut Frame, k: f32) {
        let pl = &g.players[pi];
        let lh = (r.height() - 70.0 * k).min(118.0 * k);
        let c = pos2(r.left() + 12.0 + lh / 2.8, r.top() + 8.0 + lh / 2.0);
        self.portrait(p, c, lh, g, pi, fr);
        let grad = 26.0 * k;
        let tx = c.x + lh / 2.8 + 16.0;
        let gc = pos2(tx + grad, c.y + 10.0 * k);
        let pulse = now - self.score_pulse.get(pi).copied().unwrap_or(-10.0);
        phone_board::score_gem(
            p,
            gc,
            grad,
            pl.points,
            g.victory(),
            ME,
            if (0.0..0.8).contains(&pulse) { 1.0 - pulse as f32 / 0.8 } else { 0.0 },
        );
        motion::anchor(motion::spot(motion::SCORE, pi), Rect::from_center_size(gc, vec2(grad, grad) * 2.0));
        let me_lab = match g.ally(pi) {
            Some(a) if g.mode == rb_engine::game::Mode::Duo => format!("You, with {}", g.players[a].name),
            _ if g.out.get(pi).copied().unwrap_or(false) => "You (out)".to_string(),
            _ => def(pl.legend.id).short.to_string(),
        };
        text_rot(
            p,
            pos2(tx, r.top() + 22.0 * k),
            Align2::LEFT_CENTER,
            &clip_text(p, &me_lab, display(17.0 * k), r.right() - tx - 10.0),
            display(17.0 * k),
            mix(ME, TXT, 0.35),
            0.0,
        );
        if rb_engine::ai::uses_xp(g, pi, true) {
            let br = xp_badge(p, pos2(r.right() - 12.0, gc.y), pl.xp, k, true);
            fr.tip(br, xp_tip(pl.xp, true));
        }
        rune_row(
            p,
            Rect::from_min_max(
                pos2(r.left() + 10.0, r.bottom() - 52.0 * k),
                pos2(r.right() - 10.0, r.bottom() - 6.0 * k),
            ),
            &pl.runes,
            k,
            false,
        );
    }
    /// The legend as a small card (exhausted: turned and dimmed), centred on `c` and `h` tall.
    pub(super) fn portrait(&self, p: &Painter, c: Pos2, h: f32, g: &Game, pi: usize, fr: &mut Frame) {
        let (you, _) = self.seats();
        let l = &g.players[pi].legend;
        let usable = pi == you
            && self.screen != Screen::Replay
            && g.abilities_of(l.uid).iter().any(|e| g.ability_info(you, e).is_ok());
        let r = Rect::from_center_size(c, vec2(h / 1.4, h));
        let hov = self.cur_hover == Some(Hit::Legend(pi));
        card_face(
            p,
            r,
            l.id,
            CardLook {
                glow: if usable {
                    Some(OK)
                } else if hov {
                    Some(GOLD2)
                } else {
                    None
                },
                angle: if l.exhausted { 0.16 } else { 0.0 },
                dim: l.exhausted,
                ..Default::default()
            },
        );
        fr.hits.push((r, Hit::Legend(pi), false));
    }
    pub(super) fn draw_hand(&self, p: &Painter, area: Rect, g: &Game, now: f64, fr: &mut Frame, k: f32) {
        let (you, _) = self.seats();
        fr.hand_area = Some(area);
        let me = &g.players[you];
        let mut cards: Vec<(Card, Option<&'static str>)> = vec![];
        if let Some(c) = &me.champion {
            cards.push((c.clone(), Some("CHAMPION")));
        }
        for c in &me.hand {
            cards.push((c.clone(), None));
        }
        let ch = (area.height() - 22.0).min(196.0 * k);
        let cw = ch / 1.4;
        let n = cards.len() as f32;
        let spacing = (cw * 0.82).min((area.width() - cw - 20.0) / (n - 1.0).max(1.0));
        let total = spacing * (n - 1.0).max(0.0) + cw;
        let x0 = area.center().x - total / 2.0;
        let hover = match self.cur_hover {
            Some(Hit::Hand(u)) => Some(u),
            _ => None,
        };
        let mut order: Vec<usize> = (0..cards.len()).collect();
        if let Some(h) = hover {
            if let Some(i) = cards.iter().position(|c| c.0.uid == h) {
                order.retain(|x| *x != i);
                order.push(i);
            }
        }
        let sel_uid = if let Sel::Card { card, from_hidden: None, .. } = &self.sel { Some(card.uid) } else { None };
        let discard_mode = matches!(&self.sel, Sel::Card { mode: Mode::Discard, .. });
        for i in order {
            let (c, rib) = &cards[i];
            let off = i as f32 - (n - 1.0) / 2.0;
            let base_c =
                pos2(x0 + cw / 2.0 + i as f32 * spacing, area.bottom() - ch / 2.0 - 16.0 + off.abs().powf(1.5) * 1.6);
            let hov = hover == Some(c.uid);
            let sel = sel_uid == Some(c.uid);
            let lift = if hov || sel { 1.0 } else { 0.0 };
            let ang = if hov || sel { 0.0 } else { off * 0.035 };
            let scale = 1.0 + 0.32 * lift;
            let center = base_c - vec2(0.0, lift * (ch * 0.32 + 10.0));
            let r0 = Rect::from_center_size(center, vec2(cw, ch) * scale);
            let key = motion::uid(c.uid);
            // a drawn card comes off the deck
            let r = motion::place_from(key, r0, motion::anchor_at(motion::spot(motion::DECK, you)));
            let ang = motion::tilt(key, ang);
            let info = g.play_info(you, c, None);
            let can = info.ok;
            let hidecan = !can && g.hide_info(you, c).is_ok();
            let pick = discard_mode
                && matches!(&self.sel, Sel::Card { info, card, .. } if info.discard_opts.contains(&c.uid) && card.uid != c.uid);
            let glow_c = if sel {
                Some(GOLD2)
            } else if pick {
                Some(WARN)
            } else if can {
                Some(OK)
            } else if hidecan {
                Some(HIDE)
            } else {
                None
            };
            let cost = g.base_cost(you, c.id, false, false).energy;
            // a card being dragged is under the pointer, not here (unless it's aiming at a target)
            if self.drag == Some(Hit::Hand(c.uid)) && !matches!(&self.sel, Sel::Card { mode: Mode::Tg | Mode::Sac, .. })
            {
                continue;
            }
            card_face(
                p,
                r,
                c.id,
                CardLook {
                    glow: glow_c,
                    angle: ang,
                    cost: Some(cost),
                    cheaper: cost < def(c.id).energy,
                    ribbon: *rib,
                    dim: discard_mode && !pick && !sel,
                    ..Default::default()
                },
            );
            // hit rect: the unlifted card body for stability, enlarged when hovered (with a finger,
            // only when selected: a finger on the hand keeps every card's slot, so it can slide along)
            let slot = Rect::from_center_size(base_c, vec2(spacing.min(cw), ch));
            let hr = if sel || (hov && !super::phone::touch()) { r0 } else { slot };
            fr.hits.push((hr, Hit::Hand(c.uid), false));
            let _ = now;
        }
        if cards.is_empty() {
            text_rot(p, area.center(), Align2::CENTER_CENTER, "No cards in hand", body(15.0), DIM, 0.0);
        }
    }

    pub(super) fn draw_side(&self, ctx: &egui::Context, p: &Painter, side: Rect, g: &Game, now: f64, fr: &mut Frame) {
        let (you, foe) = self.seats();
        let _ = ctx;
        // the rail beside the table: the same cloth, in shadow
        mat(p, side);
        p.rect_filled(side, 0.0, alpha(Color32::BLACK, 0.38));
        grad_rr(
            p,
            Rect::from_min_size(side.min, vec2(14.0, side.height())),
            0.0,
            0.0,
            alpha(Color32::BLACK, 0.5),
            alpha(Color32::BLACK, 0.5),
        );
        p.line_segment(
            [side.left_top(), side.left_bottom()],
            Stroke::new(1.0, alpha(Color32::from_rgb(230, 220, 200), 0.08)),
        );
        let pad = 16.0;
        // inspector
        let ins = self.inspect_target(g);
        // (a strip above for the sound button, so it never sits on the card's Might)
        let cr = Rect::from_min_size(
            side.min + vec2(pad, pad + 22.0),
            vec2(side.width() - pad * 2.0, (side.height() * 0.5).clamp(260.0, 470.0)),
        );
        let used = match ins {
            Some((id, uid)) => {
                let lv = uid.and_then(|u| live_of(g, u));
                card_reader(p, cr, id, lv.as_ref())
            }
            None => {
                let er = Rect::from_min_size(cr.min, vec2(cr.width(), 120.0));
                outline_rr(p, er, 10.0, 0.0, Stroke::new(1.0, alpha(Color32::from_rgb(230, 220, 200), 0.14)));
                p.text(er.center(), Align2::CENTER_CENTER, "Hover a card", body(14.0), DIM);
                120.0
            }
        };
        self.sound_widget(p, pos2(side.right() - 8.0, side.top() + 8.0), false, fr);
        let mut y = cr.top() + used + 12.0;
        // selection details & buttons
        let btn = |fr: &mut Frame,
                   y: &mut f32,
                   label: &str,
                   b: Btn,
                   look: (Color32, Color32),
                   txt: Color32,
                   enabled: bool| {
            let r = Rect::from_min_size(pos2(side.left() + pad, *y), vec2(side.width() - pad * 2.0, 34.0));
            button_look(p, r, label, look, txt, self.cur_hover == Some(Hit::Btn(b)), enabled, 0.0);
            if enabled {
                fr.hits.push((r, Hit::Btn(b), false));
            }
            *y += 40.0;
        };
        let status = |y: &mut f32, s: &str, c: Color32| {
            let h = text_wrap(
                p,
                pos2(side.left() + pad, *y),
                side.width() - pad * 2.0,
                s,
                body(13.5),
                c,
                0.0,
                side.center(),
            );
            *y += h + 8.0;
        };
        match &self.sel {
            Sel::Card { card, info, hide, p: pr, mode, from_hidden, .. } => {
                let msg = if !info.ok {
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
                            Mode::Loc => "Pick your base or a battlefield".into(),
                            Mode::HideBf => "Pick a battlefield to hide it at".into(),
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
                status(&mut y, &msg.0, msg.1);
                if info.ok && info.can_accel && from_hidden.is_none() {
                    btn(
                        fr,
                        &mut y,
                        &format!("{}Accelerate", if pr.accelerate { "✓ " } else { "" }),
                        Btn::Accel,
                        if pr.accelerate { selected() } else { slate() },
                        TXT,
                        true,
                    );
                }
                if info.ok && info.can_discount && !info.must_discount {
                    btn(
                        fr,
                        &mut y,
                        &format!(
                            "{}{}",
                            if pr.discount { "✓ " } else { "" },
                            info.extra_label.clone().unwrap_or_else(|| {
                                let pm = &def(card.id).script.play;
                                if pm.paid_discount > 0 {
                                    format!("Discard {} for −{} cost", pm.discard_extra, pm.paid_discount)
                                } else {
                                    format!("Discard {} (additional cost)", pm.discard_extra)
                                }
                            })
                        ),
                        Btn::Disc,
                        if pr.discount { selected() } else { slate() },
                        TXT,
                        true,
                    );
                }
                if info.ok && matches!(mode, Mode::Ready | Mode::Loc) {
                    btn(
                        fr,
                        &mut y,
                        if *mode == Mode::Loc {
                            "Play to base"
                        } else if from_hidden.is_some() {
                            "Play from hiding"
                        } else {
                            "Play"
                        },
                        Btn::Play,
                        accent(),
                        Color32::from_rgb(3, 33, 14),
                        true,
                    );
                }
                if hide.is_ok() && *mode != Mode::HideBf {
                    btn(fr, &mut y, "Hide", Btn::Hide, slate(), HIDE, true);
                }
                btn(fr, &mut y, "Cancel", Btn::Cancel, slate(), DIM, true);
            }
            Sel::Units(us) => {
                let tot: i32 = us.iter().filter_map(|u| g.unit(*u)).map(|u| g.might(u)).sum();
                status(
                    &mut y,
                    &format!(
                        "{} unit{} · {tot} Might · pick a battlefield",
                        us.len(),
                        if us.len() > 1 { "s" } else { "" }
                    ),
                    WARN,
                );
                if us.len() == 1 {
                    for (i, e) in g.abilities_of(us[0]).into_iter().enumerate() {
                        let ok = g.ability_info(you, &e).is_ok();
                        fr.abil.push(e.clone());
                        let _ = i;
                        btn(
                            fr,
                            &mut y,
                            &ab_label(&e),
                            Btn::Ab(fr.abil.len() - 1),
                            if ok { accent() } else { slate() },
                            TXT,
                            ok,
                        );
                    }
                }
                btn(fr, &mut y, "Cancel", Btn::Cancel, slate(), DIM, true);
            }
            Sel::Ability { tg, .. } => {
                status(&mut y, &tg.prompt, WARN);
                btn(fr, &mut y, "Cancel", Btn::Cancel, slate(), DIM, true);
            }
            Sel::Inspect(_, Some(uid)) => {
                let es = g.abilities_of(*uid);
                if g.obj(*uid).is_some_and(|o| o.1 == you) {
                    for e in es {
                        let ok = g.ability_info(you, &e);
                        let lab = ab_label(&e);
                        fr.abil.push(e.clone());
                        btn(
                            fr,
                            &mut y,
                            &lab,
                            Btn::Ab(fr.abil.len() - 1),
                            if ok.is_ok() { accent() } else { slate() },
                            TXT,
                            ok.is_ok(),
                        );
                        if let Err(m) = ok {
                            status(&mut y, &m, DIM);
                        }
                    }
                }
            }
            _ => {
                let thinking = if g.players.len() > 2 {
                    let w = g.pending_req().map(|r| r.player()).or(g.priority).unwrap_or(g.active);
                    format!("{} is thinking…", g.players[w].name)
                } else {
                    format!("{} is thinking…", self.foe_name())
                };
                let hint = if g.winner.is_some() {
                    ""
                } else if g.has_priority(you) && !g.chain.is_empty() {
                    if self.should_stop(g) {
                        "Respond or pass"
                    } else {
                        "Passing…"
                    }
                } else if g.has_priority(you) && g.showdown.is_some() {
                    if self.should_stop(g) {
                        "Showdown: play or pass"
                    } else {
                        "Passing…"
                    }
                } else if g.is_open_main(you) {
                    "Your turn"
                } else if g.priority == Some(foe) {
                    if self.mp.is_some() {
                        thinking.as_str()
                    } else {
                        "Opponent is thinking…"
                    }
                } else {
                    ""
                };
                status(&mut y, hint, DIM);
            }
        }
        // chain
        if !g.chain.is_empty() {
            y += 4.0;
            label(p, pos2(side.left() + pad, y + 8.0), Align2::LEFT_CENTER, "Chain", 10.0, GOLD2);
            y += 22.0;
            for (j, it) in g.chain.iter().enumerate().rev() {
                let top = j + 1 == g.chain.len();
                let tn0 = if it.targets.is_empty() {
                    String::new()
                } else {
                    format!(" → {}", it.targets.iter().map(|t| g.name_of(*t)).collect::<Vec<_>>().join(", "))
                };
                let gh =
                    p.layout(format!("{}{tn0}", it.name), bold(12.5), TXT, side.width() - pad * 2.0 - 20.0).size().y;
                let r = Rect::from_min_size(pos2(side.left() + pad, y), vec2(side.width() - pad * 2.0, 30.0 + gh));
                p.rect_filled(r, 2.0, Color32::from_rgb(21, 23, 26));
                p.rect_stroke(r, 2.0, Stroke::new(1.0, if top { GOLD } else { LINE }), egui::StrokeKind::Inside);
                p.rect_filled(
                    Rect::from_min_size(r.min + vec2(1.0, 1.0), vec2(3.0, r.height() - 2.0)),
                    0.0,
                    if it.pi == you { ME } else { OPP },
                );
                let who = if it.pi == you { "You" } else { "Opponent" };
                p.text(
                    r.left_top() + vec2(10.0, 7.0),
                    Align2::LEFT_TOP,
                    format!("{who}{}", if it.is_trigger() { " · trigger" } else { "" }),
                    body(11.0),
                    if it.pi == you { ME } else { OPP },
                );
                let tn = if it.targets.is_empty() {
                    String::new()
                } else {
                    format!(" → {}", it.targets.iter().map(|t| g.name_of(*t)).collect::<Vec<_>>().join(", "))
                };
                let gal = p.layout(format!("{}{tn}", it.name), bold(12.5), TXT, r.width() - 20.0);
                p.galley(r.left_top() + vec2(10.0, 22.0), gal, TXT);
                fr.hits.push((r, Hit::Chain(j), false));
                y += r.height() + 6.0;
                if y > side.bottom() - 220.0 {
                    break;
                }
            }
        }
        // main button: orange whenever the next move is yours
        let mb =
            Rect::from_min_size(pos2(side.left() + pad, side.bottom() - 150.0), vec2(side.width() - pad * 2.0, 64.0));
        // what just happened: newest at the bottom, just above the button, fading with age
        {
            let floor = mb.top() - 14.0;
            let mut fy = floor;
            let w = side.width() - pad * 2.0;
            let items: Vec<&Toast> = self.toasts.iter().rev().collect();
            let mut drawn = 0;
            for t in items {
                let age = (now - t.t0) as f32;
                let a = if age < 0.2 {
                    age / 0.2
                } else if age > 7.0 {
                    ((9.0 - age) / 2.0).max(0.0)
                } else {
                    1.0
                };
                // lines about a card lead with its thumbnail; hover it to see the card
                let th = 40.0;
                let tw = th * 0.72;
                let tx = if t.card.is_some() { 14.0 + tw + 8.0 } else { 14.0 };
                let gal = p.layout(t.text.clone(), body(13.0), TXT, w - tx - 8.0);
                let h = if t.card.is_some() { gal.size().y.max(th) + 12.0 } else { gal.size().y + 14.0 };
                if fy - h < y + 18.0 {
                    break;
                }
                fy -= h;
                let r = Rect::from_min_size(pos2(side.left() + pad, fy), vec2(w, h));
                let peek = t.card.map(Hit::Peek);
                let hot = peek.is_some() && self.cur_hover == peek;
                p.rect_filled(
                    r,
                    2.0,
                    alpha(if hot { Color32::from_rgb(29, 31, 36) } else { Color32::from_rgb(19, 21, 24) }, 0.95 * a),
                );
                p.rect_filled(Rect::from_min_size(r.min, vec2(3.0, h)), 0.0, alpha(t.color, a));
                if let Some(c) = t.card {
                    thumb(p, Rect::from_min_size(r.min + vec2(12.0, (h - th) / 2.0), vec2(tw, th)), c, hot);
                }
                if let Some(hp) = peek {
                    fr.hits.push((r, hp, false));
                }
                p.galley(r.min + vec2(tx, (h - gal.size().y) / 2.0), gal, alpha(TXT, a));
                fy -= 6.0;
                drawn += 1;
            }
            if drawn > 0 {
                label(p, pos2(side.left() + pad, fy - 10.0), Align2::LEFT_CENTER, "Recent", 10.0, DIM);
            }
        }
        let (label, look, txtc, enabled, pulse) =
            if g.winner.is_some() || g.phase == Phase::Mulligan || g.pending.is_some() {
                ("…".to_string(), slate(), DIM, false, 0.0)
            } else if g.has_priority(you) && (!g.chain.is_empty() || g.showdown.is_some()) {
                ("PASS".into(), accent(), ON_ACCENT, true, 0.0)
            } else if g.is_open_main(you) {
                let idle = !self.human_has_options(g) && g.movable_units(you).is_empty();
                (
                    "END TURN".into(),
                    accent(),
                    ON_ACCENT,
                    true,
                    if idle { 0.45 + 0.35 * (now as f32 * 2.0).sin() } else { 0.0 },
                )
            } else {
                (if g.active == you { "WAIT".into() } else { "OPPONENT'S TURN".into() }, slate(), DIM, false, 0.0)
            };
        button_look(p, mb, &label, look, txtc, self.cur_hover == Some(Hit::Btn(Btn::Main)), enabled, pulse);
        if enabled {
            fr.hits.push((mb, Hit::Btn(Btn::Main), false));
        }
        fr.tip(mb, "Space / Enter");
        let bw = (side.width() - pad * 2.0 - 16.0) / 3.0;
        let unread = self.mp.as_ref().map_or(0, |m| m.unread);
        let chat = if unread > 0 { format!("Chat ({unread})") } else { "Chat".into() };
        let armed = self.mp.as_ref().is_some_and(|m| m.leave_armed);
        let t_armed = self.table.as_ref().is_some_and(|t| t.concede_armed);
        let out = g.out.get(you).copied().unwrap_or(false) || g.winner.is_some();
        let row: Vec<(&str, Btn)> = if self.table_game() {
            vec![
                ("Log", Btn::Log),
                (
                    if out {
                        "Rules"
                    } else if t_armed {
                        "Sure?"
                    } else {
                        "Concede"
                    },
                    if out { Btn::Help } else { Btn::Concede },
                ),
                ("Menu", Btn::Menu),
            ]
        } else if self.mp.is_some() {
            vec![("Log", Btn::Log), (&chat, Btn::Chat), (if armed { "Sure?" } else { "Concede" }, Btn::Concede)]
        } else {
            vec![("Log", Btn::Log), ("Rules", Btn::Help), ("Menu", Btn::Menu)]
        };
        // hosting a table: a friend who's gone can be handed to the AI
        if self.table_game() && self.table.as_ref().and_then(|t| t.net.as_ref()).is_some_and(|n| n.hosting()) {
            let away: Vec<(usize, String)> = self
                .table
                .as_ref()
                .map(|t| {
                    t.seats
                        .iter()
                        .enumerate()
                        .filter_map(|(i, x)| match &x.who {
                            table_ui::Who::Friend { name, connected: false, .. } => Some((i, name.clone())),
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default();
            for (j, (i, name)) in away.iter().enumerate() {
                let r = Rect::from_min_size(
                    pos2(side.left() + pad, side.bottom() - 100.0 - j as f32 * 42.0),
                    vec2(side.width() - pad * 2.0, 34.0),
                );
                let b = Btn::TblToAi(*i as u8);
                button_look(
                    p,
                    r,
                    &format!("{name} is away: let the AI play"),
                    red(),
                    Color32::WHITE,
                    self.cur_hover == Some(Hit::Btn(b)),
                    true,
                    0.0,
                );
                fr.hits.push((r, Hit::Btn(b), false));
            }
        }
        for (j, (lab, b)) in row.iter().enumerate() {
            let r = Rect::from_min_size(
                pos2(side.left() + pad + j as f32 * (bw + 8.0), side.bottom() - 56.0),
                vec2(bw, 34.0),
            );
            button_look(p, r, lab, slate(), TXT, self.cur_hover == Some(Hit::Btn(*b)), true, 0.0);
            fr.hits.push((r, Hit::Btn(*b), false));
        }
    }
    /// The hovered (or selected) card and, when it's a unit or gear on the board, its object id.
    pub(super) fn inspect_target(&self, g: &Game) -> Option<(Cid, Option<u32>)> {
        let reveal = self.screen == Screen::Replay && self.viewer.as_ref().is_some_and(|v| v.reveal);
        if let Some(h) = self.cur_hover {
            if let Some(id) = self.hit_card(g, h, reveal) {
                return Some((
                    id,
                    match h {
                        Hit::Unit(u) | Hit::Gear(u) => Some(u),
                        _ => None,
                    },
                ));
            }
        }
        match &self.sel {
            Sel::Card { card, .. } => Some((card.id, None)),
            Sel::Inspect(id, u) => Some((*id, *u)),
            Sel::Units(v) if v.len() == 1 => g.unit(v[0]).map(|u| (u.id, Some(u.uid))),
            _ => None,
        }
    }

    /// One chip per deck source ("✓ Piltover Archive · 96", "✗ riftdecks.com"), details on hover,
    /// and a Copy button for a source test. Returns the y below them.
    pub(super) fn source_chips(
        &self,
        p: &Painter,
        left: f32,
        mut y: f32,
        right: f32,
        rep: &[crate::webdecks::SourceReport],
        copy: Option<Btn>,
        fr: &mut Frame,
    ) -> f32 {
        let mut x = left;
        for sr in rep {
            let lab = if sr.ok { format!("✓ {} · {}", sr.name, sr.decks) } else { format!("✗ {}", sr.name) };
            let cw = p.layout_no_wrap(lab.clone(), bold(11.5), TXT).size().x + 18.0;
            if x + cw > right && x > left {
                x = left;
                y += 26.0;
            }
            let cr = Rect::from_min_size(pos2(x, y), vec2(cw, 22.0));
            let c = if sr.ok { OK } else { WARN };
            p.rect_filled(cr, 11.0, alpha(c, 0.12));
            p.rect_stroke(cr, 11.0, Stroke::new(1.0, alpha(c, 0.6)), egui::StrokeKind::Inside);
            p.text(cr.center(), Align2::CENTER_CENTER, &lab, bold(11.5), c);
            fr.tip(
                cr,
                format!(
                    "{}{}",
                    crate::webdecks::source_line(sr),
                    if sr.detail.is_empty() {
                        String::new()
                    } else {
                        format!("\n\n{}", sr.detail.iter().take(4).cloned().collect::<Vec<_>>().join("\n"))
                    }
                ),
            );
            x += cw + 6.0;
        }
        if let Some(b) = copy {
            if x + 64.0 > right {
                x = left;
                y += 26.0;
            }
            let cb = Rect::from_min_size(pos2(x, y), vec2(64.0, 22.0));
            button_look(p, cb, "COPY", slate(), TXT, self.cur_hover == Some(Hit::Btn(b)), true, 0.0);
            fr.hits.push((cb, Hit::Btn(b), false));
            fr.tip(cb, "Copy the test report");
        }
        if rep.is_empty() && copy.is_none() {
            y
        } else {
            y + 28.0
        }
    }

    // ------------------------------------------------------------------ modals
    pub(super) fn modal_frame(
        &self,
        p: &Painter,
        full: Rect,
        w: f32,
        h: f32,
        title: &str,
        sub: &str,
        fr: &mut Frame,
    ) -> Rect {
        p.rect_filled(full, 0.0, alpha(Color32::BLACK, 0.62));
        fr.hits.push((Rect::NOTHING, Hit::Btn(Btn::Cancel), true)); // marks a modal: only modal hits count
        let r = Rect::from_center_size(full.center(), vec2(w.min(full.width() - 40.0), h.min(full.height() - 40.0)));
        frame(p, r, true);
        text_rot(p, r.left_top() + vec2(28.0, 34.0), Align2::LEFT_CENTER, title, display(22.0), GOLD2, 0.0);
        if !sub.is_empty() {
            text_wrap(p, r.left_top() + vec2(28.0, 58.0), r.width() - 56.0, sub, body(14.0), DIM, 0.0, r.center());
        }
        r
    }
    pub(super) fn modal_btn(
        &self,
        p: &Painter,
        r: Rect,
        label: &str,
        b: Btn,
        look: (Color32, Color32),
        enabled: bool,
        fr: &mut Frame,
    ) {
        button_look(
            p,
            r,
            label,
            look,
            if look == accent() || look == accent() { Color32::from_rgb(20, 24, 8) } else { TXT },
            self.cur_hover == Some(Hit::Btn(b)),
            enabled,
            0.0,
        );
        if enabled {
            fr.hits.push((r, Hit::Btn(b), true));
        }
    }
    pub(super) fn draw_game_over(&self, p: &Painter, full: Rect, g: &Game, now: f64, fr: &mut Frame) {
        let (you, foe) = self.seats();
        p.rect_filled(full, 0.0, alpha(Color32::BLACK, 0.72));
        fr.hits.push((Rect::NOTHING, Hit::Btn(Btn::Cancel), true));
        let win = g.winner == Some(you);
        // a phone: smaller words, the buttons one under another
        let ph = self.form.phone();
        let c = if ph { pos2(full.center().x, full.center().y - 60.0) } else { full.center() };
        let pulse = 0.85 + 0.15 * (now as f32 * 2.0).sin();
        // solid band so board text never shows through the title
        let band = if ph {
            Rect::from_min_max(pos2(full.left(), c.y - 130.0), pos2(full.right(), c.y + 230.0))
        } else {
            Rect::from_min_max(pos2(full.left(), c.y - 170.0), pos2(full.right(), c.y + 130.0))
        };
        p.rect_filled(band, 0.0, alpha(BG0, 0.94));
        for y in [band.top(), band.bottom()] {
            p.line_segment([pos2(band.left(), y), pos2(band.right(), y)], Stroke::new(1.0, alpha(GOLD_DK, 0.8)));
        }
        text_rot(
            p,
            c - vec2(0.0, 80.0),
            Align2::CENTER_CENTER,
            if win { "VICTORY" } else { "DEFEAT" },
            display(if ph { 52.0 } else { 110.0 } * pulse.max(0.95)),
            if win { GOLD2 } else { OPP },
            0.0,
        );
        text_rot(
            p,
            c,
            Align2::CENTER_CENTER,
            &format!(
                "{} · {}–{} · {} turn{}",
                g.win_reason,
                g.players[you].points,
                g.players[foe].points,
                g.turn_num,
                if g.turn_num == 1 { "" } else { "s" }
            ),
            body(17.0),
            DIM,
            0.0,
        );
        let bw = (full.width() - 40.0).min(300.0);
        let (r1, r2) = if ph {
            (
                Rect::from_center_size(c + vec2(0.0, 84.0), vec2(bw, 48.0)),
                Rect::from_center_size(c + vec2(0.0, 140.0), vec2(bw, 48.0)),
            )
        } else {
            (
                Rect::from_center_size(c + vec2(-130.0, 80.0), vec2(230.0, 56.0)),
                Rect::from_center_size(c + vec2(130.0, 80.0), vec2(230.0, 56.0)),
            )
        };
        if self.table_game() {
            let w = g.winner.unwrap_or(0);
            let won = g.same_team(w, you);
            let title = if won {
                if g.mode == rb_engine::game::Mode::Duo {
                    "YOUR TEAM WINS"
                } else {
                    "VICTORY"
                }
            } else {
                "DEFEAT"
            };
            // (the title above said VICTORY/DEFEAT already for 1v1; redo it for tables)
            p.rect_filled(Rect::from_min_max(pos2(full.left(), c.y - 150.0), pos2(full.right(), c.y - 15.0)), 0.0, BG0);
            text_rot(
                p,
                c - vec2(0.0, 80.0),
                Align2::CENTER_CENTER,
                title,
                display(if ph { 44.0 } else { 96.0 } * pulse.max(0.95)),
                if won { GOLD2 } else { OPP },
                0.0,
            );
            let who = match g.ally(w) {
                Some(a) if g.mode == rb_engine::game::Mode::Duo => {
                    format!("{} & {}", g.players[w].name, g.players[a].name)
                }
                _ => g.players[w].name.clone(),
            };
            let mut order: Vec<usize> = (0..g.players.len()).collect();
            order.sort_by_key(|&q| -g.players[q].points);
            let line = order
                .iter()
                .map(|&q| {
                    format!(
                        "{} {}",
                        if q == you { "You".into() } else { g.players[q].name.clone() },
                        g.players[q].points
                    )
                })
                .collect::<Vec<_>>()
                .join(" · ");
            text_rot(
                p,
                c - vec2(0.0, 18.0),
                Align2::CENTER_CENTER,
                &format!("{who}: {} · {} turn{}", g.win_reason, g.turn_num, if g.turn_num == 1 { "" } else { "s" }),
                body(17.0),
                DIM,
                0.0,
            );
            text_rot(p, c + vec2(0.0, 18.0), Align2::CENTER_CENTER, &line, bold(16.0), GOLD2, 0.0);
            let guest = self.table.as_ref().and_then(|t| t.net.as_ref()).is_some_and(|n| !n.hosting());
            self.modal_btn(
                p,
                r1,
                if guest { "BACK TO THE TABLE" } else { "TABLE · PLAY AGAIN" },
                Btn::TblAgain,
                accent(),
                true,
                fr,
            );
            self.modal_btn(p, r2, "Menu", Btn::ToMenu, slate(), true, fr);
            return;
        }
        let foe_name = self.foe_name();
        if self.mp.is_some() {
            let leave = if self.mp.as_ref().is_some_and(|m| m.leave_armed) { "Leave? Click again" } else { "Leave" };
            match self.mtch.as_ref() {
                Some(m) if m.bo3 && !m.decided() => {
                    text_rot(
                        p,
                        c + vec2(0.0, 30.0),
                        Align2::CENTER_CENTER,
                        &format!("Best of 3 · You {} – {} {foe_name}", m.wins[you], m.wins[foe]),
                        bold(18.0),
                        GOLD2,
                        0.0,
                    );
                    let side = !m.decks[you].side.is_empty();
                    self.modal_btn(
                        p,
                        r1,
                        if side { "SIDEBOARD & NEXT GAME" } else { "NEXT GAME" },
                        Btn::NextGame,
                        accent(),
                        true,
                        fr,
                    );
                }
                Some(m) => {
                    if m.bo3 {
                        let won = m.wins[you] > m.wins[foe];
                        text_rot(
                            p,
                            c + vec2(0.0, 30.0),
                            Align2::CENTER_CENTER,
                            &format!(
                                "{} the match {}–{}",
                                if won { "You win".to_string() } else { format!("{foe_name} wins") },
                                m.wins[you].max(m.wins[foe]),
                                m.wins[you].min(m.wins[foe])
                            ),
                            bold(18.0),
                            if won { GOLD2 } else { OPP },
                            0.0,
                        );
                    }
                    self.modal_btn(p, r1, "BACK TO LOBBY", Btn::MpLobby, accent(), true, fr);
                }
                None => {}
            }
            self.modal_btn(p, r2, leave, Btn::MpLeave, slate(), true, fr);
            return;
        }
        if let Some(gfi) = &self.goldfish {
            let t = Self::your_turn(g, you);
            let avg = self
                .speed_of(gfi.lib)
                .and_then(|s| s.avg)
                .map_or(String::new(), |a| format!(" · the speed test averages {a:.1}"));
            if win {
                text_rot(
                    p,
                    c + vec2(0.0, 30.0),
                    Align2::CENTER_CENTER,
                    &format!("Won on your turn {t} going {}{avg}", if gfi.first { "first" } else { "second" }),
                    bold(18.0),
                    GOLD2,
                    0.0,
                );
            }
            let w = 214.0;
            let rs = if ph {
                [0.0f32, 1.0, 2.0].map(|k| Rect::from_center_size(c + vec2(0.0, 84.0 + k * 56.0), vec2(bw, 48.0)))
            } else {
                [-1.0f32, 0.0, 1.0].map(|k| Rect::from_center_size(c + vec2(k * (w + 16.0), 80.0), vec2(w, 56.0)))
            };
            self.modal_btn(
                p,
                rs[0],
                "AGAIN · GO FIRST",
                Btn::Goldfish(0),
                if gfi.first { accent() } else { slate() },
                true,
                fr,
            );
            self.modal_btn(
                p,
                rs[1],
                "AGAIN · GO SECOND",
                Btn::Goldfish(1),
                if gfi.first { slate() } else { accent() },
                true,
                fr,
            );
            self.modal_btn(p, rs[2], "Back to the deck", Btn::GoldfishDone, slate(), true, fr);
            return;
        }
        if let Some(m) = self.mtch.as_ref().filter(|m| m.league.is_some()) {
            let opp = m.league.clone().unwrap_or_default();
            let (a, b) = (m.wins[you], m.wins[foe]);
            if !m.decided() {
                text_rot(
                    p,
                    c + vec2(0.0, 30.0),
                    Align2::CENTER_CENTER,
                    &format!("Sealed League · You {a} – {b} {opp}"),
                    bold(18.0),
                    GOLD2,
                    0.0,
                );
                self.modal_btn(p, r1, "NEXT GAME", Btn::NextGame, accent(), true, fr);
                self.modal_btn(p, r2, "Rebuild First", Btn::MatchQuit, slate(), true, fr);
            } else {
                let won = a > b;
                text_rot(
                    p,
                    c + vec2(0.0, 30.0),
                    Align2::CENTER_CENTER,
                    &format!(
                        "{} the match {}–{} · {}",
                        if won { "You win" } else { "You lose" },
                        a.max(b),
                        a.min(b),
                        if won { "two prize packs" } else { "one prize pack" }
                    ),
                    bold(18.0),
                    if won { GOLD2 } else { OPP },
                    0.0,
                );
                self.modal_btn(p, r1, "TO THE LEAGUE", Btn::NextGame, accent(), true, fr);
            }
            return;
        }
        match self.mtch.as_ref().filter(|m| m.bo3) {
            Some(m) if !m.decided() => {
                text_rot(
                    p,
                    c + vec2(0.0, 30.0),
                    Align2::CENTER_CENTER,
                    &format!("Best of 3 · You {} – {} AI", m.wins[you], m.wins[foe]),
                    bold(18.0),
                    GOLD2,
                    0.0,
                );
                let side = !m.decks[you].side.is_empty();
                self.modal_btn(
                    p,
                    r1,
                    if side { "SIDEBOARD & NEXT GAME" } else { "NEXT GAME" },
                    Btn::NextGame,
                    accent(),
                    true,
                    fr,
                );
                self.modal_btn(p, r2, "Quit Match", Btn::MatchQuit, slate(), true, fr);
            }
            Some(m) => {
                let won = m.wins[you] > m.wins[foe];
                text_rot(
                    p,
                    c + vec2(0.0, 30.0),
                    Align2::CENTER_CENTER,
                    &format!(
                        "{} the match {}–{}",
                        if won { "You win" } else { "The AI wins" },
                        m.wins[you].max(m.wins[foe]),
                        m.wins[you].min(m.wins[foe])
                    ),
                    bold(18.0),
                    if won { GOLD2 } else { OPP },
                    0.0,
                );
                self.modal_btn(p, r1, "NEW MATCH", Btn::Again, accent(), true, fr);
                self.modal_btn(p, r2, "Change Deck", Btn::ToMenu, slate(), true, fr);
            }
            None => {
                self.modal_btn(p, r1, "PLAY AGAIN", Btn::Again, accent(), true, fr);
                self.modal_btn(p, r2, "Change Deck", Btn::ToMenu, slate(), true, fr);
            }
        }
    }
    /// The card under the mouse in an overlay, big.
    pub(super) fn overlay_preview(&self, p: &Painter, r: Rect) {
        match self.cur_hover {
            Some(Hit::Peek(c)) => {
                card_reader(p, Rect::from_min_size(r.min, vec2(r.width().max(240.0), r.height())), c, None);
            }
            _ => {
                let er = Rect::from_min_size(r.min, vec2(r.width(), 110.0));
                p.rect_stroke(er, 6.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
                p.text(er.center(), Align2::CENTER_CENTER, "Hover a card", body(14.0), DIM);
            }
        }
    }
    /// Look through either player's trash or banished cards, newest first.
    pub(super) fn draw_pile(&self, p: &Painter, full: Rect, g: &Game, pi: usize, kind: u8, fr: &mut Frame) {
        let (you, foe) = self.seats();
        let whose = |q: usize| if q == you { "Your" } else { "Opponent's" };
        let zone = |q: usize, k: u8| if k == 0 { &g.players[q].trash } else { &g.players[q].banished };
        let r = self.modal_frame(
            p,
            full,
            1120.0,
            full.height() - 80.0,
            &format!("{} {}", whose(pi), if kind == 0 { "trash" } else { "banished cards" }),
            "Newest first",
            fr,
        );
        self.modal_btn(
            p,
            Rect::from_min_size(pos2(r.right() - 188.0, r.bottom() - 62.0), vec2(160.0, 42.0)),
            "Close",
            Btn::CloseOverlay,
            slate(),
            true,
            fr,
        );
        let pw = (r.height() - 200.0).min(420.0) / 1.4;
        // tabs: the four piles
        let tw = ((r.width() - pw - 104.0) - 3.0 * 8.0) / 4.0;
        for (j, (q, k)) in [(you, 0u8), (you, 1), (foe, 0), (foe, 1)].into_iter().enumerate() {
            let b = Btn::Pile(q as u8, k);
            let tr = Rect::from_min_size(pos2(r.left() + 28.0 + j as f32 * (tw + 8.0), r.top() + 84.0), vec2(tw, 34.0));
            let lab = format!(
                "{} {} ({})",
                if q == you { "Your" } else { "Opp." },
                if k == 0 { "trash" } else { "banished" },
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
            Rect::from_min_max(pos2(r.left() + 28.0, r.top() + 134.0), pos2(r.right() - pw - 76.0, r.bottom() - 76.0));
        self.overlay_preview(p, Rect::from_min_size(pos2(r.right() - pw - 28.0, grid.top()), vec2(pw, pw * 1.4)));
        let cards = zone(pi, kind);
        if cards.is_empty() {
            text_rot(p, grid.center(), Align2::CENTER_CENTER, "Nothing here yet.", body(15.0), DIM, 0.0);
            return;
        }
        let gap = 12.0;
        let cw = 116.0;
        let ch = cw * 1.4;
        let cols = ((grid.width() + gap) / (cw + gap)).floor().max(1.0) as usize;
        let rows = cards.len().div_ceil(cols);
        let max_off = (rows as f32 * (ch + gap) - gap - grid.height()).max(0.0);
        self.scroll_max.set(max_off);
        let off = self.log_scroll.min(max_off);
        let pc = p.with_clip_rect(grid);
        for (i, c) in cards.iter().rev().enumerate() {
            let cr = Rect::from_min_size(
                pos2(grid.left() + (i % cols) as f32 * (cw + gap), grid.top() + (i / cols) as f32 * (ch + gap) - off),
                vec2(cw, ch),
            );
            if cr.bottom() < grid.top() || cr.top() > grid.bottom() {
                continue;
            }
            let hov = self.cur_hover == Some(Hit::Peek(c.id));
            card_face(&pc, cr, c.id, CardLook { glow: hov.then_some(GOLD2), ..Default::default() });
            fr.hits.push((cr.intersect(grid), Hit::Peek(c.id), true));
        }
        if max_off > 0.0 {
            let f = grid.height() / (max_off + grid.height());
            let tr = Rect::from_min_size(
                pos2(grid.right() + 8.0, grid.top() + off / (max_off + grid.height()) * grid.height()),
                vec2(3.0, grid.height() * f),
            );
            p.rect_filled(tr, 1.5, alpha(GOLD_DK, 0.8));
        }
    }
    /// Scroll the open overlay: the log runs from the bottom, the piles from the top.
    pub(super) fn overlay_scroll(&mut self, dy: f32) {
        if dy == 0.0 {
            return;
        }
        if matches!(self.overlay, Some(Btn::Pile(..)) | Some(Btn::Help)) {
            self.log_scroll = (self.log_scroll - dy).clamp(0.0, self.scroll_max.get());
        } else {
            self.log_scroll = (self.log_scroll + dy).max(0.0);
        }
    }
    pub(super) fn draw_overlay(&self, p: &Painter, full: Rect, g: &Game, o: Btn, fr: &mut Frame) {
        if o == Btn::Chat {
            return self.draw_chat(p, full, fr);
        }
        if o == Btn::PzHand {
            return self.draw_their_hand(p, full, g, fr);
        }
        if self.form.phone() {
            return self.draw_overlay_phone(p, full, g, o, fr);
        }
        if o == Btn::Log {
            let r = self.modal_frame(p, full, 1040.0, full.height() - 80.0, "Game Log", "", fr);
            self.modal_btn(
                p,
                Rect::from_min_size(pos2(r.right() - 188.0, r.bottom() - 62.0), vec2(160.0, 42.0)),
                "Close",
                Btn::CloseOverlay,
                slate(),
                true,
                fr,
            );
            let pw = (r.height() - 190.0).min(420.0) / 1.4;
            let clip = Rect::from_min_max(r.min + vec2(24.0, 84.0), pos2(r.right() - pw - 56.0, r.bottom() - 74.0));
            self.log_rows(p, clip, &g.log, self.log_scroll, None, 14.0, 44.0, fr, true);
            self.overlay_preview(p, Rect::from_min_size(pos2(r.right() - pw - 28.0, clip.top()), vec2(pw, pw * 1.4)));
        } else if let Btn::Pile(pi, kind) = o {
            self.draw_pile(p, full, g, pi as usize, kind, fr);
        } else {
            let r = self.modal_frame(p, full, 820.0, 690.0, "How This Sim Plays", "", fr);
            let txt = HELP_TEXT;
            // the text scrolls (wheel) when the window is too short for all of it
            let clip = Rect::from_min_max(r.left_top() + vec2(28.0, 64.0), pos2(r.right() - 28.0, r.bottom() - 74.0));
            let pc = p.with_clip_rect(clip.intersect(p.clip_rect()));
            let th = text_wrap(
                &pc,
                clip.left_top() - vec2(0.0, self.log_scroll),
                clip.width(),
                txt,
                body(14.5),
                TXT,
                0.0,
                r.center(),
            );
            self.scroll_max.set((th - clip.height()).max(0.0));
            let fb = Rect::from_min_size(pos2(r.left() + 28.0, r.bottom() - 62.0), vec2(r.width() - 260.0, 42.0));
            self.modal_btn(
                p,
                fb,
                &format!(
                    "{}Full control: also stop on your own spells and triggers",
                    if self.full_control { "✓ " } else { "" }
                ),
                Btn::FullCtl,
                if self.full_control { selected() } else { slate() },
                true,
                fr,
            );
            self.modal_btn(
                p,
                Rect::from_min_size(pos2(r.right() - 188.0, r.bottom() - 62.0), vec2(160.0, 42.0)),
                "Close",
                Btn::CloseOverlay,
                slate(),
                true,
                fr,
            );
        }
    }
}

/// How the sim plays: the Rules overlay.
pub(super) const HELP_TEXT: &str = "• Win: first to 8 points. Conquer a battlefield (+1) by being the only player left there after a showdown or combat; Hold it (+1) at the start of each of your turns. Your 8th point from conquering needs both battlefields scored that turn; otherwise you draw instead.\n\n• Runes: you channel 2 a turn. Costs are paid for you: exhausting a rune gives Energy, recycling it gives Power of its domain (one rune can do both).\n\n• Playing: glowing cards are legal right now. Click a card then its target or location, or drag it there. Units and gear resolve immediately; spells and abilities go on the chain.\n\n• Moving: click ready units (glowing) and then a battlefield, or drag a unit onto one. The battlefield shows a combat forecast.\n\n• Chain & priority: the caster gets priority first, then the opponent. Priority passes for you whenever you have nothing legal to respond with, and on your own spells and on triggered abilities (turn on Full control below to stop for those too).\n\n• Showdowns: moving onto a battlefield you don't control contests it. Once the chain is empty a showdown (or combat, if enemies are there) starts and the mover has Focus; players alternate until everyone passes in a row.\n\n• Combat damage: you always assign your own damage (attacker first). Tank units first; full lethal before the next unit.\n\n• Hidden: hide a Hidden card at a battlefield you control (recycle 1 rune). From your next turn it can be played free as a Reaction: click its card on the battlefield. Its choices are limited to that battlefield.\n\n• Abilities without Action/Reaction (Viktor's legend, Orb of Regret, Vi) only work in your main phase, outside showdowns.";

// ---------------------------------------------------------------- small helpers
/// Strip symbols the bundled fonts don't carry.
pub fn clean(t: &str) -> String {
    t.replace("⚔ ", "").replace("🏆 ", "").replace(['⚔', '🏆'], "")
}
/// A unit just hit: a quick side-to-side shake and a flash, from how long ago it was hit.
pub(super) fn jolt(since: Option<f32>) -> (Vec2, f32) {
    match since {
        Some(t) if (0.0..0.4).contains(&t) => {
            (vec2((t * 55.0).sin() * 7.0 * (1.0 - t / 0.4), 0.0), (1.0 - t / 0.22).max(0.0))
        }
        _ => (Vec2::ZERO, 0.0),
    }
}
pub(super) fn ease_back(t: f32) -> f32 {
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}
pub(super) fn zone(p: &Painter, r: Rect, label: &str, col: Color32, dest: bool, now: f64) {
    if crate::draw::game_style() {
        // a lane on the playmat, tinted by whose it is
        if dest {
            glow(p, r, 12.0, 0.0, OK, 14.0, 0.7 + 0.3 * (now as f32 * 4.0).sin());
        }
        grad_rr(
            p,
            r,
            12.0,
            0.0,
            alpha(mix(col, Color32::from_rgb(22, 23, 27), 0.86), 0.78),
            alpha(Color32::from_rgb(12, 13, 15), 0.78),
        );
        outline_rr(p, r, 12.0, 0.0, Stroke::new(1.2, if dest { OK } else { alpha(mix(col, GOLD_DK, 0.55), 0.7) }));
        if !label.is_empty() {
            crate::draw::label(
                p,
                r.left_top() + vec2(14.0, 14.0),
                Align2::LEFT_CENTER,
                label,
                10.0,
                mix(col, TXT, 0.25),
            );
        }
        return;
    }
    if dest {
        glow(p, r, 2.0, 0.0, OK, 14.0, 0.7 + 0.3 * (now as f32 * 4.0).sin());
    }
    p.rect_filled(r, 2.0, alpha(Color32::from_rgb(16, 17, 19), 0.75));
    p.rect_stroke(r, 2.0, Stroke::new(1.0, if dest { OK } else { LINE }), egui::StrokeKind::Inside);
    p.rect_filled(Rect::from_min_size(r.left_top() + vec2(1.0, 12.0), vec2(3.0, 22.0)), 0.0, alpha(col, 0.9));
    crate::draw::label(p, r.left_top() + vec2(14.0, 23.0), Align2::LEFT_CENTER, label, 10.0, mix(col, TXT, 0.25));
}
/// An ability's button label: whose it is when borrowed (Gardens of Becoming), and its XP cost.
pub(super) fn ab_label(e: &rb_engine::AbEntry) -> String {
    format!(
        "{}{}{}",
        e.borrowed.map(|b| format!("{b}: ")).unwrap_or_default(),
        e.ab.label,
        if e.ab.xp > 0 { format!(" · {} XP", e.ab.xp) } else { String::new() }
    )
}
/// XP's colour: jungle jade (Unleashed).
pub(super) const XP_COL: Color32 = Color32::from_rgb(96, 214, 160);
/// An XP counter: a jade hexagon with the amount and "XP", left-aligned at `at` (right-aligned when
/// `right`), vertically centred. Returns its rect.
pub(super) fn xp_badge(p: &Painter, at: Pos2, xp: i32, k: f32, right: bool) -> Rect {
    let txt = format!("{xp} XP");
    let tw = p.layout_no_wrap(txt.clone(), bold(12.0 * k), TXT).size().x;
    let w = tw + 30.0 * k;
    let h = 20.0 * k;
    let r = if right {
        Rect::from_min_size(pos2(at.x - w, at.y - h / 2.0), vec2(w, h))
    } else {
        Rect::from_min_size(pos2(at.x, at.y - h / 2.0), vec2(w, h))
    };
    p.rect_filled(r, h / 2.0, alpha(Color32::from_rgb(10, 34, 30), 0.95));
    p.rect_stroke(
        r,
        h / 2.0,
        Stroke::new(1.0, alpha(XP_COL, if xp > 0 { 0.9 } else { 0.45 })),
        egui::StrokeKind::Inside,
    );
    xp_hex(p, pos2(r.left() + 11.0 * k, r.center().y), 6.5 * k, xp > 0);
    text_rot(
        p,
        pos2(r.left() + 21.0 * k, r.center().y),
        Align2::LEFT_CENTER,
        &txt,
        bold(12.0 * k),
        if xp > 0 { XP_COL } else { DIM },
        0.0,
    );
    r
}
/// The XP mark: a small hexagon, filled when there's XP.
pub(super) fn xp_hex(p: &Painter, c: Pos2, rad: f32, on: bool) {
    let pts: Vec<Pos2> = (0..6)
        .map(|i| {
            let a = std::f32::consts::PI / 3.0 * i as f32 + std::f32::consts::PI / 6.0;
            c + vec2(a.cos(), a.sin()) * rad
        })
        .collect();
    p.add(egui::Shape::convex_polygon(
        pts.clone(),
        if on { alpha(XP_COL, 0.85) } else { Color32::from_rgb(20, 40, 36) },
        Stroke::new(1.0, XP_COL),
    ));
    if on {
        p.add(egui::Shape::convex_polygon(
            (0..6)
                .map(|i| {
                    let a = std::f32::consts::PI / 3.0 * i as f32 + std::f32::consts::PI / 6.0;
                    c + vec2(a.cos(), a.sin()) * rad * 0.45
                })
                .collect(),
            Color32::from_rgb(220, 255, 236),
            Stroke::NONE,
        ));
    }
}
/// What the XP counter's tip says.
pub(super) fn xp_tip(xp: i32, yours: bool) -> String {
    let next = [3, 6, 11, 16].into_iter().find(|&n| n > xp);
    let on: Vec<String> = [3, 6, 11, 16].into_iter().filter(|&n| n <= xp).map(|n| n.to_string()).collect();
    format!(
        "{} {xp} XP. Level effects need that much XP: {}{}. Spending XP can turn them off again.",
        if yours { "You have" } else { "They have" },
        if on.is_empty() { "none on yet".to_string() } else { format!("Level {} on", on.join(", ")) },
        next.map(|n| format!(", Level {n} at {n} XP")).unwrap_or_default()
    )
}
/// Runes as the cards they are, in a row inside `r` (right-aligned when `right`): ready ones upright,
/// spent ones turned sideways. They turn, and the row closes up, smoothly.
pub(super) fn rune_row(p: &Painter, r: Rect, runes: &[Rune], k: f32, right: bool) {
    let mut rs: Vec<&Rune> = runes.iter().collect();
    rs.sort_by_key(|q| (q.exhausted, q.dom.name(), q.uid));
    let h = r.height().min(46.0 * k);
    let w = h / 1.4;
    let slot = |q: &Rune| if q.exhausted { h } else { w };
    let gap = 5.0 * k;
    let total: f32 = rs.iter().map(|q| slot(q)).sum::<f32>() + gap * (rs.len() as f32 - 1.0).max(0.0);
    let sc = if total > r.width() { r.width() / total } else { 1.0 };
    let mut x = if right { r.right() - total * sc } else { r.left() };
    for q in rs {
        let sw = slot(q) * sc;
        let key = motion::uid(q.uid);
        let vr = motion::place(key, Rect::from_center_size(pos2(x + sw / 2.0, r.center().y), vec2(w, h) * sc));
        let a = motion::tilt(key, if q.exhausted { std::f32::consts::FRAC_PI_2 } else { 0.0 });
        draw::rune_card(p, vr, q.dom, q.exhausted, a);
        x += sw + gap * sc;
    }
}
/// Small icons with counts (cards in hand) for a player's HUD.
pub(super) fn hud_icons(p: &Painter, at: Pos2, hand: usize, k: f32) {
    for j in 0..3 {
        let q = at + vec2(4.0 * k + j as f32 * 3.0 * k, 0.0);
        let cr = Rect::from_center_size(q, vec2(9.0, 13.0) * k);
        p.add(egui::Shape::convex_polygon(
            rr_points(cr, 1.5, 0.12 * (j as f32 - 1.0)),
            Color32::from_rgb(52, 55, 65),
            Stroke::new(1.0, alpha(GOLD, 0.6)),
        ));
    }
    text_rot(p, at + vec2(20.0 * k, 0.0), Align2::LEFT_CENTER, &format!("{hand} in hand"), body(12.5 * k), DIM, 0.0);
}

/// Card text without parenthesized reminder text ("(Abilities that add resources can't be reacted to.)").
pub(super) fn strip_reminder(t: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for ch in t.chars() {
        match ch {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty() {
        t.to_string()
    } else {
        out
    }
}
