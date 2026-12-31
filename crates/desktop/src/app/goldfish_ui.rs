//! Goldfish: play your deck against an opponent who does nothing, or have the AI play it a
//! thousand times and report how fast it wins (the speed test). Speed results are kept per
//! deck list in `speed.json`, so they show again next time and stay put when a deck is renamed.

use super::decks_ui::clip_text;
use super::*;
use rb_engine::catalog::catalog;
use rb_engine::goldfish::{self as gf, Report};
use rb_engine::matchplay;
use rb_engine::replay::Replay;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

/// Games in a speed test.
pub(super) const SPEED_GAMES: usize = 1000;
/// Bump when the AI or the goldfish rules change enough that old results shouldn't show.
const SPEED_VERSION: u32 = 1;
/// A test stopped early still counts once it has this many games.
const SPEED_MIN: u32 = 100;

/// The goldfish game on screen: which library deck, who went first, which battlefield pairing.
pub(super) struct Goldfish {
    pub lib: usize,
    pub first: bool,
    pub k: usize,
}

/// A finished speed test, as kept on disk.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(super) struct Speed {
    pub v: u32,
    pub games: u32,
    pub when: u64,
    /// average winning turn (your turns): all games, going first, going second
    pub avg: Option<f32>,
    pub first: Option<f32>,
    pub second: Option<f32>,
    /// games won on your turn 1, 2, … (index 0 is turn 1)
    pub hist: Vec<u32>,
    pub not_won: u32,
    /// share of your turns with no card played; runes left ready a turn; cards played a turn
    pub dead: f32,
    pub unused: f32,
    pub plays: f32,
    /// average points after your turn 1..=8
    pub pts: Vec<f32>,
}

impl Speed {
    pub fn of(r: &Report) -> Speed {
        Speed {
            v: SPEED_VERSION,
            games: r.games() as u32,
            when: crate::replays::now_secs(),
            avg: r.avg_turn(None),
            first: r.avg_turn(Some(true)),
            second: r.avg_turn(Some(false)),
            hist: r.histogram(),
            not_won: r.not_won() as u32,
            dead: r.dead_rate(),
            unused: r.unused_per_turn(),
            plays: r.plays_per_turn(),
            pts: (1..=8).map(|t| r.points_after(t)).collect(),
        }
    }
    /// share of games won by your turn `t`
    pub fn by_turn(&self, t: u32) -> f32 {
        self.hist.iter().take(t as usize).sum::<u32>() as f32 / self.games.max(1) as f32
    }
    /// the turn most games are won on
    pub fn mode(&self) -> u32 {
        self.hist.iter().enumerate().max_by_key(|x| (*x.1, std::cmp::Reverse(x.0))).map_or(1, |x| x.0 as u32 + 1)
    }
    /// ("5.9 going first · 5.3 going second · 72% by turn 6", "9% dead turns · 1.5 runes unused a turn · 1,000 games")
    /// The same, shorter, for narrow windows.
    pub fn detail_short(&self) -> (String, String) {
        let f = |x: Option<f32>| x.map_or("–".into(), |x| format!("{x:.1}"));
        let t = self.avg.map_or(6, |a| (a.round() as u32).max(1));
        (
            format!(
                "{} first · {} second · {:.0}% by turn {t}",
                f(self.first),
                f(self.second),
                self.by_turn(t) * 100.0
            ),
            format!("{:.0}% dead turns · {:.1} runes unused", self.dead * 100.0, self.unused),
        )
    }
    pub fn detail(&self) -> (String, String) {
        let f = |x: Option<f32>| x.map_or("–".into(), |x| format!("{x:.1}"));
        let t = self.avg.map_or(6, |a| (a.round() as u32).max(1));
        let a = format!(
            "{} going first · {} going second · {:.0}% by turn {t}",
            f(self.first),
            f(self.second),
            self.by_turn(t) * 100.0
        );
        let mut b = format!(
            "{:.0}% dead turns · {:.1} runes unused a turn · {} games",
            self.dead * 100.0,
            self.unused,
            thou(self.games)
        );
        if self.not_won > 0 {
            b += &format!(" · {} not won by turn {}", self.not_won, gf::MAX_TURNS);
        }
        (a, b)
    }
}

