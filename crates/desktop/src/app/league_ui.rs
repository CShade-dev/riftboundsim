//! Sealed League: a run of Sealed matches. Start with 2 packs of each set, build a deck (Sealed
//! rules, CR 602), play Best of 3 matches against Normal AI opponents who opened pools as big as
//! yours, take a pack for each match and one more for a win, rebuild, and keep going until the
//! third loss. Kept apart from your collection; the run is saved after every change.

use super::decks_ui::{clip_text, dots};
use super::*;
use rb_engine::catalog::{catalog, CardData};
use rb_engine::decks::{Deck, Issue};
use rb_engine::sealed::{self, League, Pool, LIVES, SETS};

fn cd(i: usize) -> &'static CardData {
    catalog().get(i)
}
pub(super) const TYPES: [&str; 6] = ["All", "Units", "Spells", "Gear", "Legends", "Fields"];
const COSTS: [&str; 9] = ["All", "0", "1", "2", "3", "4", "5", "6", "7+"];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum View {
    #[default]
    Hub,
    Packs,
    Prize,
    Build,
}

#[derive(Default)]
pub(super) struct LeagueUi {
    pub run: Option<League>,
    pub loaded: bool,
    /// screenshots and tests: don't touch the saved run
    pub nosave: bool,
    pub view: View,
    /// packs on show (indices into the run's opened packs), the one on screen, and where to go after
    pub show: Vec<usize>,
    pub at: usize,
    pub then: View,
    // ---- the builder
    pub deck: Deck,
    pub runes_auto: bool,
    pub ty: u8,
    pub domf: u8,
    pub cost: u8,
    pub scroll: [f32; 3],
    pub issues: Vec<Issue>,
    /// a click that needs a second click to confirm (new run, concede)
    pub armed: Option<Btn>,
    /// the pack being opened on the pack screen
    pub pk: super::pack_ui::PackAnim,
}

fn path() -> std::path::PathBuf {
    crate::library::data_dir().join("league.json")
}
pub(super) fn load() -> Option<League> {
    let s = std::fs::read_to_string(path()).ok()?;
    match serde_json::from_str(&s) {
        Ok(l) => Some(l),
        // a file that doesn't read is kept (league.json.bak) before a new run can write over it
        Err(_) => {
            let _ = std::fs::copy(path(), path().with_extension("json.bak"));
            None
        }
    }
}
fn save(l: &League) -> Result<(), String> {
    let p = path();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string(l).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}
fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}
fn dom_ix(d: Dom) -> usize {
    Dom::ALL.iter().position(|x| *x == d).unwrap_or(0)
}
fn bump(v: &mut Vec<(usize, u32)>, i: usize, by: i32) {
    match v.iter_mut().find(|x| x.0 == i) {
        Some(x) => x.1 = (x.1 as i32 + by).max(0) as u32,
        None => {
            if by > 0 {
                v.push((i, by as u32))
            }
        }
    }
    v.retain(|x| x.1 > 0);
}

impl LeagueUi {
    pub fn pool(&self) -> Pool {
        self.run.as_ref().map(|l| l.pool()).unwrap_or_default()
    }
    /// The deck's domains: its Legend's, plus every card's.
    pub fn doms(&self) -> Vec<Dom> {
        let d = &self.deck;
        let mut have: Vec<Dom> = d.legend.map(|l| cd(l).doms()).unwrap_or_default();
        for (i, _) in d.main_with_champion() {
            for dm in cd(i).doms() {
                if !have.contains(&dm) {
                    have.push(dm);
                }
            }
        }
        Dom::ALL.into_iter().filter(|x| have.contains(x)).collect()
    }
    pub fn in_deck(&self, i: usize) -> u32 {
        let d = &self.deck;
        d.main.iter().filter(|x| x.0 == i).map(|x| x.1).sum::<u32>()
            + (d.champion == Some(i)) as u32
            + (d.legend == Some(i)) as u32
    }
    pub fn left(&self, pool: &Pool, i: usize) -> i32 {
        pool.count(i) as i32 - self.in_deck(i) as i32
    }
    fn changed(&mut self) {
        let pool = self.pool();
        let doms = self.doms();
        if self.runes_auto || self.deck.rune_count() == 0 {
            self.deck.runes = sealed::runes_for(&self.deck, &doms);
            self.runes_auto = true;
        } else {
            // runes outside the deck's domains go; the count is topped back up to 12
            self.deck.runes.retain(|x| sealed::fits(cd(x.0), &doms));
            if self.deck.rune_count() != 12 {
                self.deck.runes = sealed::runes_for(&self.deck, &doms);
                self.runes_auto = true;
            }
        }
        self.issues = sealed::validate(&self.deck, &doms, &pool);
    }
    /// Start editing the run's saved deck.
    pub fn load_deck(&mut self) {
        let Some(l) = &self.run else { return };
        let (d, _) = l.deck();
        self.deck = d;
        self.runes_auto = self.deck.rune_count() == 0;
        self.changed();
    }
    pub fn add(&mut self, i: usize) -> Result<(), String> {
        let pool = self.pool();
        let c = cd(i);
        if c.is_battlefield() {
            return Err("Battlefields aren't part of the deck: you pick one before each game.".into());
        }
        if self.left(&pool, i) <= 0 {
            return Err(format!("All {} of your {} are in the deck.", pool.count(i), c.full));
        }
        let d = &mut self.deck;
        if c.is_legend() {
            d.legend = Some(i);
        } else if c.is_champion_unit() && d.champion.is_none() {
            d.champion = Some(i);
        } else {
            bump(&mut d.main, i, 1);
        }
        self.changed();
        Ok(())
    }
    pub fn remove(&mut self, i: usize) {
        let d = &mut self.deck;
        if d.main.iter().any(|x| x.0 == i) {
            bump(&mut d.main, i, -1);
        } else if d.champion == Some(i) {
            d.champion = None;
        } else if d.legend == Some(i) {
            d.legend = None;
        }
        self.changed();
    }
    /// Make a champion unit in the main deck the Chosen Champion (the old one goes back in the deck).
    pub fn make_champ(&mut self, i: usize) {
        let d = &mut self.deck;
        if !cd(i).is_champion_unit() || !d.main.iter().any(|x| x.0 == i) {
            return;
        }
        bump(&mut d.main, i, -1);
        if let Some(old) = d.champion {
            bump(&mut d.main, old, 1);
        }
        d.champion = Some(i);
        self.changed();
    }
    /// Shift one rune into (up) or out of a domain, keeping 12.
    pub fn rune_step(&mut self, dm: Dom, up: bool) {
        let doms = self.doms();
        if doms.len() < 2 || !doms.contains(&dm) {
            return;
        }
        let rune = |d: Dom| catalog().by_name(&format!("{} Rune", d.name())).unwrap();
        let n = |s: &Self, d: Dom| s.deck.runes.iter().filter(|x| x.0 == rune(d)).map(|x| x.1).sum::<u32>();
        let others: Vec<Dom> = doms.iter().copied().filter(|x| *x != dm).collect();
        if up {
            let Some(from) = others.iter().copied().filter(|&o| n(self, o) > 0).max_by_key(|&o| n(self, o)) else {
                return;
            };
            bump(&mut self.deck.runes, rune(from), -1);
            bump(&mut self.deck.runes, rune(dm), 1);
        } else {
            if n(self, dm) == 0 {
                return;
            }
            let to = others.iter().copied().min_by_key(|&o| n(self, o)).unwrap();
            bump(&mut self.deck.runes, rune(dm), -1);
            bump(&mut self.deck.runes, rune(to), 1);
        }
        self.runes_auto = false;
        let pool = self.pool();
        self.issues = sealed::validate(&self.deck, &self.doms(), &pool);
    }
    /// The pool cards the filters show, in a stable order.
    pub fn shown(&self, pool: &Pool) -> Vec<usize> {
        let order = |c: &CardData| match c.ctype.as_str() {
            "Legend" => 0,
            "Unit" => 1,
            "Spell" => 2,
            "Gear" => 3,
            "Battlefield" => 4,
            _ => 5,
        };
        let mut v: Vec<usize> = pool
            .cards
            .iter()
            .map(|x| x.0)
            .filter(|&i| {
                let c = cd(i);
                let ok = match self.ty {
                    1 => c.is_unit(),
                    2 => c.ctype == "Spell",
                    3 => c.ctype == "Gear",
                    4 => c.is_legend(),
                    5 => c.is_battlefield(),
                    _ => true,
                };
                if !ok {
                    return false;
                }
                if self.domf != 0 && !c.doms().iter().any(|d| self.domf & (1 << dom_ix(*d)) != 0) {
                    return false;
                }
                if self.cost > 0 {
                    let e = c.energy.unwrap_or(-1);
                    if self.cost == 8 {
                        if e < 7 {
                            return false;
                        }
                    } else if e != self.cost as i32 - 1 {
                        return false;
                    }
                }
                true
            })
            .collect();
        v.sort_by_key(|&i| {
            let c = cd(i);
            (
                order(c),
                c.domains.first().map(|d| dom_ix(Dom::parse(d).unwrap_or(Dom::Fury))).unwrap_or(9),
                c.energy.unwrap_or(0),
                c.full.clone(),
            )
        });
        v
    }
}

impl App {
    fn lg_save(&mut self, now: f64) {
        if self.lg.nosave {
            return;
        }
        if let Some(l) = &self.lg.run {
            if let Err(e) = save(l) {
                self.toast(format!("Couldn't save the league run: {e}"), OPP, now);
            }
        }
    }
    pub(super) fn open_league(&mut self) {
        if !self.lg.loaded {
            self.lg.loaded = true;
            if self.lg.run.is_none() {
                self.lg.run = load();
            }
        }
        self.lg.view = View::Hub;
        self.lg.armed = None;
        self.screen = Screen::League;
    }
    /// The screen to show after a league game or match.
    pub(super) fn league_after_game(&mut self, now: f64) {
        self.mtch = None;
        self.screen = Screen::League;
        self.lg.view = View::Hub;
        let Some(l) = &self.lg.run else { return };
        let msg = match (&l.current, l.history.last()) {
            (Some(c), _) => format!("Game {} next · you {}–{} against {}.", c.game_no(), c.wins(), c.losses(), c.opp),
            (None, Some(m)) => {
                let (w, lo) = (m.games.iter().filter(|&&x| x).count(), m.games.iter().filter(|&&x| !x).count());
                if l.over() {
                    format!("Third loss: the run ends at {}–{}.", l.wins, l.losses)
                } else if m.won {
                    format!("You won the match {w}–{lo}: two prize packs.")
                } else {
                    format!("You lost the match {lo}–{w}: one prize pack.")
                }
            }
            _ => return,
        };
        self.toast(msg, GOLD2, now);
    }

