//! The client shell: the section bar along the top of every menu screen, page headers, and empty
//! states. Screens that are a game in progress (a game, a replay, a match's battlefield pick and
//! sideboarding, a friend's lobby once connected) take the whole window and have no bar.
//!
//! Design notes (Universal Principles of Design): the bar is the wayfinding device (you always see
//! where you are and every other section is one click away, replacing per-screen Back buttons);
//! sections are few and fixed in one order (consistency, Hick's law); the current section is the only
//! lit tab (highlighting); page headers sit on the same grid line on every screen (alignment).

use super::*;

pub(super) const NAV_H: f32 = 52.0;
/// Height of a page's header row (title, sub-line, page actions) under the bar: 64, or 52 in a short window.
fn head_h(p: &Painter) -> f32 {
    if p.clip_rect().height() < 860.0 {
        52.0
    } else {
        64.0
    }
}
/// The outer margin of every page, and the gutter between panels.
pub(super) const MARGIN: f32 = 24.0;
pub(super) const GUTTER: f32 = 16.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Tab {
    Play,
    Puzzles,
    Decks,
    League,
    Theory,
    Replays,
    Stats,
    Friends,
}
impl Tab {
    pub(super) const ALL: [Tab; 8] =
        [Tab::Play, Tab::Puzzles, Tab::Decks, Tab::League, Tab::Theory, Tab::Replays, Tab::Stats, Tab::Friends];
    fn name(self, short: bool) -> &'static str {
        match self {
            Tab::Play => "Play",
            Tab::Puzzles => "Puzzles",
            Tab::Decks => "Decks",
            Tab::League => {
                if short {
                    "League"
                } else {
                    "Sealed League"
                }
            }
            Tab::Theory => {
                if short {
                    "Theory"
                } else {
                    "Theorycraft"
                }
            }
            Tab::Replays => "Replays",
            Tab::Stats => "Stats",
            Tab::Friends => {
                if short {
                    "Friends"
                } else {
                    "Play a Friend"
                }
            }
        }
    }
    pub(super) fn index(self) -> u8 {
        Tab::ALL.iter().position(|t| *t == self).unwrap_or(0) as u8
    }
    /// The name on the phone's rail and in More.
    pub(super) fn short(self) -> &'static str {
        self.name(true)
    }
    pub(super) fn full(self) -> &'static str {
        self.name(false)
    }
}

impl App {
    /// The section the current screen belongs to, or None for screens that take the whole window.
    pub(super) fn tab(&self) -> Option<Tab> {
        match self.screen {
            Screen::Menu | Screen::Train => Some(Tab::Play),
            Screen::Table if self.table.as_ref().is_none_or(|t| t.net.is_none()) => Some(Tab::Play),
            Screen::Decks if self.deck_for.is_some() => Some(Tab::Play),
            Screen::Decks | Screen::Builder | Screen::MetaUpdate | Screen::TopUpdate | Screen::Upgrade => {
                Some(Tab::Decks)
            }
            Screen::League => Some(Tab::League),
            Screen::Theory => Some(Tab::Theory),
            Screen::Replays => Some(Tab::Replays),
            Screen::Stats => Some(Tab::Stats),
            Screen::Puzzles => Some(Tab::Puzzles),
            Screen::Mp if self.mp.is_none() => Some(Tab::Friends),
            _ => None,
        }
    }

    /// Go to a section. The screen you leave is closed the way its own Back would close it.
    pub(super) fn nav_to(&mut self, t: Tab, ctx: &egui::Context, now: f64) {
        match self.screen {
            Screen::Decks => {
                self.import = None;
                self.coll_box = None;
                self.deck_for = None;
            }
            Screen::Builder => self.builder = None,
            Screen::MetaUpdate => self.meta_view = None,
            Screen::TopUpdate => self.top_view = None,
            Screen::League if self.lg.view == league_ui::View::Build => self.league_keep_deck(now),
            _ => {}
        }
        self.overlay = None;
        match t {
            Tab::Play => self.screen = Screen::Menu,
            Tab::Puzzles => self.open_puzzles(),
            Tab::Decks => self.on_menu_btn(Btn::Decks, ctx, now),
            Tab::League => self.on_menu_btn(Btn::League, ctx, now),
            Tab::Theory => self.on_menu_btn(Btn::Theory, ctx, now),
            Tab::Replays => self.on_menu_btn(Btn::Replays, ctx, now),
            Tab::Stats => self.on_menu_btn(Btn::Stats, ctx, now),
            Tab::Friends => self.on_menu_btn(Btn::Mp, ctx, now),
        }
    }