/// 1000 → "1,000"
pub(super) fn thou(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A speed test running on worker threads.
pub(super) struct SpeedJob {
    pub key: String,
    pub name: String,
    pub done: Arc<AtomicU32>,
    pub stop: Arc<AtomicBool>,
    pub rx: std::sync::mpsc::Receiver<Report>,
}

/// What a speed result is filed under: the cards, not the deck's name.
pub(super) fn key(d: &DeckList) -> String {
    let n = |c: Cid| def(c).name;
    let mut main: Vec<String> = d.main.iter().map(|&(c, k)| format!("{k} {}", n(c))).collect();
    main.sort();
    let mut bfs: Vec<&str> = d.bfs.iter().map(|&c| n(c)).collect();
    bfs.sort();
    let runes: Vec<String> = d.runes.iter().map(|(dm, k)| format!("{k} {dm:?}")).collect();
    format!("{}|{}|{}|{}|{}", n(d.legend), n(d.champion), main.join(";"), runes.join(";"), bfs.join(";"))
}

pub(super) fn path() -> std::path::PathBuf {
    std::env::var("RB_SPEED_FILE").map(Into::into).unwrap_or_else(|_| library::data_dir().join("speed.json"))
}
pub(super) fn load_cache() -> HashMap<String, Speed> {
    let m: HashMap<String, Speed> =
        std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    m.into_iter().filter(|(_, s)| s.v == SPEED_VERSION).collect()
}
fn save_cache(m: &HashMap<String, Speed>) -> Result<(), String> {
    let p = path();
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let s = serde_json::to_string(m).map_err(|e| e.to_string())?;
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, s).and_then(|_| std::fs::rename(&tmp, &p)).map_err(|e| e.to_string())
}

impl App {
    /// The speed result for a library deck, if it has one.
    pub(super) fn speed_of(&self, lib: usize) -> Option<&Speed> {
        self.library.get(lib)?.playable.as_ref().ok().and_then(|d| self.speed.get(&key(d)))
    }

    // ------------------------------------------------------------------ the interactive game
    pub(super) fn start_goldfish(&mut self, lib: usize, first: bool, now: f64) {
        let Some(d) = self.library.get(lib) else { return };
        let dl = match &d.playable {
            Ok(x) => x.clone(),
            Err(e) => {
                let e = e.clone();
                self.toast(format!("This deck can't be played yet: {e}"), OPP, now);
                return;
            }
        };
        let name = d.name.clone();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(7);
        // the same deck again moves on to the next battlefield pairing
        let k = match &self.goldfish {
            Some(g) if g.lib == lib => g.k + 1,
            _ => (stamp % 3) as usize,
        };
        let (mine, theirs) = gf::battlefields(&dl, k);
        let seed = (now * 1000.0) as u64 ^ stamp;
        let lists = [matchplay::with_bf(&dl, mine), gf::dummy(theirs)];
        let names = ["You", "Goldfish"];
        let fp = if first { 0 } else { 1 };
        let mut g = Game::with_decks(lists.clone(), names, seed, Some(fp));
        g.rec.start();
        let mut rep = Replay::new(&lists, names, seed, Some(fp), crate::replays::now_secs());
        rep.label = format!("Goldfish · {name} · going {}", if first { "first" } else { "second" });
        let cat = catalog();
        rep.printings[0] = d.deck.codes.iter().map(|(&i, c)| (cat.get(i).key.clone(), c.clone())).collect();
        crate::art::set_printings(
            d.deck.codes.iter().filter_map(|(&i, c)| cat.cid(i).map(|id| (id, c.clone()))).collect::<Vec<_>>(),
        );
        // anything left on screen is saved first (a game left on the menu)
        if let (Some(old), true) = (self.g.take(), self.live.is_some()) {
            self.save_live(&old, now);
        }
        self.mtch = None;
        self.seat = 0;
        self.last_log_n = g.log_n;
        self.last_fx = g.fx_n;
        self.toasts.clear();
        self.floats.clear();
        self.ghosts.clear();
        self.pops.clear();
        self.sel = Sel::None;
        self.pick.clear();
        self.prompt_key = None;
        self.toast(
            format!("Goldfish: the opponent keeps its hand and passes. Your battlefield: {}.", def(mine).name),
            GOLD2,
            now,
        );
        self.toast(
            if first {
                "You go first.".into()
            } else {
                "You go second. You channel an extra rune on turn 1.".to_string()
            },
            ME,
            now,
        );
        self.set_names(&g);
        self.live = Some(rep);
        self.g = Some(g);
        self.thinking = None;
        self.screen = Screen::Game;
        self.last_change = now;
        self.overlay = None;
        self.goldfish = Some(Goldfish { lib, first, k });
    }