    /// Start (or continue) the match in progress: the battlefield screen for the next game.
    pub(super) fn league_play(&mut self, now: f64) {
        let (you, foe) = self.seats();
        let Some(l) = self.lg.run.as_mut() else { return };
        if l.prizes > 0 {
            self.toast("Open your prize packs first.".into(), WARN, now);
            return;
        }
        if !l.deck_ok() {
            self.toast("Your deck isn't legal yet: open the builder to fix it.".into(), WARN, now);
            return;
        }
        let cur = l.opponent().clone();
        let (mine, _) = l.deck();
        let (theirs, _) = cur.opp_deck();
        let bf_left = l.my_bf_options();
        let key_ix = |k: &String| {
            catalog()
                .by_code(k)
                .or_else(|| catalog().cards.iter().position(|c| c.key == *k))
                .unwrap_or_else(sealed::blank_bf)
        };
        let mut decks = [Deck::default(), Deck::default()];
        decks[you] = mine;
        decks[foe] = theirs;
        // every battlefield in your pool (one of each) and a blank, for the pick screen
        let mut all: Vec<usize> = l.pool().battlefields();
        all.dedup();
        all.retain(|&b| catalog().cid(b).is_some());
        all.push(sealed::blank_bf());
        decks[you].bfs = all;
        let mut results = vec![];
        let mut used = [vec![], vec![]];
        for (k, &w) in cur.games.iter().enumerate() {
            let (mb, ab) = (
                cur.my_used.get(k).map(key_ix).unwrap_or_else(sealed::blank_bf),
                cur.opp_used.get(k).map(key_ix).unwrap_or_else(sealed::blank_bf),
            );
            results.push((if w { you } else { foe }, mb, ab));
            used[you].push(mb);
            used[foe].push(ab);
        }
        let mut wins = [0; 2];
        wins[you] = cur.wins();
        wins[foe] = cur.losses();
        // game 1: a coin flip; then the loser chooses (the AI goes first when it lost)
        let first = match cur.games.last() {
            None => Some(if ((now * 1000.0) as u64).is_multiple_of(2) { you } else { foe }),
            Some(true) => Some(foe),
            Some(false) => None,
        };
        let ai = match_ui::AiPrep { deck: decks[foe].clone(), swaps: 0, bf: cur.opp_bf() };
        let m = match_ui::Match {
            id: match_ui::match_id(),
            bo3: true,
            game_no: cur.game_no(),
            wins,
            results,
            registered: decks.clone(),
            decks,
            lib: [0, 0],
            used,
            seen: vec![],
            seen_bfs: vec![],
            my_pick: None,
            first,
            ai_job: None,
            ai: Some(ai),
            side_sel: None,
            side_scroll: [0.0; 2],
            meta_note: None,
            recorded: false,
            league: Some(cur.opp.clone()),
            bf_left: bf_left.clone(),
        };
        self.mtch = Some(m);
        if let Some(m) = self.mtch.as_mut() {
            if bf_left.len() == 1 {
                m.my_pick = Some(bf_left[0]);
            }
        }
        self.goldfish = None;
        self.lg_save(now);
        self.screen = Screen::Setup;
    }
    /// A league game just ended (called once per game, from `record_game`).
    pub(super) fn league_record(&mut self, won: bool, my_bf: usize, opp_bf: usize, now: f64) {
        let Some(l) = self.lg.run.as_mut() else { return };
        l.record_game(won, my_bf, opp_bf);
        self.lg_save(now);
    }

    pub(super) fn on_league_btn(&mut self, b: Btn, now: f64) {
        if !matches!(b, Btn::LgNew | Btn::LgConcede) {
            self.lg.armed = None;
        }
        match b {
            Btn::League => self.open_league(),
            Btn::LgBack => match self.lg.view {
                View::Build => {
                    self.league_keep_deck(now);
                    self.lg.view = View::Hub;
                }
                View::Packs => self.lg.view = self.lg.then,
                _ => {
                    self.screen = Screen::Menu;
                }
            },
            Btn::LgNew => {
                let active = self.lg.run.as_ref().is_some_and(|l| !l.over());
                if active && self.lg.armed != Some(Btn::LgNew) {
                    self.lg.armed = Some(Btn::LgNew);
                    return;
                }
                self.lg.armed = None;
                let seed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(7);
                self.lg.run = Some(League::new(seed, now_secs()));
                self.lg.deck = Deck::default();
                self.lg.runes_auto = true;
                self.lg.changed();
                self.lg_save(now);
                let n = self.lg.run.as_ref().map_or(0, |l| l.opened.len());
                self.lg.show = (0..n).collect();
                self.lg.at = 0;
                self.lg.then = View::Build;
                self.lg.view = View::Packs;
                self.lg.pk = Default::default();
            }
            Btn::LgBuild => {
                self.lg.load_deck();
                self.lg.scroll = [0.0; 3];
                self.lg.view = View::Build;
                self.ph.sub = 0;
                self.ph.scroll.remove(&super::phone::pg::LG_POOL);
                self.ph.scroll.remove(&super::phone::pg::LG_DECK);
            }
            Btn::LgPlay => self.league_play(now),
            Btn::LgConcede => {
                if self.lg.armed != Some(Btn::LgConcede) {
                    self.lg.armed = Some(Btn::LgConcede);
                    return;
                }
                self.lg.armed = None;
                if let Some(l) = self.lg.run.as_mut() {
                    l.concede();
                }
                self.lg_save(now);
                self.league_after_game(now);
            }
            Btn::LgPrizes => self.lg.view = View::Prize,
            Btn::LgSet(k) => {
                let Some(l) = self.lg.run.as_mut() else { return };
                if l.open_prize(SETS[k as usize % SETS.len()].0).is_none() {
                    return;
                }
                let n = l.opened.len();
                let more = l.prizes > 0;
                self.lg_save(now);
                self.lg.show = vec![n - 1];
                self.lg.at = 0;
                self.lg.pk = Default::default();
                self.lg.then = if more { View::Prize } else { View::Build };
                if !more {
                    self.lg.load_deck();
                }
                self.lg.view = View::Packs;
            }
            Btn::LgNext => {
                self.lg.pk = Default::default();
                if self.lg.at + 1 < self.lg.show.len() {
                    self.lg.at += 1;
                } else {
                    self.lg.view = self.lg.then;
                    if self.lg.then == View::Build {
                        self.lg.load_deck();
                    }
                }
            }
            Btn::LgTear => self.pack_tear(now),
            Btn::LgFlip => self.pack_flip(now),
            Btn::LgRevealAll => self.pack_reveal_all(now),
            Btn::LgAll => {
                self.lg.pk = Default::default();
                self.lg.view = self.lg.then;
                if self.lg.then == View::Build {
                    self.lg.load_deck();
                }
            }
            Btn::LgAdd(i) => {
                if let Err(e) = self.lg.add(i) {
                    self.toast(e, WARN, now);
                }
            }
            Btn::LgRem(i) => self.lg.remove(i),
            Btn::LgChamp(i) => self.lg.make_champ(i),
            Btn::LgType(t) => {
                self.lg.ty = t;
                self.lg.scroll[0] = 0.0;
            }
            Btn::LgDom(k) => {
                self.lg.domf ^= 1 << k;
                self.lg.scroll[0] = 0.0;
            }
            Btn::LgCost(k) => {
                self.lg.cost = k;
                self.lg.scroll[0] = 0.0;
            }
            Btn::LgRune(k, up) => self.lg.rune_step(Dom::ALL[k as usize % 6], up),
            Btn::LgRuneAuto => {
                self.lg.runes_auto = true;
                self.lg.changed();
            }
            Btn::LgAuto => {
                let pool = self.lg.pool();
                let (d, _) = sealed::auto_build(&pool);
                self.lg.deck = d;
                self.lg.runes_auto = true;
                self.lg.changed();
                self.toast("Built the strongest deck the AI can see in your pool. Make it yours.".into(), ME, now);
            }
            Btn::LgClear => {
                self.lg.deck = Deck::default();
                self.lg.runes_auto = true;
                self.lg.changed();
            }
            Btn::LgDone => {
                self.league_keep_deck(now);
                self.lg.view = View::Hub;
            }
            _ => {}
        }
    }
    /// Save the builder's deck to the run (legal or not: the hub says what's wrong).
    pub(super) fn league_keep_deck(&mut self, now: f64) {
        let doms = self.lg.doms();
        let d = self.lg.deck.clone();
        if let Some(l) = self.lg.run.as_mut() {
            l.set_deck(&d, &doms);
        }
        self.lg_save(now);
    }