    /// The section bar. Returns its rect.
    pub(super) fn draw_nav(&self, p: &Painter, full: Rect, cur: Tab, now: f64, fr: &mut Frame) -> Rect {
        let bar = Rect::from_min_size(full.min, vec2(full.width(), NAV_H));
        grad_rr(p, bar, 0.0, 0.0, Color32::from_rgb(30, 33, 40), Color32::from_rgb(14, 16, 20));
        p.rect_filled(Rect::from_min_size(bar.left_bottom(), vec2(bar.width(), 6.0)), 0.0, alpha(Color32::BLACK, 0.25));
        p.line_segment(
            [bar.left_bottom() + vec2(0.0, -0.5), bar.right_bottom() + vec2(0.0, -0.5)],
            Stroke::new(1.0, alpha(GOLD_DK, 0.9)),
        );
        // the wordmark, then the sections, then the sound control on the right
        let wm = text_rot(
            p,
            pos2(bar.left() + MARGIN, bar.center().y),
            Align2::LEFT_CENTER,
            "RIFTBOUND",
            title(20.0),
            GOLD2,
            0.0,
        );
        let right_room = 150.0;
        let widths = |short: bool, pad: f32, size: f32| -> Vec<f32> {
            Tab::ALL
                .iter()
                .map(|t| p.layout_no_wrap(t.name(short).to_string(), ui_font(size), TXT).size().x + pad * 2.0)
                .collect()
        };
        // the tabs get the room between the wordmark and the sound control: full names, then
        // tighter, then short names, then (in a narrow window) without "Practice" and a size smaller
        let fits = |x0: f32, (s, pd, sz): (bool, f32, f32)| {
            widths(s, pd, sz).iter().sum::<f32>() <= bar.right() - right_room - x0
        };
        let with_sub = p.layout_no_wrap("PRACTICE".into(), ui_font(9.5 * 1.08), DIM).size().x + 8.0 * 9.5 * 0.12 + 10.0;
        let roomy = [(false, 16.0, 15.0), (false, 12.0, 15.0), (true, 12.0, 15.0), (true, 9.0, 15.0)];
        let tight = [(true, 9.0, 15.0), (true, 7.0, 14.0), (true, 5.0, 13.0)];
        let x_sub = wm.right() + with_sub + 28.0;
        let pick = roomy
            .into_iter()
            .find(|c| fits(x_sub, *c))
            .map(|c| (c, true))
            .or_else(|| tight.into_iter().find(|c| fits(wm.right() + 24.0, *c)).map(|c| (c, false)))
            .unwrap_or(((true, 4.0, 13.0), false));
        let ((short, pad, size), show_sub) = pick;
        let mut x0 = if show_sub {
            label(p, pos2(wm.right() + 10.0, bar.center().y + 1.0), Align2::LEFT_CENTER, "Practice", 9.5, DIM).right()
                + 28.0
        } else {
            wm.right() + 24.0
        };
        let font = ui_font(size);
        let widths = |short: bool, pad: f32| widths(short, pad, size);
        p.line_segment(
            [pos2(x0 - 14.0, bar.top() + 16.0), pos2(x0 - 14.0, bar.bottom() - 16.0)],
            Stroke::new(1.0, alpha(GOLD_DK, 0.8)),
        );
        for (t, w) in Tab::ALL.iter().zip(widths(short, pad)) {
            let r = Rect::from_min_size(pos2(x0, bar.top()), vec2(w, NAV_H));
            let b = Btn::Nav(t.index());
            let on = *t == cur;
            let hv = !on && self.cur_hover == Some(Hit::Btn(b));
            if on {
                grad_rr(
                    p,
                    Rect::from_min_max(pos2(r.left(), r.top() + 8.0), pos2(r.right(), r.bottom() - 1.0)),
                    0.0,
                    0.0,
                    alpha(GOLD, 0.0),
                    alpha(GOLD, 0.10),
                );
                p.rect_filled(
                    Rect::from_min_max(pos2(r.left() + 4.0, r.bottom() - 3.0), pos2(r.right() - 4.0, r.bottom())),
                    0.0,
                    GOLD,
                );
            } else if hv {
                p.rect_filled(
                    Rect::from_min_max(pos2(r.left() + 4.0, r.bottom() - 2.0), pos2(r.right() - 4.0, r.bottom())),
                    0.0,
                    GOLD_DK,
                );
            }
            let col = if on {
                GOLD2
            } else if hv {
                TXT
            } else {
                DIM
            };
            let tr = text_rot(p, r.center(), Align2::CENTER_CENTER, t.name(short), font.clone(), col, 0.0);
            // live state on a section: a league run in progress, a theorycraft run going
            match t {
                Tab::League => {
                    if let Some(l) = self.lg.run.as_ref().filter(|l| !l.over()) {
                        fr.tip(
                            r,
                            format!(
                                "Your run: {}–{} · {} pack{} opened",
                                l.wins,
                                l.losses,
                                l.packs(),
                                if l.packs() == 1 { "" } else { "s" }
                            ),
                        );
                        p.circle_filled(pos2(tr.right() + 4.0, tr.top() + 2.0), 3.0, ME);
                    } else {
                        fr.tip(r, "Sealed: open 10 packs, build, and play Best of 3 matches until 3 losses");
                    }
                }
                Tab::Puzzles => {
                    if self.daily_open() {
                        p.circle_filled(pos2(tr.right() + 4.0, tr.top() + 2.0), 3.0, GOLD);
                        fr.tip(r, "Today's puzzle is waiting");
                    } else {
                        fr.tip(r, "A puzzle a day, and Endless");
                    }
                }
                Tab::Theory if self.theory.as_ref().is_some_and(|t| t.running()) => {
                    let a = 0.55 + 0.45 * ((now * 3.0).sin() as f32).abs();
                    p.circle_filled(pos2(tr.right() + 4.0, tr.top() + 2.0), 3.0, alpha(ME, a));
                    fr.tip(r, "A theorycraft run is going");
                }
                _ => {}
            }
            fr.hits.push((r, Hit::Btn(b), false));
            x0 += w;
        }
        self.sound_widget(p, pos2(bar.right() - MARGIN, bar.center().y - 13.0), true, fr);
        bar
    }