    /// The opponent's side of a goldfish game: keep, pass, end the turn; answer what it's asked.
    pub(super) fn goldfish_tick(&mut self, g: &mut Game, now: f64) {
        let (you, foe) = self.seats();
        let since = now - self.last_change;
        // RB_AUTOPLAY: the AI plays your side too
        if std::env::var("RB_AUTOPLAY").is_ok() && since > 0.4 && gf::to_act(g) == Some(you) {
            ai::ai_step(g);
            self.changed(g, now);
            return;
        }
        if gf::to_act(g) == Some(foe) {
            if since > 0.3 {
                let pol = ai::Policy::new(ai::Level::Normal);
                gf::dummy_step(g, &pol);
                self.changed(g, now);
            }
            return;
        }
        if g.pending_req().is_none()
            && g.priority == Some(you)
            && (!g.chain.is_empty() || g.showdown.is_some())
            && !self.should_stop(g)
            && since > 0.3
        {
            let _ = g.dispatch(you, Action::Pass);
            self.changed(g, now);
        }
    }

    /// Scene helper: the AI plays your side of the goldfish game to the end (screenshots, tests).
    pub(super) fn goldfish_autoplay(&mut self) {
        let Some(mut g) = self.g.take() else { return };
        let pol = ai::Policy::new(ai::Level::Normal);
        for _ in 0..8000 {
            if g.winner.is_some() {
                break;
            }
            let ok = if gf::to_act(&g) == Some(1) {
                gf::dummy_step(&mut g, &pol)
            } else {
                ai::ai_step_with(&mut g, [&pol, &pol])
            };
            if !ok {
                break;
            }
        }
        self.last_log_n = g.log_n;
        self.last_fx = g.fx_n;
        self.g = Some(g);
    }

    /// Which of your turns the game is on (or was won on).
    pub(super) fn your_turn(g: &Game, you: usize) -> u32 {
        g.players[you].turns
    }