    pub(super) fn league_input(
        &mut self,
        ctx: &egui::Context,
        resp: &egui::Response,
        pointer: Option<Pos2>,
        fr: &Frame,
        now: f64,
    ) {
        let top = |pos: Pos2| -> Option<Hit> { super::phone::pick(pos, &fr.hits) };
        self.pack_tick(now);
        self.pack_drag(ctx, resp, pointer, fr, now);
        if self.lg.view == View::Packs && ctx.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)) {
            self.pack_key(now);
        }
        if let Some(pos) = pointer {
            let dy = ctx.input(|i| i.smooth_scroll_delta.y);
            if dy != 0.0 {
                for (r, k, mx) in &fr.bscroll {
                    if r.contains(pos) && *k < 3 {
                        self.lg.scroll[*k] = (self.lg.scroll[*k] - dy).clamp(0.0, *mx);
                    }
                }
            }
        }
        if resp.secondary_clicked() && self.lg.view == View::Build {
            if let Some(pos) = pointer {
                if let Some(Hit::Btn(Btn::LgAdd(i))) | Some(Hit::Btn(Btn::LgRem(i))) = top(pos) {
                    self.lg.remove(i);
                }
            }
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.on_league_btn(Btn::LgBack, now);
        }
        if resp.clicked() {
            if let Some(pos) = pointer {
                if let Some(Hit::Btn(b)) = top(pos) {
                    self.on_menu_btn(b, ctx, now);
                }
            }
        }
    }

    // ------------------------------------------------------------------ drawing
    pub(super) fn draw_league(&self, p: &Painter, full: Rect, now: f64, fr: &mut Frame) {
        let phone = self.form.phone();
        match self.lg.view {
            View::Hub if phone => self.draw_league_hub_phone(p, full, fr),
            View::Prize if phone => self.draw_league_prize_phone(p, full, fr),
            View::Build if phone => self.draw_league_build_phone(p, full, fr),
            View::Hub => self.draw_league_hub(p, full, fr),
            View::Packs => self.draw_pack_opening(p, full, now, fr),
            View::Prize => self.draw_league_prize(p, full, fr),
            View::Build => self.draw_league_build(p, full, fr),
        }
        self.draw_notices(p, full, now);
    }

    /// The league's page header: "Sealed League" on the hub, "Sealed League › <view>" elsewhere.
    /// Returns the header row, widened so `right() - 20` is the page's right margin.
    pub(super) fn lg_bar(&self, p: &Painter, full: Rect, title: &str, sub: &str, fr: &mut Frame) -> Rect {
        use super::shell::MARGIN;
        let crumb = if self.lg.view == View::Hub { None } else { Some(("Sealed League", Btn::LgBack)) };
        let (row, _) =
            self.page_head(p, full.left() + MARGIN, full.right() - MARGIN - 380.0, full.top(), crumb, title, sub, fr);
        Rect::from_min_max(pos2(full.left(), row.top()), pos2(full.right() - MARGIN + 20.0, row.bottom()))
    }

    fn draw_league_hub(&self, p: &Painter, full: Rect, fr: &mut Frame) {
        let hov = |h: Hit| self.cur_hover == Some(h);
        let bar = self.lg_bar(
            p,
            full,
            "Sealed League",
            "Best of 3 vs Normal AI · a pack per match, one more per win · out at 3 losses",
            fr,
        );
        let w = full.width() - super::shell::MARGIN * 2.0;
        let x0 = full.left() + super::shell::MARGIN;
        let Some(l) = &self.lg.run else {
            let r = Rect::from_center_size(
                pos2(full.center().x, (bar.bottom() + full.bottom()) / 2.0 - 20.0),
                vec2(w.min(720.0), 380.0),
            );
            frame(p, r, true);
            heading(p, pos2(r.left() + 32.0, r.top() + 40.0), "A new run", 26.0, Some(r.right() - 32.0));
            let rules = "You open 2 packs of each set: Origins, Spiritforged, Unleashed, Vendetta and Radiance. Build a Sealed deck from them: 25 cards or more, up to three domains, any Legend and any champion from your pool (or none), and as many copies as you opened.\n\nEach match is a Best of 3 against a Normal AI that opened as many packs as you. You get a pack for playing and one more for winning, and you choose the set. Rebuild between games and between matches. Three lost matches end the run.";
            text_wrap(
                p,
                pos2(r.left() + 32.0, r.top() + 72.0),
                r.width() - 64.0,
                rules,
                body(15.0),
                TXT,
                0.0,
                r.center(),
            );
            let br = Rect::from_min_size(pos2(r.right() - 32.0 - 260.0, r.bottom() - 32.0 - 56.0), vec2(260.0, 56.0));
            button_look(p, br, "Open 10 Packs", accent(), ON_ACCENT, hov(Hit::Btn(Btn::LgNew)), true, 0.0);
            fr.hits.push((br, Hit::Btn(Btn::LgNew), false));
            return;
        };
        // new run, top right (asks twice while a run is going)
        let armed = self.lg.armed == Some(Btn::LgNew);
        let nr = Rect::from_min_size(pos2(bar.right() - 20.0 - 170.0, bar.center().y - 18.0), vec2(170.0, 36.0));
        button_look(
            p,
            nr,
            if armed { "Sure? Click Again" } else { "New Run" },
            if armed { red() } else { ghost() },
            TXT,
            hov(Hit::Btn(Btn::LgNew)),
            true,
            0.0,
        );
        fr.hits.push((nr, Hit::Btn(Btn::LgNew), false));
        fr.tip(nr, "Throws this run away and opens 10 new packs.");
        let body_r = Rect::from_min_max(pos2(x0, bar.bottom()), pos2(x0 + w, full.bottom() - super::shell::MARGIN));
        let lw = (w * 0.36).clamp(320.0, 430.0);
        let left = Rect::from_min_size(body_r.min, vec2(lw, body_r.height()));
        let right = Rect::from_min_max(pos2(left.right() + 20.0, body_r.top()), body_r.max);
        // ---------------- record
        panel(p, left, 12.0, LINE);
        label(p, pos2(left.left() + 22.0, left.top() + 24.0), Align2::LEFT_CENTER, "Record", 11.0, DIM);
        let rec = text_rot(
            p,
            pos2(left.left() + 22.0, left.top() + 74.0),
            Align2::LEFT_CENTER,
            &format!("{} – {}", l.wins, l.losses),
            display(56.0),
            GOLD2,
            0.0,
        );
        let lr = label(p, pos2(rec.right() + 28.0, left.top() + 60.0), Align2::LEFT_CENTER, "Losses", 10.0, DIM);
        for k in 0..LIVES {
            let c = pos2(lr.left() + 9.0 + k as f32 * 26.0, left.top() + 88.0);
            if k < l.losses {
                p.circle_filled(c, 9.0, OPP);
            } else {
                p.circle_stroke(c, 8.0, Stroke::new(1.5, alpha(OPP, 0.7)));
            }
        }
        fr.tip(
            Rect::from_min_size(pos2(lr.left(), left.top() + 50.0), vec2(90.0, 50.0)),
            "The run ends at the third lost match.",
        );
        let pool = l.pool();
        let pr = text_rot(
            p,
            pos2(left.left() + 22.0, left.top() + 124.0),
            Align2::LEFT_CENTER,
            &format!("{} packs · {} cards in your pool", l.packs(), pool.size()),
            body(14.0),
            TXT,
            0.0,
        );
        let _ = pr;
        let by_set: Vec<String> =
            SETS.iter().map(|(s, _)| format!("{s} {}", l.opened.iter().filter(|x| x.set == *s).count())).collect();
        text_rot(
            p,
            pos2(left.left() + 22.0, left.top() + 146.0),
            Align2::LEFT_CENTER,
            &clip_text(p, &by_set.join(" · "), body(12.5), left.width() - 44.0),
            body(12.5),
            DIM,
            0.0,
        );
        heading(p, pos2(left.left() + 22.0, left.top() + 186.0), "Matches", 18.0, Some(left.right() - 22.0));
        let list = Rect::from_min_max(
            pos2(left.left() + 14.0, left.top() + 206.0),
            pos2(left.right() - 14.0, left.bottom() - 14.0),
        );
        let lp = p.with_clip_rect(list.intersect(p.clip_rect()));
        let rowh = 46.0;
        let mut rows: Vec<(String, String, Option<bool>)> = l
            .history
            .iter()
            .enumerate()
            .map(|(k, m)| {
                let (w, lo) = (m.games.iter().filter(|&&x| x).count(), m.games.iter().filter(|&&x| !x).count());
                (format!("{}. {}", k + 1, m.opp), format!("{} {w}–{lo}", if m.won { "W" } else { "L" }), Some(m.won))
            })
            .collect();
        if let Some(c) = &l.current {
            rows.push((
                format!("{}. {}", l.history.len() + 1, c.opp),
                format!("{}–{} now", c.wins(), c.losses()),
                None,
            ));
        }
        rows.reverse();
        let total = rows.len() as f32 * (rowh + 6.0);
        let mx = (total - list.height()).max(0.0);
        let sc = self.lg.scroll[2].min(mx);
        if rows.is_empty() {
            text_wrap(
                &lp,
                pos2(list.left() + 8.0, list.top() + 8.0),
                list.width() - 16.0,
                "No matches yet.",
                body(13.5),
                DIM,
                0.0,
                list.center(),
            );
        }
        for (k, (a, b, won)) in rows.iter().enumerate() {
            let r = Rect::from_min_size(
                pos2(list.left(), list.top() - sc + k as f32 * (rowh + 6.0)),
                vec2(list.width(), rowh),
            );
            row_box(&lp, r, won.is_none(), false);
            let col = match won {
                Some(true) => OK,
                Some(false) => OPP,
                None => WARN,
            };
            text_rot(
                &lp,
                pos2(r.left() + 14.0, r.center().y),
                Align2::LEFT_CENTER,
                &clip_text(p, a, bold(14.0), r.width() - 130.0),
                bold(14.0),
                TXT,
                0.0,
            );
            text_rot(&lp, pos2(r.right() - 14.0, r.center().y), Align2::RIGHT_CENTER, b, bold(14.0), col, 0.0);
        }
        fr.bscroll.push((list, 2, mx));
        // ---------------- your deck
        let dh = (right.height() * 0.56).clamp(280.0, 400.0);
        let dr = Rect::from_min_size(right.min, vec2(right.width(), dh));
        panel(p, dr, 3.0, LINE);
        label(p, pos2(dr.left() + 22.0, dr.top() + 24.0), Align2::LEFT_CENTER, "Your deck", 11.0, ME);
        let (d, doms) = l.deck();
        let fh = (dh - 70.0).min(210.0);
        let fw = fh / 1.4;
        let mut x = dr.left() + 22.0;
        for (lab, slot) in [("LEGEND", d.legend), ("CHAMPION", d.champion)] {
            let cr = Rect::from_min_size(pos2(x, dr.top() + 46.0), vec2(fw, fh));
            match slot {
                Some(i) => {
                    cat_face_code(p, cr, cd(i), &cd(i).key, CardLook { ribbon: Some(lab), ..Default::default() });
                    fr.hits.push((cr, Hit::Cat(i), false));
                }
                None => {
                    card_slot(p, cr);
                    text_wrap(
                        p,
                        pos2(cr.left() + 8.0, cr.center().y - 18.0),
                        fw - 16.0,
                        if lab == "LEGEND" { "No Legend" } else { "No Chosen Champion" },
                        body(12.5),
                        DIM,
                        0.0,
                        cr.center(),
                    );
                }
            }
            x += fw + 14.0;
        }
        let tx = x + 10.0;
        let title = d.legend.map(|l| cd(l).full.clone()).unwrap_or_else(|| {
            if doms.is_empty() {
                "No deck yet".into()
            } else {
                doms.iter().map(|d| d.name()).collect::<Vec<_>>().join(" / ")
            }
        });
        let twd = dr.right() - 22.0 - tx;
        text_rot(
            p,
            pos2(tx, dr.top() + 62.0),
            Align2::LEFT_CENTER,
            &clip_text(p, &title, display(24.0), twd),
            display(24.0),
            GOLD2,
            0.0,
        );
        dots(p, pos2(tx + 8.0, dr.top() + 94.0), &doms, 7.0);
        let issues = sealed::validate(&d, &doms, &pool);
        let errs: Vec<&Issue> = issues.iter().filter(|x| x.error).collect();
        let runes: Vec<String> =
            d.runes.iter().map(|&(r, n)| format!("{n} {}", cd(r).name.trim_end_matches(" Rune"))).collect();
        let mut kinds = [0u32; 3];
        for (i, k) in d.main_with_champion() {
            let c = cd(i);
            kinds[if c.is_unit() {
                0
            } else if c.ctype == "Spell" {
                1
            } else {
                2
            }] += k;
        }
        let line = format!("{} cards: {} units, {} spells, {} gear", d.main_count(), kinds[0], kinds[1], kinds[2]);
        text_rot(
            p,
            pos2(tx, dr.top() + 122.0),
            Align2::LEFT_CENTER,
            &clip_text(p, &line, body(14.0), twd),
            body(14.0),
            TXT,
            0.0,
        );
        let rl = format!("Runes: {}", if runes.is_empty() { "—".into() } else { runes.join(" · ") });
        text_rot(
            p,
            pos2(tx, dr.top() + 144.0),
            Align2::LEFT_CENTER,
            &clip_text(p, &rl, body(14.0), twd),
            body(14.0),
            TXT,
            0.0,
        );
        let (st, sc) = if d.main_count() == 0 {
            ("Build a deck from your pool to start playing.".to_string(), WARN)
        } else if let Some(e) = errs.first() {
            (e.msg.clone(), OPP)
        } else {
            ("Legal and ready.".into(), OK)
        };
        text_wrap(p, pos2(tx, dr.top() + 164.0), twd, &st, body(13.5), sc, 0.0, dr.center());
        let br = Rect::from_min_size(pos2(dr.right() - 22.0 - 190.0, dr.bottom() - 22.0 - 46.0), vec2(190.0, 46.0));
        button_look(
            p,
            br,
            if d.main_count() == 0 { "BUILD DECK" } else { "EDIT DECK" },
            if d.main_count() == 0 || !errs.is_empty() { accent() } else { slate() },
            if d.main_count() == 0 || !errs.is_empty() { ON_ACCENT } else { TXT },
            hov(Hit::Btn(Btn::LgBuild)),
            true,
            0.0,
        );
        fr.hits.push((br, Hit::Btn(Btn::LgBuild), false));
        // ---------------- next
        let nx = Rect::from_min_max(pos2(right.left(), dr.bottom() + 20.0), right.max);
        panel(p, nx, 12.0, LINE);
        label(p, pos2(nx.left() + 22.0, nx.top() + 24.0), Align2::LEFT_CENTER, "Next", 11.0, DIM);
        let big = Rect::from_min_size(pos2(nx.right() - 22.0 - 260.0, nx.bottom() - 22.0 - 56.0), vec2(260.0, 56.0));
        let msg_w = nx.width() - 44.0;
        let legal = errs.is_empty() && d.main_count() > 0;
        if l.over() {
            text_rot(
                p,
                pos2(nx.left() + 22.0, nx.top() + 58.0),
                Align2::LEFT_CENTER,
                &format!("Run over at {}–{}", l.wins, l.losses),
                display(26.0),
                OPP,
                0.0,
            );
            text_wrap(
                p,
                pos2(nx.left() + 22.0, nx.top() + 82.0),
                msg_w,
                &format!("{} packs opened over {} matches. Start again with 10 new packs.", l.packs(), l.history.len()),
                body(14.0),
                TXT,
                0.0,
                nx.center(),
            );
            button_look(p, big, "START A NEW RUN", accent(), ON_ACCENT, hov(Hit::Btn(Btn::LgNew)), true, 0.0);
            fr.hits.push((big, Hit::Btn(Btn::LgNew), false));
        } else if l.prizes > 0 {
            text_rot(
                p,
                pos2(nx.left() + 22.0, nx.top() + 58.0),
                Align2::LEFT_CENTER,
                &format!("{} prize pack{} to open", l.prizes, if l.prizes == 1 { "" } else { "s" }),
                display(26.0),
                GOLD2,
                0.0,
            );
            text_wrap(
                p,
                pos2(nx.left() + 22.0, nx.top() + 82.0),
                msg_w,
                "Pick a set for each, then rebuild before the next match.",
                body(14.0),
                TXT,
                0.0,
                nx.center(),
            );
            button_look(p, big, "OPEN PRIZE PACKS", accent(), ON_ACCENT, hov(Hit::Btn(Btn::LgPrizes)), true, 0.0);
            fr.hits.push((big, Hit::Btn(Btn::LgPrizes), false));
        } else {
            let (head, sub) = match &l.current {
                Some(c) if !c.games.is_empty() => (
                    format!("Match {} · game {}", l.history.len() + 1, c.game_no()),
                    format!(
                        "You {}–{} against {}. Rebuild if you like, then pick a battlefield.",
                        c.wins(),
                        c.losses(),
                        c.opp
                    ),
                ),
                Some(c) => (format!("Match {}", l.history.len() + 1), format!("Against {}. Best of 3.", c.opp)),
                None => (
                    format!("Match {}", l.history.len() + 1),
                    format!("A Normal AI with {} packs of its own. Best of 3.", l.packs()),
                ),
            };
            text_rot(p, pos2(nx.left() + 22.0, nx.top() + 58.0), Align2::LEFT_CENTER, &head, display(26.0), GOLD2, 0.0);
            text_wrap(p, pos2(nx.left() + 22.0, nx.top() + 82.0), msg_w, &sub, body(14.0), TXT, 0.0, nx.center());
            let going = l.current.as_ref().is_some_and(|c| !c.games.is_empty());
            button_look(
                p,
                big,
                if going { "CONTINUE MATCH" } else { "PLAY MATCH" },
                accent(),
                ON_ACCENT,
                hov(Hit::Btn(Btn::LgPlay)),
                legal,
                0.0,
            );
            if legal {
                fr.hits.push((big, Hit::Btn(Btn::LgPlay), false));
            } else {
                fr.tip(big, "Build a legal deck first.");
            }
            if l.current.is_some() {
                let armed = self.lg.armed == Some(Btn::LgConcede);
                let cr = Rect::from_min_size(pos2(big.left() - 12.0 - 180.0, big.top()), vec2(180.0, 56.0));
                button_look(
                    p,
                    cr,
                    if armed { "SURE? CLICK AGAIN" } else { "CONCEDE MATCH" },
                    if armed { red() } else { slate() },
                    TXT,
                    hov(Hit::Btn(Btn::LgConcede)),
                    true,
                    0.0,
                );
                fr.hits.push((cr, Hit::Btn(Btn::LgConcede), false));
                fr.tip(cr, "Counts as a lost match (you still get the pack for playing).");
            }
        }
    }

    fn draw_league_prize(&self, p: &Painter, full: Rect, fr: &mut Frame) {
        let hov = |h: Hit| self.cur_hover == Some(h);
        let Some(l) = &self.lg.run else { return };
        let sub = format!(
            "{} to open · choose a set for this one",
            if l.prizes == 1 { "1 pack".to_string() } else { format!("{} packs", l.prizes) }
        );
        let bar = self.lg_bar(p, full, "Prize packs", &sub, fr);
        let w = (full.width() - 96.0).min(1180.0);
        let x0 = full.center().x - w / 2.0;
        let gap = 20.0;
        let tw = (w - gap * 4.0) / 5.0;
        let th = (full.bottom() - bar.bottom() - 120.0).min(300.0);
        let y = bar.bottom() + (full.bottom() - bar.bottom() - th) / 2.0 - 20.0;
        for (k, (code, name)) in SETS.iter().enumerate() {
            let r = Rect::from_min_size(pos2(x0 + k as f32 * (tw + gap), y), vec2(tw, th));
            let h = hov(Hit::Btn(Btn::LgSet(k as u8)));
            panel(p, r, 3.0, if h { GOLD } else { LINE });
            text_rot(
                p,
                pos2(r.center().x, r.top() + 46.0),
                Align2::CENTER_CENTER,
                code,
                display(34.0),
                if h { GOLD2 } else { GOLD },
                0.0,
            );
            divider(p, pos2(r.center().x, r.top() + 76.0), (tw / 2.0 - 24.0).max(20.0), GOLD_DK);
            text_rot(
                p,
                pos2(r.center().x, r.top() + 104.0),
                Align2::CENTER_CENTER,
                &clip_text(p, name, bold(17.0), tw - 16.0),
                bold(17.0),
                TXT,
                0.0,
            );
            let opened = l.opened.iter().filter(|x| x.set == *code).count();
            let pool = l.pool();
            let in_set = pool.cards.iter().filter(|x| sealed::in_set(cd(x.0), code)).count();
            let total = catalog()
                .deckable()
                .filter(|(i, c)| !c.is_rune() && catalog().cid(*i).is_some() && sealed::in_set(c, code))
                .count();
            text_wrap(
                p,
                pos2(r.left() + 16.0, r.top() + 134.0),
                tw - 32.0,
                &format!("{total} cards in the set. You have {in_set} of them."),
                body(13.0),
                DIM,
                0.0,
                r.center(),
            );
            label(
                p,
                pos2(r.center().x, r.bottom() - 40.0),
                Align2::CENTER_CENTER,
                &format!("{opened} opened"),
                10.0,
                DIM,
            );
            fr.hits.push((r, Hit::Btn(Btn::LgSet(k as u8)), false));
        }
    }

    fn draw_league_build(&self, p: &Painter, full: Rect, fr: &mut Frame) {
        let hov = |h: Hit| self.cur_hover == Some(h);
        let lg = &self.lg;
        let pool = lg.pool();
        let errs = lg.issues.iter().filter(|x| x.error).count();
        let bar = self.lg_bar(p, full, "Sealed Deck", "", fr);
        let done = Rect::from_min_size(pos2(bar.right() - 20.0 - 130.0, bar.center().y - 20.0), vec2(130.0, 40.0));
        button_look(p, done, "Done", accent(), ON_ACCENT, hov(Hit::Btn(Btn::LgDone)), true, 0.0);
        fr.hits.push((done, Hit::Btn(Btn::LgDone), false));
        let auto = Rect::from_min_size(pos2(done.left() - 10.0 - 130.0, done.top()), vec2(130.0, 40.0));
        button_look(p, auto, "Auto-Build", slate(), TXT, hov(Hit::Btn(Btn::LgAuto)), true, 0.0);
        fr.hits.push((auto, Hit::Btn(Btn::LgAuto), false));
        fr.tip(auto, "Replaces the deck with the one the AI would build from your pool.");
        let clr = Rect::from_min_size(pos2(auto.left() - 10.0 - 80.0, done.top()), vec2(80.0, 40.0));
        button_look(p, clr, "Clear", ghost(), TXT, hov(Hit::Btn(Btn::LgClear)), true, 0.0);
        fr.hits.push((clr, Hit::Btn(Btn::LgClear), false));
        let (st, stc) = if lg.deck.main_count() == 0 && lg.deck.legend.is_none() {
            ("EMPTY".to_string(), DIM)
        } else if errs > 0 {
            (format!("{errs} PROBLEM{}", if errs == 1 { "" } else { "S" }), OPP)
        } else {
            ("LEGAL".into(), OK)
        };
        label(p, pos2(clr.left() - 20.0, bar.center().y), Align2::RIGHT_CENTER, &st, 11.0, stc);
        // ---------------- columns
        let body_r = Rect::from_min_max(
            pos2(full.left() + super::shell::MARGIN, bar.bottom()),
            pos2(full.right() - super::shell::MARGIN, full.bottom() - super::shell::MARGIN),
        );
        let w = body_r.width();
        let right_w = (w * 0.22).clamp(250.0, 330.0);
        let deck_w = (w * 0.25).clamp(280.0, 360.0);
        let browse = Rect::from_min_size(body_r.min, vec2(w - right_w - deck_w - 32.0, body_r.height()));
        let deckr = Rect::from_min_size(pos2(browse.right() + 16.0, body_r.top()), vec2(deck_w, body_r.height()));
        let right = Rect::from_min_max(pos2(deckr.right() + 16.0, body_r.top()), body_r.max);
        // ---- pool browser
        panel(p, browse, 14.0, LINE);
        let inner = browse.shrink(14.0);
        let tw = (inner.width() - 6.0 * 5.0) / 6.0;
        for (k, t) in TYPES.iter().enumerate() {
            let br = Rect::from_min_size(pos2(inner.left() + k as f32 * (tw + 6.0), inner.top()), vec2(tw, 30.0));
            button_look(
                p,
                br,
                &clip_text(p, t, bold(12.0), tw - 8.0),
                if lg.ty == k as u8 { selected() } else { option() },
                if lg.ty == k as u8 { GOLD2 } else { TXT },
                hov(Hit::Btn(Btn::LgType(k as u8))),
                true,
                0.0,
            );
            fr.hits.push((br, Hit::Btn(Btn::LgType(k as u8)), false));
        }
        let y2 = inner.top() + 38.0;
        let mut x = inner.left();
        for (k, d) in Dom::ALL.iter().enumerate() {
            let br = Rect::from_min_size(pos2(x, y2), vec2(30.0, 30.0));
            let on = lg.domf & (1 << k) != 0;
            button_look(
                p,
                br,
                "",
                if on { selected() } else { option() },
                TXT,
                hov(Hit::Btn(Btn::LgDom(k as u8))),
                true,
                0.0,
            );
            p.circle_filled(
                br.center(),
                if on { 8.0 } else { 6.0 },
                if on { dom_color(Some(*d)) } else { alpha(dom_color(Some(*d)), 0.55) },
            );
            if on {
                p.circle_stroke(br.center(), 10.0, Stroke::new(1.2, GOLD2));
            }
            fr.hits.push((br, Hit::Btn(Btn::LgDom(k as u8)), false));
            fr.tip(br, d.name());
            x += 34.0;
        }
        x += 10.0;
        // the cost filter wraps under the domains when the column is narrow
        let y2 = if (inner.right() - x - 40.0) / 9.0 < 28.0 {
            x = inner.left();
            y2 + 38.0
        } else {
            y2
        };
        let lr = text_rot(p, pos2(x, y2 + 15.0), Align2::LEFT_CENTER, "COST", bold(10.0), DIM, 0.0);
        x = lr.right() + 6.0;
        let cw = ((inner.right() - x) / 9.0 - 3.0).max(18.0);
        for (k, c) in COSTS.iter().enumerate() {
            let br = Rect::from_min_size(pos2(x, y2), vec2(cw, 30.0));
            button_look(
                p,
                br,
                &clip_text(p, c, bold(11.5), cw - 2.0),
                if lg.cost == k as u8 { selected() } else { option() },
                if lg.cost == k as u8 { GOLD2 } else { TXT },
                hov(Hit::Btn(Btn::LgCost(k as u8))),
                true,
                0.0,
            );
            fr.hits.push((br, Hit::Btn(Btn::LgCost(k as u8)), false));
            x += cw + 3.0;
        }
        let shown = lg.shown(&pool);
        let y3 = y2 + 40.0;
        let cr = text_rot(
            p,
            pos2(inner.left(), y3 + 6.0),
            Align2::LEFT_CENTER,
            &format!("{} of {} cards in your pool", shown.len(), pool.cards.len()),
            body(12.0),
            DIM,
            0.0,
        );
        fr.tip(cr, "Click to add, right-click to take one out. The badge is how many copies are left.");
        let grid = Rect::from_min_max(pos2(inner.left(), y3 + 20.0), inner.max);
        let gp = p.with_clip_rect(grid.intersect(p.clip_rect()));
        let gap = 10.0;
        let cols = (((grid.width() + gap) / (104.0 + gap)).floor() as usize).max(1);
        let cw = (grid.width() - gap * (cols as f32 - 1.0)) / cols as f32;
        let ch = cw * 1.4;
        let rowh = ch + 26.0;
        let total = shown.len().div_ceil(cols) as f32 * rowh;
        let mx = (total - grid.height()).max(0.0);
        let sc = lg.scroll[0].min(mx);
        let doms = lg.doms();
        for (k, &i) in shown.iter().enumerate() {
            let r = Rect::from_min_size(
                pos2(grid.left() + (k % cols) as f32 * (cw + gap), grid.top() - sc + (k / cols) as f32 * rowh + 4.0),
                vec2(cw, ch),
            );
            if r.bottom() < grid.top() - 30.0 || r.top() > grid.bottom() {
                continue;
            }
            let c = cd(i);
            let left = lg.left(&pool, i);
            let used = lg.in_deck(i);
            let h = hov(Hit::Btn(Btn::LgAdd(i)));
            // a card that would take the deck past three domains is dimmed, not hidden
            let mut with = doms.clone();
            for d in c.doms() {
                if !with.contains(&d) {
                    with.push(d);
                }
            }
            let off = with.len() > 3 && !c.is_battlefield();
            let r2 = if c.is_battlefield() { Rect::from_center_size(r.center(), vec2(cw, cw / 1.4)) } else { r };
            cat_face_code(
                &gp,
                r2,
                c,
                &c.key,
                CardLook {
                    glow: if h {
                        Some(GOLD2)
                    } else if used > 0 {
                        Some(alpha(ME, 0.7))
                    } else {
                        None
                    },
                    dim: left <= 0 || off || c.is_battlefield(),
                    ..Default::default()
                },
            );
            if !c.is_battlefield() {
                badge(
                    &gp,
                    pos2(r.right() - 14.0, r.top() + 14.0),
                    &format!("x{}", left.max(0)),
                    if left > 0 { ME } else { DIM },
                );
            }
            let note = if c.is_battlefield() {
                "picked per game".to_string()
            } else if used > 0 {
                format!("{used} in deck")
            } else {
                String::new()
            };
            if !note.is_empty() {
                gp.text(
                    pos2(r.center().x, r.bottom() + 11.0),
                    Align2::CENTER_CENTER,
                    note,
                    bold(11.5),
                    if used > 0 { ME } else { DIM },
                );
            }
            let vis = r2.intersect(grid);
            if vis.height() > 4.0 {
                fr.hits.push((vis, Hit::Btn(Btn::LgAdd(i)), false));
            }
        }
        fr.bscroll.push((grid, 0, mx));
        // ---- deck list
        self.draw_league_list(p, deckr, fr);
        // ---- preview, curve, issues
        panel(p, right, 14.0, LINE);
        let ri = right.shrink(14.0);
        let hovered = match self.cur_hover {
            Some(Hit::Btn(Btn::LgAdd(i))) | Some(Hit::Btn(Btn::LgRem(i))) | Some(Hit::Btn(Btn::LgChamp(i))) => Some(i),
            _ => None,
        };
        let ph = (ri.height() * 0.5).min(420.0);
        let mut y = ri.top();
        if let Some(i) = hovered {
            let used =
                card_reader_cat(p, Rect::from_min_size(ri.min, vec2(ri.width(), ph)), i, None, catalog().cid(i), None);
            y += used.min(ph) + 12.0;
        } else {
            label(p, pos2(ri.left(), y + 10.0), Align2::LEFT_CENTER, "Curve", 10.5, DIM);
            let mut curve = [0u32; 8];
            for (i, n) in lg.deck.main_with_champion() {
                let e = cd(i).energy.unwrap_or(0).clamp(0, 7) as usize;
                curve[e] += n;
            }
            let maxc = (*curve.iter().max().unwrap_or(&1)).max(4) as f32;
            let ch_h = 110.0;
            let bw = (ri.width() - 7.0 * 6.0) / 8.0;
            for (k, &n) in curve.iter().enumerate() {
                let bx = ri.left() + k as f32 * (bw + 6.0);
                let bh = ch_h * n as f32 / maxc;
                let br = Rect::from_min_max(pos2(bx, y + 28.0 + ch_h - bh), pos2(bx + bw, y + 28.0 + ch_h));
                p.rect_filled(br, 2.0, if n > 0 { alpha(GOLD, 0.8) } else { alpha(LINE, 0.5) });
                if n > 0 {
                    p.text(pos2(br.center().x, br.top() - 9.0), Align2::CENTER_CENTER, n.to_string(), bold(11.0), TXT);
                }
                p.text(
                    pos2(bx + bw / 2.0, y + 28.0 + ch_h + 12.0),
                    Align2::CENTER_CENTER,
                    if k == 7 { "7+".to_string() } else { k.to_string() },
                    body(11.0),
                    DIM,
                );
            }
            y += ch_h + 56.0;
            let mut n = [0u32; 3];
            for (i, k) in lg.deck.main_with_champion() {
                let c = cd(i);
                n[if c.is_unit() {
                    0
                } else if c.ctype == "Spell" {
                    1
                } else {
                    2
                }] += k;
            }
            text_rot(
                p,
                pos2(ri.left(), y),
                Align2::LEFT_CENTER,
                &format!("{} units · {} spells · {} gear", n[0], n[1], n[2]),
                body(13.5),
                TXT,
                0.0,
            );
            y += 28.0;
        }
        label(p, pos2(ri.left(), y + 6.0), Align2::LEFT_CENTER, "Checks", 10.5, DIM);
        y += 22.0;
        let shown_issues: Vec<&Issue> = lg.issues.iter().take(6).collect();
        if shown_issues.is_empty() && lg.deck.main_count() > 0 {
            text_wrap(
                p,
                pos2(ri.left(), y),
                ri.width(),
                "Legal Sealed deck. Battlefields are picked before each game.",
                body(13.0),
                OK,
                0.0,
                ri.center(),
            );
        }
        for is in shown_issues {
            if y > ri.bottom() - 20.0 {
                break;
            }
            let h = text_wrap(
                p,
                pos2(ri.left(), y),
                ri.width(),
                &is.msg,
                body(12.5),
                if is.error { OPP } else { WARN },
                0.0,
                ri.center(),
            );
            y += h + 8.0;
        }
        if lg.deck.legend.is_none() && lg.deck.champion.is_none() && lg.deck.main_count() > 0 && y < ri.bottom() - 40.0
        {
            text_wrap(
                p,
                pos2(ri.left(), y),
                ri.width(),
                "No Legend and no Chosen Champion: you draw one extra card on your first turn.",
                body(12.5),
                DIM,
                0.0,
                ri.center(),
            );
        }
    }

    fn draw_league_list(&self, p: &Painter, r: Rect, fr: &mut Frame) {
        let hov = |h: Hit| self.cur_hover == Some(h);
        let lg = &self.lg;
        let d = &lg.deck;
        panel(p, r, 14.0, LINE);
        let inner = r.shrink(14.0);
        let fw = 64.0;
        let fh = fw * 1.4;
        let mut x = inner.left();
        for (lab, slot) in [("LEGEND", d.legend), ("CHAMPION", d.champion)] {
            let cr = Rect::from_min_size(pos2(x, inner.top()), vec2(fw, fh));
            match slot {
                Some(i) => {
                    cat_face_code(
                        p,
                        cr,
                        cd(i),
                        &cd(i).key,
                        CardLook {
                            ribbon: Some(lab),
                            glow: if hov(Hit::Btn(Btn::LgRem(i))) { Some(OPP) } else { None },
                            ..Default::default()
                        },
                    );
                    fr.hits.push((cr, Hit::Btn(Btn::LgRem(i)), false));
                }
                None => {
                    card_slot(p, cr);
                    text_wrap(
                        p,
                        pos2(cr.left() + 5.0, cr.center().y - 14.0),
                        fw - 10.0,
                        if lab == "LEGEND" { "No Legend" } else { "No champion" },
                        body(10.5),
                        DIM,
                        0.0,
                        cr.center(),
                    );
                }
            }
            x += fw + 8.0;
        }
        let doms = lg.doms();
        let n = d.main_count();
        let cnt = text_rot(
            p,
            pos2(x + 6.0, inner.top() + 16.0),
            Align2::LEFT_CENTER,
            &format!("{n}"),
            display(30.0),
            if n >= sealed::MIN_MAIN { GOLD2 } else { WARN },
            0.0,
        );
        label(p, pos2(cnt.right() + 6.0, inner.top() + 20.0), Align2::LEFT_CENTER, "/ 25+ cards", 10.0, DIM);
        dots(p, pos2(x + 14.0, inner.top() + 46.0), &doms, 6.0);
        if doms.len() > 3 {
            label(
                p,
                pos2(x + 6.0, inner.top() + 66.0),
                Align2::LEFT_CENTER,
                &format!("{} domains", doms.len()),
                10.0,
                OPP,
            );
        } else {
            label(
                p,
                pos2(x + 6.0, inner.top() + 66.0),
                Align2::LEFT_CENTER,
                &format!("{} of 3 domains", doms.len()),
                10.0,
                DIM,
            );
        }
        // runes: one row per domain, shift with - / +
        let ry = inner.top() + fh + 14.0;
        let rh = 30.0;
        label(p, pos2(inner.left(), ry + 8.0), Align2::LEFT_CENTER, "Runes", 10.5, DIM);
        let ab = Rect::from_min_size(pos2(inner.right() - 70.0, ry), vec2(70.0, 22.0));
        button_look(
            p,
            ab,
            if lg.runes_auto { "AUTO ✓" } else { "AUTO" },
            if lg.runes_auto { selected() } else { slate() },
            if lg.runes_auto { GOLD2 } else { TXT },
            hov(Hit::Btn(Btn::LgRuneAuto)),
            true,
            0.0,
        );
        fr.hits.push((ab, Hit::Btn(Btn::LgRuneAuto), false));
        fr.tip(ab, "Split the 12 runes by how many cards (and Power symbols) each domain has.");
        let mut y = ry + 28.0;
        for dm in &doms {
            let k = d.runes.iter().filter(|x| cd(x.0).doms().first() == Some(dm)).map(|x| x.1).sum::<u32>();
            let row = Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), rh - 4.0));
            p.circle_filled(pos2(row.left() + 10.0, row.center().y), 7.0, dom_color(Some(*dm)));
            text_rot(
                p,
                pos2(row.left() + 26.0, row.center().y),
                Align2::LEFT_CENTER,
                &format!("{} {}", k, dm.name()),
                body(14.0),
                TXT,
                0.0,
            );
            let ix = dom_ix(*dm) as u8;
            for (j, (lab, up)) in [("−", false), ("+", true)].iter().enumerate() {
                let b = Rect::from_min_size(
                    pos2(row.right() - 64.0 + j as f32 * 34.0, row.top()),
                    vec2(30.0, row.height()),
                );
                let on = doms.len() > 1;
                button_look(p, b, lab, slate(), TXT, hov(Hit::Btn(Btn::LgRune(ix, *up))), on, 0.0);
                if on {
                    fr.hits.push((b, Hit::Btn(Btn::LgRune(ix, *up)), false));
                }
            }
            y += rh;
        }
        if doms.is_empty() {
            text_rot(
                p,
                pos2(inner.left(), y + 8.0),
                Align2::LEFT_CENTER,
                "Add cards to pick domains.",
                body(12.5),
                DIM,
                0.0,
            );
            y += rh;
        }
        // the cards, by cost
        let list = Rect::from_min_max(pos2(inner.left(), y + 8.0), inner.max);
        let lp = p.with_clip_rect(list.intersect(p.clip_rect()));
        let mut rows: Vec<(usize, u32)> = d.main.clone();
        rows.sort_by_key(|&(i, _)| (cd(i).energy.unwrap_or(0), cd(i).full.clone()));
        let rh = 30.0;
        let total = rows.len() as f32 * rh;
        let mx = (total - list.height()).max(0.0);
        let sc = lg.scroll[1].min(mx);
        for (k, &(i, n)) in rows.iter().enumerate() {
            let row =
                Rect::from_min_size(pos2(list.left(), list.top() - sc + k as f32 * rh), vec2(list.width(), rh - 3.0));
            if row.bottom() < list.top() || row.top() > list.bottom() {
                continue;
            }
            let c = cd(i);
            let h = hov(Hit::Btn(Btn::LgRem(i)));
            row_box(&lp, row, false, h);
            let e = c.energy.map_or(String::new(), |e| e.to_string());
            lp.circle_filled(pos2(row.left() + 14.0, row.center().y), 10.0, dom_color(c.doms().first().copied()));
            lp.text(pos2(row.left() + 14.0, row.center().y), Align2::CENTER_CENTER, e, bold(11.5), BG0);
            let name_w = row.width() - 80.0;
            lp.text(
                pos2(row.left() + 32.0, row.center().y),
                Align2::LEFT_CENTER,
                clip_text(p, &c.full, body(13.0), name_w),
                body(13.0),
                TXT,
            );
            lp.text(pos2(row.right() - 10.0, row.center().y), Align2::RIGHT_CENTER, format!("x{n}"), bold(12.5), GOLD2);
            let vis = row.intersect(list);
            if vis.height() > 4.0 {
                fr.hits.push((vis, Hit::Btn(Btn::LgRem(i)), false));
            }
            if c.is_champion_unit() {
                let sb = Rect::from_min_size(pos2(row.right() - 62.0, row.top() + 3.0), vec2(24.0, row.height() - 6.0));
                let sh = hov(Hit::Btn(Btn::LgChamp(i)));
                lp.text(sb.center(), Align2::CENTER_CENTER, "★", bold(15.0), if sh { GOLD2 } else { GOLD_DK });
                if sb.intersect(list).height() > 4.0 {
                    fr.hits.push((sb.intersect(list), Hit::Btn(Btn::LgChamp(i)), false));
                }
                fr.tip(sb, "Make this the Chosen Champion");
            }
        }
        if rows.is_empty() {
            text_wrap(
                &lp,
                pos2(list.left() + 4.0, list.top() + 6.0),
                list.width() - 8.0,
                "Click cards in your pool to add them, or press AUTO-BUILD for a start.",
                body(13.0),
                DIM,
                0.0,
                list.center(),
            );
        }
        fr.bscroll.push((list, 1, mx));
    }
}