    /// A page's header row under the bar: an optional way back ("Deck Library ›"), the title and a
    /// sub-line, on the page's left edge. Returns the row and where the title text ends.
    pub(super) fn page_head(
        &self,
        p: &Painter,
        x0: f32,
        x1: f32,
        top: f32,
        crumb: Option<(&str, Btn)>,
        title_s: &str,
        sub: &str,
        fr: &mut Frame,
    ) -> (Rect, f32) {
        let row = Rect::from_min_max(pos2(x0, top), pos2(x1, top + head_h(p)));
        let cy = row.center().y;
        let mut x = x0;
        if let Some((c, b)) = crumb {
            let hv = self.cur_hover == Some(Hit::Btn(b));
            let col = if hv { GOLD2 } else { DIM };
            let cr = text_rot(p, pos2(x, cy + 1.0), Align2::LEFT_CENTER, c, ui_font(15.0), col, 0.0);
            // a chevron, drawn (the fonts' arrows are uneven)
            let cx = cr.right() + 11.0;
            p.add(egui::Shape::line(
                vec![pos2(cx - 3.0, cy - 5.0), pos2(cx + 2.0, cy + 0.5), pos2(cx - 3.0, cy + 6.0)],
                Stroke::new(1.6, col),
            ));
            if hv {
                p.line_segment(
                    [pos2(cr.left(), cr.bottom() + 1.0), pos2(cr.right(), cr.bottom() + 1.0)],
                    Stroke::new(1.0, alpha(GOLD, 0.6)),
                );
            }
            let hit = Rect::from_min_max(pos2(cr.left() - 6.0, row.top() + 12.0), pos2(cx + 8.0, row.bottom() - 12.0));
            fr.hits.push((hit, Hit::Btn(b), false));
            fr.tip(hit, "Back (Esc)");
            x = cx + 14.0;
        }
        let tr = text_rot(
            p,
            pos2(x, cy),
            Align2::LEFT_CENTER,
            title_s,
            display(if row.height() < 60.0 { 24.0 } else { 26.0 }),
            GOLD2,
            0.0,
        );
        let mut end = tr.right();
        if !sub.is_empty() {
            let room = (x1 - tr.right() - 18.0).max(0.0);
            let sr = text_rot(
                p,
                pos2(tr.right() + 16.0, cy + 2.0),
                Align2::LEFT_CENTER,
                &clip_text(p, sub, body(13.5), room),
                body(13.5),
                DIM,
                0.0,
            );
            end = sr.right();
        }
        (row, end)
    }