    // ------------------------------------------------------------------ the speed test
    pub(super) fn start_speed(&mut self, lib: usize, now: f64) {
        if self.speed_job.is_some() {
            return;
        }
        let Some(d) = self.library.get(lib) else { return };
        let Ok(dl) = d.playable.clone() else { return };
        let (done, stop) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)));
        let (tx, rx) = std::sync::mpsc::channel();
        let (d2, s2) = (done.clone(), stop.clone());
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1).max(1));
        let list = dl.clone();
        std::thread::spawn(move || {
            let _ = tx.send(gf::speed_test(&list, SPEED_GAMES, 1, ai::Level::Normal, threads, &s2, &d2));
        });
        self.speed_job = Some(SpeedJob { key: key(&dl), name: d.name.clone(), done, stop, rx });
        let _ = now;
    }
    pub(super) fn poll_speed(&mut self, ctx: &egui::Context, now: f64) {
        let Some(j) = &self.speed_job else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(120));
        let Ok(r) = j.rx.try_recv() else { return };
        let j = self.speed_job.take().unwrap();
        if (r.games() as u32) < SPEED_MIN {
            self.toast(format!("Speed test stopped after {} games: too few to keep.", r.games()), DIM, now);
            return;
        }
        let s = Speed::of(&r);
        let line = s.avg.map_or(format!("{} didn't win within {} turns.", j.name, gf::MAX_TURNS), |a| {
            format!("{}: wins on turn {a:.1} on average ({} games).", j.name, s.games)
        });
        self.speed.insert(j.key, s);
        if let Err(e) = save_cache(&self.speed) {
            self.toast(format!("Couldn't save the speed result: {e}"), OPP, now);
        }
        self.toast(line, OK, now);
    }

    /// The goldfish strip on the deck library's selected deck. Returns its height.
    pub(super) fn draw_speed_strip(&self, p: &Painter, r: Rect, lib: usize, fr: &mut Frame) -> f32 {
        let hov = |h: Hit| self.cur_hover == Some(h);
        tile(p, r);
        // narrow (a phone held upright): the text on top, the two buttons sharing a row below
        let narrow = r.width() < 440.0;
        let bw = (r.width() - 28.0) / 2.0;
        let mut bx = r.left() + 10.0;
        let by = if narrow { r.bottom() - 46.0 } else { r.center().y - 17.0 };
        let mut btn = |label: &str, b: Btn, fill: (Color32, Color32), tc: Color32, on: bool, w: f32| {
            let w = if narrow { bw } else { w };
            let br = Rect::from_min_size(pos2(bx, by), vec2(w, if narrow { 38.0 } else { 34.0 }));
            button_look(p, br, label, fill, tc, hov(Hit::Btn(b)), on, 0.0);
            if on {
                fr.hits.push((br, Hit::Btn(b), false));
            }
            fr.tip(
                br,
                match b {
                    Btn::Goldfish(_) => "Play it against an opponent who does nothing".to_string(),
                    Btn::SpeedTest => {
                        format!("The AI plays it {} times and reports how fast it wins", thou(SPEED_GAMES as u32))
                    }
                    _ => String::new(),
                },
            );
            bx += w + 8.0;
        };
        btn("GOLDFISH", Btn::Goldfish(0), slate(), TXT, true, 104.0);
        let job = self.speed_job.as_ref();
        let mine = job.is_some_and(|j| {
            self.library.get(lib).and_then(|d| d.playable.as_ref().ok()).is_some_and(|d| key(d) == j.key)
        });
        if mine {
            btn("STOP", Btn::SpeedStop, red(), Color32::WHITE, true, 104.0);
        } else {
            btn("SPEED TEST", Btn::SpeedTest, slate(), TXT, job.is_none(), 112.0);
        }
        let tx = if narrow { r.left() + 12.0 } else { bx + 8.0 };
        let r = if narrow { Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - 50.0)) } else { r };
        let sp = self.speed_of(lib);
        // the histogram, when there's room for it beside the text
        let hw = 150.0;
        let show_hist = sp.is_some() && !mine && r.right() - tx > 440.0;
        let tw = r.right() - tx - if show_hist { hw + 24.0 } else { 12.0 };
        let (l1, l2, l3, c1) = if let (true, Some(j)) = (mine, job) {
            let n = j.done.load(Ordering::Relaxed) as f32;
            let bar = Rect::from_min_size(pos2(tx, r.center().y + 6.0), vec2(tw.min(360.0), 6.0));
            p.rect_filled(bar, 3.0, alpha(LINE, 0.9));
            p.rect_filled(
                Rect::from_min_size(bar.min, vec2(bar.width() * (n / SPEED_GAMES as f32).min(1.0), bar.height())),
                3.0,
                GOLD,
            );
            text_rot(
                p,
                pos2(tx, r.center().y - 10.0),
                Align2::LEFT_CENTER,
                &format!("Speed test · {} of {} games", thou(n as u32), thou(SPEED_GAMES as u32)),
                bold(13.5),
                TXT,
                0.0,
            );
            return if narrow { r.height() + 50.0 } else { r.height() };
        } else if let Some(s) = sp {
            let (a, b) = if tw < 380.0 { s.detail_short() } else { s.detail() };
            (
                s.avg.map_or(format!("Didn't win within {} turns", gf::MAX_TURNS), |a| {
                    format!("Wins on turn {a:.1} on average")
                }),
                a,
                b,
                GOLD2,
            )
        } else if let Some(j) = job {
            (format!("Speed test running: {}", j.name), String::new(), String::new(), TXT)
        } else {
            ("Speed: not tested yet".to_string(), String::new(), String::new(), DIM)
        };
        text_rot(
            p,
            pos2(tx, r.center().y - 17.0),
            Align2::LEFT_CENTER,
            &clip_text(p, &l1, bold(14.0), tw),
            bold(14.0),
            c1,
            0.0,
        );
        text_rot(
            p,
            pos2(tx, r.center().y + 2.0),
            Align2::LEFT_CENTER,
            &clip_text(p, &l2, body(11.5), tw),
            body(11.5),
            DIM,
            0.0,
        );
        text_rot(
            p,
            pos2(tx, r.center().y + 18.0),
            Align2::LEFT_CENTER,
            &clip_text(p, &l3, body(11.5), tw),
            body(11.5),
            DIM,
            0.0,
        );
        if let (true, Some(s)) = (show_hist, sp) {
            // games won on each of your turns, 3 through 10+
            let hr = Rect::from_min_max(
                pos2(r.right() - hw - 12.0, r.top() + 8.0),
                pos2(r.right() - 12.0, r.bottom() - 16.0),
            );
            let mut v: Vec<u32> = (3..=10).map(|t| s.hist.get(t as usize - 1).copied().unwrap_or(0)).collect();
            v[7] += s.hist.iter().skip(10).sum::<u32>();
            let max = v.iter().copied().max().unwrap_or(1).max(1) as f32;
            let w = hr.width() / v.len() as f32;
            let top = s.mode();
            for (i, &n) in v.iter().enumerate() {
                let t = i as u32 + 3;
                let h = (hr.height() * n as f32 / max).max(if n > 0 { 2.0 } else { 0.0 });
                let b = Rect::from_min_max(
                    pos2(hr.left() + i as f32 * w + 2.0, hr.bottom() - h),
                    pos2(hr.left() + (i + 1) as f32 * w - 2.0, hr.bottom()),
                );
                p.rect_filled(b, 2.0, if t == top { GOLD2 } else { alpha(GOLD, 0.55) });
                label(
                    p,
                    pos2(b.center().x, hr.bottom() + 8.0),
                    Align2::CENTER_CENTER,
                    &if t == 10 { "10+".to_string() } else { t.to_string() },
                    9.0,
                    DIM,
                );
            }
        }
        if narrow {
            r.height() + 50.0
        } else {
            r.height()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn speed_results_survive_a_round_trip_and_ignore_the_name() {
        let mut d = DeckId::Jinx.list();
        let r = gf::speed_test(&d, 6, 3, ai::Level::Easy, 1, &AtomicBool::new(false), &AtomicU32::new(0));
        let s = Speed::of(&r);
        assert_eq!(s.games, 6);
        assert_eq!(s.hist.iter().sum::<u32>() + s.not_won, 6);
        assert!(s.by_turn(gf::MAX_TURNS) <= 1.0 && s.pts.len() == 8);
        let k = key(&d);
        d.name = "Renamed".into();
        assert_eq!(k, key(&d));
        d.bfs.reverse();
        assert_eq!(k, key(&d), "battlefield order doesn't matter");
        let back: Speed = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }
}