// ---------------------------------------------------------------------- the league on a phone
impl App {
    fn draw_league_hub_phone(&self, p: &Painter, full: Rect, fr: &mut Frame) {
        use super::phone::{pg, PAD};
        let hov = |h: Hit| self.cur_hover == Some(h);
        let (row, bd) = self.ph_head(p, full, None, "Sealed League", fr);
        let x0 = bd.left() + PAD;
        let x1 = bd.right() - PAD;
        let Some(l) = &self.lg.run else {
            let page = self.ph_footer(p, bd, "Open 10 Packs", Btn::LgNew, accent(), true, fr);
            self.ph_scroll(p, page, pg::LEAGUE, fr, |p, mut y, _fr| {
                y += 14.0;
                y += text_wrap(p, pos2(x0, y), x1 - x0, "Best of 3 vs Normal AI · a pack per match, one more per win · out at 3 losses", bold(13.5), GOLD2, 0.0, pos2(x0, y)) + 12.0;
                let rules = "You open 2 packs of each set: Origins, Spiritforged, Unleashed, Vendetta and Radiance. Build a Sealed deck from them: 25 cards or more, up to three domains, any Legend and any champion from your pool (or none), and as many copies as you opened.\n\nEach match is a Best of 3 against a Normal AI that opened as many packs as you. You get a pack for playing and one more for winning, and you choose the set. Rebuild between games and between matches. Three lost matches end the run.";
                y + text_wrap(p, pos2(x0, y), x1 - x0, rules, body(14.5), TXT, 0.0, pos2(x0, y)) + 12.0
            });
            return;
        };
        let armed = self.lg.armed == Some(Btn::LgNew);
        self.ph_action(
            p,
            row,
            row.right() - PAD,
            if armed { "Sure? Tap Again" } else { "New Run" },
            Btn::LgNew,
            if armed { red() } else { ghost() },
            fr,
        );
        let pool = l.pool();
        let (d, doms) = l.deck();
        let issues = sealed::validate(&d, &doms, &pool);
        let errs: Vec<&Issue> = issues.iter().filter(|x| x.error).collect();
        let legal = errs.is_empty() && d.main_count() > 0;
        // the next step, pinned at the foot
        let going = l.current.as_ref().is_some_and(|c| !c.games.is_empty());
        let (lab, b, on) = if l.over() {
            ("Start a New Run", Btn::LgNew, true)
        } else if l.prizes > 0 {
            ("Open Prize Packs", Btn::LgPrizes, true)
        } else if going {
            ("Continue Match", Btn::LgPlay, legal)
        } else {
            ("Play Match", Btn::LgPlay, legal)
        };
        let page = self.ph_footer(p, bd, lab, b, accent(), on, fr);
        let wide = self.form == super::phone::Form::Wide;
        self.ph_scroll(p, page, pg::LEAGUE, fr, |p, y0, fr| {
            let mut y = y0 + 10.0;
            // ---- record
            let colw = if wide { (x1 - x0 - 12.0) / 2.0 } else { x1 - x0 };
            let rec_r = Rect::from_min_size(pos2(x0, y), vec2(colw, 112.0));
            tile(p, rec_r);
            label(p, pos2(rec_r.left() + 14.0, rec_r.top() + 16.0), Align2::LEFT_CENTER, "Record", 10.5, DIM);
            let rr = text_rot(
                p,
                pos2(rec_r.left() + 14.0, rec_r.top() + 50.0),
                Align2::LEFT_CENTER,
                &format!("{} – {}", l.wins, l.losses),
                display(40.0),
                GOLD2,
                0.0,
            );
            for k in 0..LIVES {
                let c = pos2(rr.right() + 26.0 + k as f32 * 24.0, rec_r.top() + 52.0);
                if k < l.losses {
                    p.circle_filled(c, 8.0, OPP);
                } else {
                    p.circle_stroke(c, 7.0, Stroke::new(1.5, alpha(OPP, 0.7)));
                }
            }
            text_rot(
                p,
                pos2(rec_r.left() + 14.0, rec_r.top() + 80.0),
                Align2::LEFT_CENTER,
                &format!("{} packs · {} cards in your pool", l.packs(), pool.size()),
                body(13.0),
                TXT,
                0.0,
            );
            let by_set: Vec<String> =
                SETS.iter().map(|(s, _)| format!("{s} {}", l.opened.iter().filter(|x| x.set == *s).count())).collect();
            text_rot(
                p,
                pos2(rec_r.left() + 14.0, rec_r.top() + 98.0),
                Align2::LEFT_CENTER,
                &clip_text(p, &by_set.join(" · "), body(11.5), colw - 28.0),
                body(11.5),
                DIM,
                0.0,
            );
            // ---- what's next
            let (nx, ny) = if wide { (x0 + colw + 12.0, y) } else { (x0, rec_r.bottom() + 12.0) };
            let (head, sub) = if l.over() {
                (
                    format!("Run over at {}–{}", l.wins, l.losses),
                    format!(
                        "{} packs opened over {} matches. Start again with 10 new packs.",
                        l.packs(),
                        l.history.len()
                    ),
                )
            } else if l.prizes > 0 {
                (
                    format!("{} prize pack{} to open", l.prizes, if l.prizes == 1 { "" } else { "s" }),
                    "Pick a set for each, then rebuild before the next match.".to_string(),
                )
            } else {
                match &l.current {
                    Some(c) if !c.games.is_empty() => (
                        format!("Match {} · game {}", l.history.len() + 1, c.game_no()),
                        format!(
                            "You {}–{} against {}. Rebuild if you like, then pick a battlefield.",
                            c.wins(),
                            c.losses(),
                            c.opp
                        ),
                    ),
                    Some(c) => (format!("Match {}", l.history.len() + 1), format!("Against {}. Best of 3.", c.opp)),
                    None => (
                        format!("Match {}", l.history.len() + 1),
                        format!("A Normal AI with {} packs of its own. Best of 3.", l.packs()),
                    ),
                }
            };
            text_rot(
                p,
                pos2(nx, ny + 14.0),
                Align2::LEFT_CENTER,
                &head,
                display(22.0),
                if l.over() { OPP } else { GOLD2 },
                0.0,
            );
            let mut yy =
                ny + 32.0 + text_wrap(p, pos2(nx, ny + 32.0), colw, &sub, body(13.5), TXT, 0.0, pos2(nx, ny)) + 8.0;
            if !legal && !l.over() && l.prizes == 0 {
                yy +=
                    text_wrap(p, pos2(nx, yy), colw, "Build a legal deck first.", body(12.5), WARN, 0.0, pos2(nx, yy))
                        + 6.0;
            }
            if l.current.is_some() && !l.over() {
                let armed = self.lg.armed == Some(Btn::LgConcede);
                yy = self.ph_button(
                    p,
                    nx,
                    nx + colw,
                    yy,
                    if armed { "Sure? Tap Again" } else { "Concede Match" },
                    Btn::LgConcede,
                    if armed { red() } else { slate() },
                    true,
                    fr,
                );
            }
            y = if wide { rec_r.bottom().max(yy) + 14.0 } else { yy + 6.0 };
            // ---- your deck
            label(p, pos2(x0, y + 8.0), Align2::LEFT_CENTER, "Your deck", 10.5, ME);
            y += 22.0;
            let fh = 104.0;
            let fw = fh / 1.4;
            let mut x = x0;
            for (lab, slot) in [("LEGEND", d.legend), ("CHAMPION", d.champion)] {
                let cr = Rect::from_min_size(pos2(x, y), vec2(fw, fh));
                match slot {
                    Some(i) => {
                        cat_face_code(p, cr, cd(i), &cd(i).key, CardLook { ribbon: Some(lab), ..Default::default() });
                        fr.hits.push((cr, Hit::Cat(i), false));
                    }
                    None => {
                        card_slot(p, cr);
                        text_wrap(
                            p,
                            pos2(cr.left() + 6.0, cr.center().y - 14.0),
                            fw - 12.0,
                            if lab == "LEGEND" { "No Legend" } else { "No champion" },
                            body(11.0),
                            DIM,
                            0.0,
                            cr.center(),
                        );
                    }
                }
                x += fw + 10.0;
            }
            let tx = x + 4.0;
            let tw = x1 - tx;
            let title = d.legend.map(|l| cd(l).full.clone()).unwrap_or_else(|| {
                if doms.is_empty() {
                    "No deck yet".into()
                } else {
                    doms.iter().map(|d| d.name()).collect::<Vec<_>>().join(" / ")
                }
            });
            text_rot(
                p,
                pos2(tx, y + 12.0),
                Align2::LEFT_CENTER,
                &clip_text(p, &title, bold(15.0), tw),
                bold(15.0),
                GOLD2,
                0.0,
            );
            dots(p, pos2(tx + 6.0, y + 32.0), &doms, 5.5);
            let mut kinds = [0u32; 3];
            for (i, k) in d.main_with_champion() {
                let c = cd(i);
                kinds[if c.is_unit() {
                    0
                } else if c.ctype == "Spell" {
                    1
                } else {
                    2
                }] += k;
            }
            text_rot(
                p,
                pos2(tx, y + 52.0),
                Align2::LEFT_CENTER,
                &clip_text(
                    p,
                    &format!("{} cards: {} units, {} spells, {} gear", d.main_count(), kinds[0], kinds[1], kinds[2]),
                    body(12.0),
                    tw,
                ),
                body(12.0),
                TXT,
                0.0,
            );
            let runes: Vec<String> =
                d.runes.iter().map(|&(r, n)| format!("{n} {}", cd(r).name.trim_end_matches(" Rune"))).collect();
            text_rot(
                p,
                pos2(tx, y + 70.0),
                Align2::LEFT_CENTER,
                &clip_text(
                    p,
                    &format!("Runes: {}", if runes.is_empty() { "—".into() } else { runes.join(" · ") }),
                    body(12.0),
                    tw,
                ),
                body(12.0),
                TXT,
                0.0,
            );
            let (st, sc) = if d.main_count() == 0 {
                ("Build a deck from your pool to start playing.".to_string(), WARN)
            } else if let Some(e) = errs.first() {
                (e.msg.clone(), OPP)
            } else {
                ("Legal and ready.".into(), OK)
            };
            y += fh + 8.0;
            y += text_wrap(p, pos2(x0, y), x1 - x0, &st, body(13.0), sc, 0.0, pos2(x0, y)) + 8.0;
            y = self.ph_button(
                p,
                x0,
                x1,
                y,
                if d.main_count() == 0 { "Build Deck" } else { "Edit Deck" },
                Btn::LgBuild,
                if d.main_count() == 0 || !errs.is_empty() { accent() } else { slate() },
                true,
                fr,
            );
            // ---- matches
            label(p, pos2(x0, y + 8.0), Align2::LEFT_CENTER, "Matches", 10.5, DIM);
            y += 22.0;
            let mut rows: Vec<(String, String, Option<bool>)> = l
                .history
                .iter()
                .enumerate()
                .map(|(k, m)| {
                    let (w, lo) = (m.games.iter().filter(|&&x| x).count(), m.games.iter().filter(|&&x| !x).count());
                    (
                        format!("{}. {}", k + 1, m.opp),
                        format!("{} {w}–{lo}", if m.won { "W" } else { "L" }),
                        Some(m.won),
                    )
                })
                .collect();
            if let Some(c) = &l.current {
                rows.push((
                    format!("{}. {}", l.history.len() + 1, c.opp),
                    format!("{}–{} now", c.wins(), c.losses()),
                    None,
                ));
            }
            rows.reverse();
            if rows.is_empty() {
                y += text_wrap(p, pos2(x0, y), x1 - x0, "No matches yet.", body(13.0), DIM, 0.0, pos2(x0, y)) + 6.0;
            }
            for (a, b, won) in &rows {
                let r = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 42.0));
                row_box(p, r, won.is_none(), false);
                let col = match won {
                    Some(true) => OK,
                    Some(false) => OPP,
                    None => WARN,
                };
                text_rot(
                    p,
                    pos2(r.left() + 12.0, r.center().y),
                    Align2::LEFT_CENTER,
                    &clip_text(p, a, bold(13.5), r.width() - 110.0),
                    bold(13.5),
                    TXT,
                    0.0,
                );
                text_rot(p, pos2(r.right() - 12.0, r.center().y), Align2::RIGHT_CENTER, b, bold(13.5), col, 0.0);
                y += 48.0;
            }
            let _ = hov;
            y + 8.0
        });
    }

    fn draw_league_prize_phone(&self, p: &Painter, full: Rect, fr: &mut Frame) {
        use super::phone::{pg, PAD};
        let hov = |h: Hit| self.cur_hover == Some(h);
        let Some(l) = &self.lg.run else { return };
        let (_row, bd) = self.ph_head(p, full, Some(Btn::LgBack), "Prize Packs", fr);
        let x0 = bd.left() + PAD;
        let x1 = bd.right() - PAD;
        let wide = self.form == super::phone::Form::Wide;
        let pool = l.pool();
        self.ph_scroll(p, bd, pg::PRIZE, fr, |p, mut y, fr| {
            y += 8.0;
            text_rot(
                p,
                pos2(x0, y + 10.0),
                Align2::LEFT_CENTER,
                &format!(
                    "{} to open · choose a set for this one",
                    if l.prizes == 1 { "1 pack".to_string() } else { format!("{} packs", l.prizes) }
                ),
                body(13.0),
                DIM,
                0.0,
            );
            y += 28.0;
            let n = SETS.len();
            let (cols, th) = if wide { (n, (bd.bottom() - y - 12.0).clamp(150.0, 220.0)) } else { (1, 86.0) };
            let tw = (x1 - x0 - 8.0 * (cols as f32 - 1.0)) / cols as f32;
            for (k, (code, name)) in SETS.iter().enumerate() {
                let r = Rect::from_min_size(
                    pos2(x0 + (k % cols) as f32 * (tw + 8.0), y + (k / cols) as f32 * (th + 8.0)),
                    vec2(tw, th),
                );
                let h = hov(Hit::Btn(Btn::LgSet(k as u8)));
                panel(p, r, 3.0, if h { GOLD } else { LINE });
                let opened = l.opened.iter().filter(|x| x.set == *code).count();
                let in_set = pool.cards.iter().filter(|x| sealed::in_set(cd(x.0), code)).count();
                let total = catalog()
                    .deckable()
                    .filter(|(i, c)| !c.is_rune() && catalog().cid(*i).is_some() && sealed::in_set(c, code))
                    .count();
                if wide {
                    text_rot(
                        p,
                        pos2(r.center().x, r.top() + 32.0),
                        Align2::CENTER_CENTER,
                        code,
                        display(26.0),
                        if h { GOLD2 } else { GOLD },
                        0.0,
                    );
                    text_rot(
                        p,
                        pos2(r.center().x, r.top() + 62.0),
                        Align2::CENTER_CENTER,
                        &clip_text(p, name, bold(13.5), tw - 10.0),
                        bold(13.5),
                        TXT,
                        0.0,
                    );
                    text_wrap(
                        p,
                        pos2(r.left() + 10.0, r.top() + 82.0),
                        tw - 20.0,
                        &format!("You have {in_set} of {total}"),
                        body(11.5),
                        DIM,
                        0.0,
                        r.center(),
                    );
                    label(
                        p,
                        pos2(r.center().x, r.bottom() - 16.0),
                        Align2::CENTER_CENTER,
                        &format!("{opened} opened"),
                        9.5,
                        DIM,
                    );
                } else {
                    text_rot(
                        p,
                        pos2(r.left() + 46.0, r.center().y),
                        Align2::CENTER_CENTER,
                        code,
                        display(28.0),
                        if h { GOLD2 } else { GOLD },
                        0.0,
                    );
                    text_rot(p, pos2(r.left() + 92.0, r.top() + 26.0), Align2::LEFT_CENTER, name, bold(16.0), TXT, 0.0);
                    text_rot(
                        p,
                        pos2(r.left() + 92.0, r.top() + 50.0),
                        Align2::LEFT_CENTER,
                        &format!("{total} cards in the set · you have {in_set}"),
                        body(12.0),
                        DIM,
                        0.0,
                    );
                    label(
                        p,
                        pos2(r.left() + 92.0, r.top() + 68.0),
                        Align2::LEFT_CENTER,
                        &format!("{opened} opened"),
                        9.5,
                        DIM,
                    );
                }
                fr.hits.push((r, Hit::Btn(Btn::LgSet(k as u8)), false));
            }
            y + n.div_ceil(cols) as f32 * (th + 8.0) + 8.0
        });
    }

    fn draw_league_build_phone(&self, p: &Painter, full: Rect, fr: &mut Frame) {
        use super::phone::{pg, PAD};
        let hov = |h: Hit| self.cur_hover == Some(h);
        let lg = &self.lg;
        let pool = lg.pool();
        let (row, bd) = self.ph_head(p, full, Some(Btn::LgBack), "Sealed Deck", fr);
        self.ph_action(p, row, row.right() - PAD, "Done", Btn::LgDone, accent(), fr);
        let x0 = bd.left() + PAD;
        let x1 = bd.right() - PAD;
        let d = &lg.deck;
        let n_main = d.main_count();
        let tabs = [("Pool".to_string(), 0u8), (format!("Deck · {n_main}"), 1)];
        let tw = (x1 - x0 - 6.0) / 2.0;
        for (j, (lab, k)) in tabs.iter().enumerate() {
            let r = Rect::from_min_size(pos2(x0 + j as f32 * (tw + 6.0), bd.top() + 8.0), vec2(tw, 34.0));
            button_look(
                p,
                r,
                lab,
                if self.ph.sub == *k { selected() } else { option() },
                if self.ph.sub == *k { GOLD2 } else { TXT },
                hov(Hit::Btn(Btn::PhSub(*k))),
                true,
                0.0,
            );
            fr.hits.push((r, Hit::Btn(Btn::PhSub(*k)), false));
        }
        let body_r = Rect::from_min_max(pos2(bd.left(), bd.top() + 50.0), bd.max);
        let wide = self.form == super::phone::Form::Wide;
        let doms = lg.doms();
        if self.ph.sub == 0 {
            self.ph_scroll(p, body_r, pg::LG_POOL, fr, |p, mut y, fr| {
                let per = if wide { 6 } else { 3 };
                let w = (x1 - x0 - 6.0 * (per as f32 - 1.0)) / per as f32;
                for (k, t) in TYPES.iter().enumerate() {
                    let br = Rect::from_min_size(
                        pos2(x0 + (k % per) as f32 * (w + 6.0), y + (k / per) as f32 * 40.0),
                        vec2(w, 34.0),
                    );
                    button_look(
                        p,
                        br,
                        t,
                        if lg.ty == k as u8 { selected() } else { option() },
                        if lg.ty == k as u8 { GOLD2 } else { TXT },
                        hov(Hit::Btn(Btn::LgType(k as u8))),
                        true,
                        0.0,
                    );
                    fr.hits.push((br, Hit::Btn(Btn::LgType(k as u8)), false));
                }
                y += TYPES.len().div_ceil(per) as f32 * 40.0;
                let dw = (x1 - x0 - 5.0 * 6.0) / 6.0;
                for (k, dm) in Dom::ALL.iter().enumerate() {
                    let br = Rect::from_min_size(pos2(x0 + k as f32 * (dw + 6.0), y), vec2(dw, 36.0));
                    let on = lg.domf & (1 << k) != 0;
                    button_look(
                        p,
                        br,
                        "",
                        if on { selected() } else { option() },
                        TXT,
                        hov(Hit::Btn(Btn::LgDom(k as u8))),
                        true,
                        0.0,
                    );
                    p.circle_filled(
                        br.center(),
                        if on { 9.0 } else { 7.0 },
                        if on { dom_color(Some(*dm)) } else { alpha(dom_color(Some(*dm)), 0.55) },
                    );
                    if on {
                        p.circle_stroke(br.center(), 11.0, Stroke::new(1.2, GOLD2));
                    }
                    fr.hits.push((br, Hit::Btn(Btn::LgDom(k as u8)), false));
                }
                y += 42.0;
                let cw = (x1 - x0 - 4.0 * 8.0) / 9.0;
                for (k, c) in COSTS.iter().enumerate() {
                    let br = Rect::from_min_size(pos2(x0 + k as f32 * (cw + 4.0), y), vec2(cw, 34.0));
                    button_look(
                        p,
                        br,
                        c,
                        if lg.cost == k as u8 { selected() } else { option() },
                        if lg.cost == k as u8 { GOLD2 } else { TXT },
                        hov(Hit::Btn(Btn::LgCost(k as u8))),
                        true,
                        0.0,
                    );
                    fr.hits.push((br, Hit::Btn(Btn::LgCost(k as u8)), false));
                }
                y += 42.0;
                let shown = lg.shown(&pool);
                text_rot(
                    p,
                    pos2(x0, y + 8.0),
                    Align2::LEFT_CENTER,
                    &format!("{} of {} cards · tap to add, hold to read", shown.len(), pool.cards.len()),
                    body(12.0),
                    DIM,
                    0.0,
                );
                y += 22.0;
                let cols = if wide { 5 } else { 3 };
                let gap = 10.0;
                let cw = (x1 - x0 - gap * (cols as f32 - 1.0)) / cols as f32;
                let ch = cw * 1.4;
                let rowh = ch + 26.0;
                let clip = p.clip_rect();
                for (k, &i) in shown.iter().enumerate() {
                    let r = Rect::from_min_size(
                        pos2(x0 + (k % cols) as f32 * (cw + gap), y + (k / cols) as f32 * rowh),
                        vec2(cw, ch),
                    );
                    if r.bottom() < clip.top() - 30.0 || r.top() > clip.bottom() + 30.0 {
                        continue;
                    }
                    let c = cd(i);
                    let left = lg.left(&pool, i);
                    let used = lg.in_deck(i);
                    let mut with = doms.clone();
                    for dd in c.doms() {
                        if !with.contains(&dd) {
                            with.push(dd);
                        }
                    }
                    let off = with.len() > 3 && !c.is_battlefield();
                    let r2 =
                        if c.is_battlefield() { Rect::from_center_size(r.center(), vec2(cw, cw / 1.4)) } else { r };
                    cat_face_code(
                        p,
                        r2,
                        c,
                        &c.key,
                        CardLook {
                            glow: if hov(Hit::Btn(Btn::LgAdd(i))) {
                                Some(GOLD2)
                            } else if used > 0 {
                                Some(alpha(ME, 0.7))
                            } else {
                                None
                            },
                            dim: left <= 0 || off || c.is_battlefield(),
                            ..Default::default()
                        },
                    );
                    fr.hits.push((r2, Hit::Btn(Btn::LgAdd(i)), false));
                    if !c.is_battlefield() {
                        badge(
                            p,
                            pos2(r.right() - 14.0, r.top() + 14.0),
                            &format!("x{}", left.max(0)),
                            if left > 0 { ME } else { DIM },
                        );
                    }
                    if used > 0 {
                        let mr = Rect::from_center_size(pos2(r.left() + 16.0, r.bottom() - 16.0), vec2(30.0, 30.0));
                        p.circle_filled(
                            mr.center(),
                            12.0,
                            if hov(Hit::Btn(Btn::LgRem(i))) { OPP } else { alpha(BG0, 0.9) },
                        );
                        p.circle_stroke(mr.center(), 12.0, Stroke::new(1.2, OPP));
                        p.text(mr.center(), Align2::CENTER_CENTER, "−", bold(16.0), TXT);
                        fr.hits.push((mr, Hit::Btn(Btn::LgRem(i)), false));
                    }
                    let note = if c.is_battlefield() {
                        "picked per game".to_string()
                    } else if used > 0 {
                        format!("{used} in deck")
                    } else {
                        String::new()
                    };
                    if !note.is_empty() {
                        p.text(
                            pos2(r.center().x, r.bottom() + 11.0),
                            Align2::CENTER_CENTER,
                            note,
                            bold(11.0),
                            if used > 0 { ME } else { DIM },
                        );
                    }
                }
                y + shown.len().div_ceil(cols) as f32 * rowh + 10.0
            });
        } else {
            self.ph_scroll(p, body_r, pg::LG_DECK, fr, |p, mut y, fr| {
                let errs = lg.issues.iter().filter(|x| x.error).count();
                let (st, stc) = if d.main_count() == 0 && d.legend.is_none() {
                    ("Empty".to_string(), DIM)
                } else if errs > 0 {
                    (format!("{errs} problem{}", if errs == 1 { "" } else { "s" }), OPP)
                } else {
                    ("Legal".into(), OK)
                };
                y += 4.0;
                y = self.ph_button_row(
                    p,
                    x0,
                    x1,
                    y,
                    &[("Clear", Btn::LgClear, ghost(), true), ("Auto-Build", Btn::LgAuto, slate(), true)],
                    fr,
                );
                let fw = 72.0;
                let fh = fw * 1.4;
                let mut x = x0;
                for (lab, slot) in [("LEGEND", d.legend), ("CHAMPION", d.champion)] {
                    let cr = Rect::from_min_size(pos2(x, y), vec2(fw, fh));
                    match slot {
                        Some(i) => {
                            cat_face_code(
                                p,
                                cr,
                                cd(i),
                                &cd(i).key,
                                CardLook {
                                    ribbon: Some(lab),
                                    glow: if hov(Hit::Btn(Btn::LgRem(i))) { Some(OPP) } else { None },
                                    ..Default::default()
                                },
                            );
                            fr.hits.push((cr, Hit::Btn(Btn::LgRem(i)), false));
                        }
                        None => {
                            card_slot(p, cr);
                            text_wrap(
                                p,
                                pos2(cr.left() + 5.0, cr.center().y - 14.0),
                                fw - 10.0,
                                if lab == "LEGEND" { "No Legend" } else { "No champion" },
                                body(11.0),
                                DIM,
                                0.0,
                                cr.center(),
                            );
                        }
                    }
                    x += fw + 10.0;
                }
                let n = d.main_count();
                let cnt = text_rot(
                    p,
                    pos2(x + 4.0, y + 18.0),
                    Align2::LEFT_CENTER,
                    &format!("{n}"),
                    display(30.0),
                    if n >= sealed::MIN_MAIN { GOLD2 } else { WARN },
                    0.0,
                );
                label(p, pos2(cnt.right() + 6.0, y + 22.0), Align2::LEFT_CENTER, "/ 25+ cards", 10.0, DIM);
                dots(p, pos2(x + 12.0, y + 48.0), &doms, 6.0);
                label(
                    p,
                    pos2(x + 4.0, y + 68.0),
                    Align2::LEFT_CENTER,
                    &if doms.len() > 3 {
                        format!("{} domains", doms.len())
                    } else {
                        format!("{} of 3 domains", doms.len())
                    },
                    10.0,
                    if doms.len() > 3 { OPP } else { DIM },
                );
                text_rot(p, pos2(x + 4.0, y + 88.0), Align2::LEFT_CENTER, &st, bold(12.5), stc, 0.0);
                y += fh + 12.0;
                // runes
                label(p, pos2(x0, y + 12.0), Align2::LEFT_CENTER, "Runes", 10.5, DIM);
                let ab = Rect::from_min_size(pos2(x1 - 80.0, y), vec2(80.0, 28.0));
                button_look(
                    p,
                    ab,
                    if lg.runes_auto { "Auto ✓" } else { "Auto" },
                    if lg.runes_auto { selected() } else { slate() },
                    if lg.runes_auto { GOLD2 } else { TXT },
                    hov(Hit::Btn(Btn::LgRuneAuto)),
                    true,
                    0.0,
                );
                fr.hits.push((ab, Hit::Btn(Btn::LgRuneAuto), false));
                y += 34.0;
                for dm in &doms {
                    let k = d.runes.iter().filter(|x| cd(x.0).doms().first() == Some(dm)).map(|x| x.1).sum::<u32>();
                    let row = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 38.0));
                    p.circle_filled(pos2(row.left() + 10.0, row.center().y), 7.0, dom_color(Some(*dm)));
                    text_rot(
                        p,
                        pos2(row.left() + 26.0, row.center().y),
                        Align2::LEFT_CENTER,
                        &format!("{} {}", k, dm.name()),
                        body(14.0),
                        TXT,
                        0.0,
                    );
                    let ix = dom_ix(*dm) as u8;
                    for (j, (lab, up)) in [("−", false), ("+", true)].iter().enumerate() {
                        let b = Rect::from_min_size(
                            pos2(row.right() - 88.0 + j as f32 * 46.0, row.top()),
                            vec2(42.0, row.height() - 4.0),
                        );
                        let on = doms.len() > 1;
                        button_look(p, b, lab, slate(), TXT, hov(Hit::Btn(Btn::LgRune(ix, *up))), on, 0.0);
                        if on {
                            fr.hits.push((b, Hit::Btn(Btn::LgRune(ix, *up)), false));
                        }
                    }
                    y += 42.0;
                }
                if doms.is_empty() {
                    y += text_wrap(
                        p,
                        pos2(x0, y),
                        x1 - x0,
                        "Add cards to pick domains.",
                        body(13.0),
                        DIM,
                        0.0,
                        pos2(x0, y),
                    ) + 8.0;
                }
                // the cards
                y += 6.0;
                label(p, pos2(x0, y + 10.0), Align2::LEFT_CENTER, "Cards", 10.5, DIM);
                y += 24.0;
                let mut rows: Vec<(usize, u32)> = d.main.clone();
                rows.sort_by_key(|&(i, _)| (cd(i).energy.unwrap_or(0), cd(i).full.clone()));
                if rows.is_empty() {
                    y += text_wrap(
                        p,
                        pos2(x0, y),
                        x1 - x0,
                        "Tap cards in the Pool tab to add them, or Auto-Build for a start.",
                        body(13.0),
                        DIM,
                        0.0,
                        pos2(x0, y),
                    ) + 8.0;
                }
                for &(i, n) in &rows {
                    let row = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 40.0));
                    y += 44.0;
                    let c = cd(i);
                    row_box(p, row, false, hov(Hit::Cat(i)));
                    p.circle_filled(
                        pos2(row.left() + 16.0, row.center().y),
                        10.0,
                        dom_color(c.doms().first().copied()),
                    );
                    p.text(
                        pos2(row.left() + 16.0, row.center().y),
                        Align2::CENTER_CENTER,
                        c.energy.map_or(String::new(), |e| e.to_string()),
                        bold(12.0),
                        BG0,
                    );
                    let star = c.is_champion_unit();
                    let bw = 38.0;
                    let rb = row.right() - bw * 2.0 - 10.0 - if star { 40.0 } else { 0.0 };
                    p.text(
                        pos2(row.left() + 34.0, row.center().y),
                        Align2::LEFT_CENTER,
                        clip_text(p, &format!("{n}× {}", c.full), body(13.5), rb - row.left() - 40.0),
                        body(13.5),
                        TXT,
                    );
                    fr.hits.push((row, Hit::Cat(i), false));
                    if star {
                        let sb = Rect::from_min_size(pos2(rb + 2.0, row.top() + 3.0), vec2(36.0, row.height() - 6.0));
                        p.text(
                            sb.center(),
                            Align2::CENTER_CENTER,
                            "★",
                            bold(17.0),
                            if hov(Hit::Btn(Btn::LgChamp(i))) { GOLD2 } else { GOLD_DK },
                        );
                        fr.hits.push((sb, Hit::Btn(Btn::LgChamp(i)), false));
                    }
                    let minus = Rect::from_min_size(
                        pos2(row.right() - bw * 2.0 - 8.0, row.top() + 3.0),
                        vec2(bw, row.height() - 6.0),
                    );
                    let plus = Rect::from_min_size(
                        pos2(row.right() - bw - 4.0, row.top() + 3.0),
                        vec2(bw, row.height() - 6.0),
                    );
                    button_look(p, minus, "−", slate(), TXT, hov(Hit::Btn(Btn::LgRem(i))), true, 0.0);
                    button_look(p, plus, "+", slate(), TXT, hov(Hit::Btn(Btn::LgAdd(i))), lg.left(&pool, i) > 0, 0.0);
                    fr.hits.push((minus, Hit::Btn(Btn::LgRem(i)), false));
                    if lg.left(&pool, i) > 0 {
                        fr.hits.push((plus, Hit::Btn(Btn::LgAdd(i)), false));
                    }
                }
                // checks
                y += 6.0;
                label(p, pos2(x0, y + 10.0), Align2::LEFT_CENTER, "Checks", 10.5, DIM);
                y += 24.0;
                if lg.issues.is_empty() && d.main_count() > 0 {
                    y += text_wrap(
                        p,
                        pos2(x0, y),
                        x1 - x0,
                        "Legal Sealed deck. Battlefields are picked before each game.",
                        body(13.0),
                        OK,
                        0.0,
                        pos2(x0, y),
                    ) + 6.0;
                }
                for is in lg.issues.iter().take(6) {
                    y += text_wrap(
                        p,
                        pos2(x0, y),
                        x1 - x0,
                        &is.msg,
                        body(12.5),
                        if is.error { OPP } else { WARN },
                        0.0,
                        pos2(x0, y),
                    ) + 6.0;
                }
                if d.legend.is_none() && d.champion.is_none() && d.main_count() > 0 {
                    y += text_wrap(
                        p,
                        pos2(x0, y),
                        x1 - x0,
                        "No Legend and no Chosen Champion: you draw one extra card on your first turn.",
                        body(12.5),
                        DIM,
                        0.0,
                        pos2(x0, y),
                    ) + 6.0;
                }
                y + 10.0
            });
        }
    }
}