    /// Tabs inside a page: labels on a hairline, the open one lit with a gold underline. `items` are
    /// (label, button, enabled). Returns the row's bottom.
    pub(super) fn page_tabs(
        &self,
        p: &Painter,
        left_top: Pos2,
        width: f32,
        items: &[(&str, Btn, bool)],
        active: usize,
        fr: &mut Frame,
    ) -> f32 {
        let h = 40.0;
        let base = left_top.y + h;
        p.line_segment(
            [pos2(left_top.x, base - 0.5), pos2(left_top.x + width, base - 0.5)],
            Stroke::new(1.0, alpha(LINE, 0.9)),
        );
        let mut x = left_top.x;
        for (j, (lab, b, en)) in items.iter().enumerate() {
            let tw = p.layout_no_wrap(lab.to_string(), ui_font(15.0), TXT).size().x + 32.0;
            let r = Rect::from_min_size(pos2(x, left_top.y), vec2(tw, h));
            let on = j == active;
            let hv = *en && !on && self.cur_hover == Some(Hit::Btn(*b));
            if on {
                p.rect_filled(
                    Rect::from_min_max(pos2(r.left() + 6.0, base - 3.0), pos2(r.right() - 6.0, base)),
                    0.0,
                    GOLD,
                );
            } else if hv {
                p.rect_filled(
                    Rect::from_min_max(pos2(r.left() + 6.0, base - 2.0), pos2(r.right() - 6.0, base)),
                    0.0,
                    GOLD_DK,
                );
            }
            let col = if !*en {
                alpha(DIM, 0.45)
            } else if on {
                GOLD2
            } else if hv {
                TXT
            } else {
                DIM
            };
            text_rot(p, r.center() - vec2(0.0, 1.0), Align2::CENTER_CENTER, lab, ui_font(15.0), col, 0.0);
            if *en {
                fr.hits.push((r, Hit::Btn(*b), false));
            }
            x += tw;
        }
        base
    }

    /// Nothing to show yet: a short heading, one line saying how to fill it, and a way to do that.
    pub(super) fn empty_state(
        &self,
        p: &Painter,
        area: Rect,
        heading_s: &str,
        sub: &str,
        action: Option<(&str, Btn)>,
        fr: &mut Frame,
    ) {
        let w = 440.0f32.min(area.width() - 32.0);
        let h = if action.is_some() { 232.0 } else { 172.0 };
        let r = Rect::from_center_size(
            pos2(area.center().x, area.top() + (area.height() * 0.42).max(h / 2.0 + 8.0)),
            vec2(w, h),
        );
        panel(p, r, 3.0, LINE);
        // a hextech ring as the mark
        let c = pos2(r.center().x, r.top() + 44.0);
        p.add(egui::Shape::convex_polygon(hexagon(c, 18.0), Color32::from_rgb(19, 20, 23), Stroke::new(1.2, GOLD_DK)));
        p.add(egui::Shape::convex_polygon(
            vec![c + vec2(0.0, -6.0), c + vec2(6.0, 0.0), c + vec2(0.0, 6.0), c + vec2(-6.0, 0.0)],
            GOLD,
            Stroke::NONE,
        ));
        text_rot(p, pos2(r.center().x, r.top() + 88.0), Align2::CENTER_CENTER, heading_s, display(20.0), GOLD2, 0.0);
        let gal = balanced(p, sub, body(13.5), DIM, w - 64.0);
        let gh = gal.size().y;
        p.galley(pos2(r.center().x - gal.size().x / 2.0, r.top() + 108.0), gal, DIM);
        if let Some((lab, b)) = action {
            let bw = btn_width(p, lab, 40.0).max(160.0);
            let br = Rect::from_center_size(
                pos2(r.center().x, (r.top() + 108.0 + gh + 38.0).min(r.bottom() - 32.0)),
                vec2(bw, 40.0),
            );
            button_look(p, br, lab, slate(), TXT, self.cur_hover == Some(Hit::Btn(b)), true, 0.0);
            fr.hits.push((br, Hit::Btn(b), false));
        }
    }
}