impl App {
    /// Screenshot scenes (nothing is saved): `league_new` (no run), `league_packs` (the starting
    /// pool, pack 3), `league_build` (the builder with the AI's build), `league_hub` (3 matches in,
    /// one game into the 4th), `league_prize` (two prize packs waiting), `league_setup` (the
    /// battlefield pick for game 2), `league_over` (three losses).
    pub(super) fn scene_league(&mut self, which: &str) {
        self.lg.nosave = true;
        self.lg.run = None;
        self.lg.view = View::Hub;
        self.screen = Screen::League;
        if which == "league_new" {
            return;
        }
        let mut l = League::new(20261209, 0);
        if which.starts_with("league_pack") {
            // the pack with an Epic in it (the third pack if none has one)
            let epic = |pk: &sealed::PackRec| pk.cards().iter().position(|&i| cd(i).rarity == "Epic");
            let at = l.opened.iter().position(|pk| epic(pk).is_some()).unwrap_or(2);
            self.lg.show = (0..l.opened.len()).collect();
            self.lg.at = at;
            self.lg.then = View::Build;
            self.lg.pk = Default::default();
            let e = epic(&l.opened[at]).unwrap_or(11);
            let n = l.opened[at].cards.len();
            use super::pack_ui::Rip;
            let pk = &mut self.lg.pk;
            match which {
                "league_pack_drag" => {
                    pk.tear = 0.45;
                    pk.dragging = true;
                }
                "league_pack_open" => {
                    pk.rip = Rip::Open;
                    pk.shown = e;
                    pk.t_flip = -10.0;
                }
                "league_pack_epic" => {
                    pk.rip = Rip::Open;
                    pk.shown = e + 1;
                    pk.t_flip = -10.0;
                }
                "league_pack_done" => {
                    pk.rip = Rip::Open;
                    pk.shown = n;
                    pk.t_flip = -10.0;
                }
                _ => {}
            }
            self.lg.run = Some(l);
            self.lg.view = View::Packs;
            return;
        }
        let (d, doms) = sealed::auto_build(&l.pool());
        l.set_deck(&d, &doms);
        if which == "league_build" {
            self.lg.run = Some(l);
            self.lg.load_deck();
            self.lg.view = View::Build;
            return;
        }
        let script: &[&[bool]] = if which == "league_over" {
            &[&[true, true], &[false, false], &[true, false, false], &[false, true, false]]
        } else {
            &[&[true, true], &[false, true, false], &[true, false, true]]
        };
        for (k, games) in script.iter().enumerate() {
            l.opponent();
            for &w in games.iter() {
                let (mine, theirs) = (l.my_bf_options()[0], l.current.as_ref().unwrap().opp_bf());
                l.record_game(w, mine, theirs);
            }
            let last = k + 1 == script.len();
            if !(last && which == "league_prize") {
                while l.prizes > 0 {
                    l.open_prize(SETS[(k + l.prizes as usize) % SETS.len()].0);
                }
            }
        }
        if which == "league_prize" {
            self.lg.run = Some(l);
            self.lg.view = View::Prize;
            return;
        }
        if which == "league_hub" || which == "league_setup" || which == "league_game" {
            l.opponent();
            let (mine, theirs) = (l.my_bf_options()[0], l.current.as_ref().unwrap().opp_bf());
            l.record_game(false, mine, theirs);
        }
        if which == "league_game" {
            // no Legend and no Chosen Champion: the blank legend in play, and the extra card
            let (mut d, doms) = l.deck();
            if let Some(c) = d.champion.take() {
                d.main.push((c, 1));
            }
            d.legend = None;
            l.set_deck(&d, &doms);
        }
        self.lg.run = Some(l);
        if which == "league_setup" || which == "league_game" {
            self.league_play(0.0);
        }
        if which == "league_game" {
            self.quick_launch(0.0);
        }
    }
}

#[cfg(test)]
impl App {
    pub(super) fn lg_save_for_test(&mut self) {
        self.lg_save(0.0);
    }
}
