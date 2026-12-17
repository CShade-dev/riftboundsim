//! The desktop app: screens, board layout, input (click + drag-and-drop), prompts, AI pacing and effects.

use crate::draw::*;
use egui::{pos2, vec2, Align2, Color32, Key, Painter, Pos2, Rect, Sense, Stroke};
use rb_engine::ai::{self, sim_combat};
use rb_engine::*;
use std::collections::HashMap;
use crate::library::{self, LibDeck};

mod decks_ui;
mod builder_ui;
mod theory_ui;
mod match_ui;
mod replay_ui;
mod mp_ui;
mod stats_ui;
mod goldfish_ui;
mod collection_ui;
mod meta_ui;
mod top_ui;
mod table_ui;
mod party_ui;
mod prompt_ui;
mod league_ui;
mod pack_ui;
mod shell;
mod phone;
mod phone_menus;
mod phone_board;
mod puzzle_ui;
mod updates_ui;
use shell::{Tab, NAV_H};
use phone::Form;
use decks_ui::clip_text;


#[derive(Clone, Copy, PartialEq, Debug)]
enum Btn {
    Main, Play, Hide, Cancel, Accel, Disc, Ab(usize), Log, Help, Menu, FullCtl, CloseOverlay,
    MullConfirm, PDone, PYes, PNo, PSkip, PConfirm, PMode(u8), AReset, AAuto, ADone, Start, Again, ToMenu, First(u8),
    // menu + deck library
    Decks, Back, Slot(u8), Lib(usize), Import, ImportSave, ImportCancel, Delete, Use(u8), Copy(u8), ArtAll, ArtToggle, Level(u8), Meta(u8),
    // deck builder
    // matches: format, battlefield pick, Best of 3, sideboarding
    Format(u8), BfPick(usize), BfRandom, GoFirst(u8), SetupStart, MatchQuit, NextGame, SideCard(u8, usize), SideReset, SideDone,
    // theorycraft
    Theory, TBack, TTab(u8), TLegend(usize), TAdd(usize), TDec(usize), TRem(usize), TTune(u8), TFinal(u8), TRun, TStop, TCancel, TSave, TCopy, TEdit, TPlay(u8),
    // theorycraft: start from a library deck (index) or the best match, games per swap
    TFrom(usize), TFromAuto, TPer(u8),
    // sound: mute on/off, volume step (1-5)
    SoundMute, SoundVol(u8),
    // free-for-all and 2v2 tables: mode, who goes first, a seat's AI level or deck, random AI decks, start, back;
    // online: host, ready, copy the code, let the AI play a friend's seat
    TblMode(u8), TblFirst(u8), TblLevel(u8, u8), TblDeck(u8), TblReroll, TblStart, TblBack, TblHost, TblReady, TblCopyCode, TblToAi(u8), TblAgain,
    // replays: the list, the viewer; trash / banished browser (player, 0 trash 1 banished)
    Replays, RBack, RWatch(usize), RStar(usize), RDel(usize), RStep(i8), RTurn(i8), RHome, REnd, RPlay, RReveal, RJump(usize), Pile(u8, u8),
    // playing a friend: lobby, chat
    Mp, MpHost, MpJoin, MpCopy, MpDeck(i8), MpFormat(u8), MpReady, MpLeave, MpLobby, Chat, ChatQuick(u8), ChatSend, Concede,
    // stats
    Stats, StatsVs(u8), StatsDays(u8), StatsDeck(u16),
    // goldfish: play it (0 going first, 1 second), the speed test, back to the deck after a goldfish game
    Goldfish(u8), SpeedTest, SpeedStop, GoldfishDone,
    // your collection: open the paste box, save, cancel, clear, copy a deck's shopping list; theorycraft: only cards you own
    Coll, CollSave, CollCancel, CollClear, CollCopy, TOwned(u8),
    // meta updates: open, back, read riftdecks again, approve, go back to the bundled meta
    MetaUpd, MetaBack, MetaRefresh, MetaApprove, MetaRevert,
    // top decks: open the re-pull, back, read the articles again, approve, go back to the bundled pull
    TopUpd, TopBack, TopRefresh, TopApprove, TopRevert,
    // Sealed League: open, back, new run, build, play, concede, prize packs (and a set), packs on show, the builder
    League, LgBack, LgNew, LgBuild, LgPlay, LgConcede, LgPrizes, LgSet(u8), LgNext, LgAll, LgAdd(usize), LgRem(usize), LgChamp(usize), LgType(u8), LgDom(u8), LgCost(u8), LgRune(u8, bool), LgRuneAuto, LgAuto, LgClear, LgDone, LgTear, LgFlip, LgRevealAll,
    // the section bar
    Nav(u8),
    // phone: the More sheet, the board's drawer, a screen's sub-tab, a deck opened from the list, a Paste button
    PhMore, PhDrawer, PhSub(u8), PhDeck(bool), PhPaste(u8), PhSheet(u8),
    /// Updates: 0 close, 1 check now, 2 paste the address, 3 the built-in address, 4 back to the built-in content, 5 open
    Upd(u8),
    // puzzles: pick a day on the calendar, play a day's, change month, Endless's level and start;
    // in a puzzle: restart, show the solution, Endless's next, back to the page, their hand (phone)
    PzDay(i32), PzPlay(i32), PzMonth(i8), PzLevel(u8), PzEndless, PzRestart, PzShow, PzNext, PzBack, PzHand,
    NewDeck, EditDeck, BType(u8), BDom(u8), BFits, BCost(u8), BSide, BAdd(usize), BRem(usize, u8), BInc(usize, u8), BClear, BSave, BClose, BRefresh, BProbe, BProbeCopy, BWebImport(usize), BWebCopy(usize), BWebLoad(usize),
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit { Unit(u32), Gear(u32), Bf(usize), Base, Hand(u32), Fd(usize), Legend(usize), Btn(Btn), Pick(u32), PickLoc(Dest), Chain(usize), Cat(usize), Peek(Cid) }

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode { None, Discard, Sac, Tg, Loc, HideBf, Ready }
#[derive(Clone, Debug, Default)]
struct Params { targets: Vec<u32>, accelerate: bool, discount: bool, discard: Option<u32>, sac: Option<u32>, loc: Option<Dest> }
#[derive(Clone, Debug)]
enum Sel {
    None,
    Card { card: Card, from_hidden: Option<usize>, info: PlayInfo, hide: Result<Vec<usize>, String>, p: Params, mode: Mode, touched: bool },
    Units(Vec<u32>),
    Ability { entry: AbEntry, tg: TgInfo },
    Inspect(Cid, Option<u32>),
}

struct Toast { text: String, color: Color32, t0: f64, card: Option<Cid> }
struct Float { uid: u32, text: String, t0: f64, color: Color32 }
struct Ghost { rect: Rect, id: Cid, t0: f64, mine: bool }
#[derive(Default)]
struct Frame {
    /// the collection paste box
    cedit: Option<Rect>,
    hits: Vec<(Rect, Hit, bool)>, rects: HashMap<u32, Rect>, ids: HashMap<u32, Cid>, abil: Vec<AbEntry>,
    /// text boxes the import dialog wants this frame: (deck text, name)
    edits: Option<(Rect, Rect)>,
    /// scrollable regions on the deck screen: (list, card grid)
    scroll: Option<(Rect, Rect)>,
    /// how far the deck library's list and card grid can scroll
    scroll_max: (f32, f32),
    /// deck builder: text boxes (search, name), the search box, scrollable regions (rect, which)
    bedits: Option<(Rect, Rect)>, bsearch: Option<Rect>, bscroll: Vec<(Rect, usize, f32)>,
    /// theorycraft: the card search box
    tsearch: Option<Rect>,
    /// playing a friend: the join-code or chat text box
    mp_box: Option<Rect>,
    /// hover help: (area, text); the last one under the pointer shows
    tips: Vec<(Rect, String)>,
    /// phone pages that scroll: (area, page id, how far it can scroll)
    pages: Vec<(Rect, u16, f32)>,
}
impl Frame {
    /// A layer drawn over everything so far (the log, the rules, a pile, the phone's drawer): what's
    /// under it can't be clicked through it, even a prompt's buttons.
    fn cover(&mut self) { for h in &mut self.hits { h.0 = Rect::NOTHING; } }

    /// Hover help for an area (shown after the pointer rests on it).
    fn tip(&mut self, r: Rect, s: impl Into<String>) { let s = s.into(); if !s.is_empty() { self.tips.push((r, s)); } }
}

#[derive(PartialEq, Debug, Clone, Copy)]
enum Screen { Menu, Decks, Builder, Game, Theory, Setup, Sideboard, Replays, Replay, Mp, Stats, MetaUpdate, TopUpdate, Table, League, Puzzles }

/// The deck-import dialog.
struct ImportBox { text: String, name: String, parsed_for: String, result: Option<Result<decks::Imported, String>> }

pub struct App {
    screen: Screen,
    library: Vec<LibDeck>,
    /// library index of the deck for [you, opponent]
    slots: [usize; 2],
    deck_sel: usize,
    deck_for: Option<usize>,
    import: Option<ImportBox>,
    builder: Option<builder_ui::Builder>,
    theory: Option<theory_ui::Theory>,
    /// the match being played (single game or Best of 3), and the format picked on the menu (0 single, 1 Bo3)
    mtch: Option<match_ui::Match>,
    format: u8,
    /// The AI's move being computed on a worker thread, and the game state it was asked about.
    thinking: Option<(std::sync::mpsc::Receiver<Action>, u64)>,
    lib_scroll: f32,
    grid_scroll: f32,
    scroll_rects: Option<(Rect, Rect)>,
    lib_scroll_max: (f32, f32),
    first_pref: u8, // 0 random, 1 me, 2 opponent
    level: ai::Level,
    /// opponent plays the meta cycle instead of slot 1 (plus the shuffle bag)
    meta: library::MetaPrefs,
    g: Option<Game>,
    sel: Sel,
    full_control: bool,
    last_change: f64,
    last_log_n: u64,
    last_fx: u64,
    toasts: Vec<Toast>,
    floats: Vec<Float>,
    pops: HashMap<u32, f64>,
    ghosts: Vec<Ghost>,
    rects: HashMap<u32, Rect>,
    last_hits: Vec<(Rect, Hit, bool)>,
    last_abil: Vec<AbEntry>,
    spot: Option<(Cid, f64)>,
    banner: Option<(String, Color32, f64)>,
    score_pulse: Vec<f64>,
    drag: Option<Hit>,
    pick: Vec<u32>,
    amap: Vec<(u32, i32)>,
    pick_loc: Option<Dest>,
    prompt_key: Option<u64>,
    overlay: Option<Btn>, // Log or Help
    log_scroll: f32,
    cur_hover: Option<Hit>,
    rect_ids: HashMap<u32, Cid>,
    /// the game being recorded: its replay header (the inputs live in the game). Saved when the game ends or is left.
    live: Option<rb_engine::replay::Replay>,
    /// the replay list and the replay being watched
    rlist: Option<replay_ui::RList>,
    viewer: Option<replay_ui::Viewer>,
    /// names of the cards in the game on screen, longest first: which card a log line is about
    names: Vec<(&'static str, Cid)>,
    /// how far the open pile can scroll (set while drawing)
    scroll_max: std::cell::Cell<f32>,
    /// which player sits at this screen: 0 against the AI and when hosting a friend, 1 when joining one
    seat: usize,
    /// playing a friend: the connection, lobby and chat (None against the AI)
    mp: Option<mp_ui::Mp>,
    /// the join code being typed or pasted
    mp_code: String,
    /// why the last attempt to host or join didn't get going (shown on the Host / Join screen)
    mp_note: Option<String>,
    /// the stats page while it's open
    stats: Option<stats_ui::StatsView>,
    /// the goldfish game on screen (None for every other game)
    goldfish: Option<goldfish_ui::Goldfish>,
    /// speed test results by deck list, and the test running now
    speed: HashMap<String, goldfish_ui::Speed>,
    speed_job: Option<goldfish_ui::SpeedJob>,
    /// your collection (None until you add one) and its paste box
    coll: Option<collection_ui::Coll>,
    coll_box: Option<collection_ui::CollBox>,
    /// the meta update screen, and when the update in use was approved (None: the bundled meta)
    meta_view: Option<meta_ui::MetaView>,
    meta_updated: Option<u64>,
    /// the top decks re-pull screen, and when the re-pull in use was approved (None: the bundled pull)
    top_view: Option<top_ui::TopView>,
    top_updated: Option<u64>,
    /// sound effects, and whether this game's ending has sounded
    sound: crate::sound::Sound,
    end_sounded: bool,
    /// the free-for-all / 2v2 table (its setup, and the game while one is on)
    table: Option<table_ui::Table>,
    /// the Sealed League run and its screens
    lg: league_ui::LeagueUi,
    /// phone: which layout (upright, sideways, or the desktop's), its state, and whether the app had
    /// the screen last frame (iPhone: a game is saved as the app goes to the background)
    form: Form,
    ph: phone::PhoneUi,
    was_focused: bool,
    /// the puzzle on the board, and the Puzzles page
    puzzle: Option<puzzle_ui::PuzzleRun>,
    pz: puzzle_ui::PuzzlesPage,
    /// drop the game this frame (a puzzle left)
    drop_g: bool,
    /// live content: in use, downloaded, a check running
    content: crate::content::Live,
    /// the Updates panel is open
    upd: bool,
}

impl App {
    pub fn new() -> Self {
        let (you, _) = (0usize, 1usize);
        let mut a = Self::blank();
        phone::set_touch(crate::platform::PHONE || std::env::var_os("RB_TOUCH").is_some());
        let friend = std::env::var("RB_MP_HOST").is_ok() || std::env::var("RB_MP_JOIN").is_ok();
        if !friend && (std::env::var("RB_AUTOPLAY").is_ok() || std::env::var("RB_START").is_ok()) { a.start(0.0); }
        if std::env::var("RB_SCENE").as_deref() == Ok("assign") { a.scene_assign(); }
        if std::env::var("RB_SCENE").as_deref() == Ok("baron") { a.scene_baron(false); }
        if std::env::var("RB_SCENE").as_deref() == Ok("pick") { a.scene_baron(true); }
        if std::env::var("RB_SCENE").as_deref() == Ok("neeko") { a.scene_neeko(); }
        // debug overlays: log / rules over the assign board, game-over with a finished win
        if std::env::var("RB_SCENE").as_deref() == Ok("log") { a.scene_assign(); if let Some(g) = a.g.as_mut() { g.pending = None; } a.overlay = Some(Btn::Log); }
        if let Ok(s) = std::env::var("RB_SCENE") { if s.starts_with("prompt_") { a.scene_prompt(&s); } }
        if let Ok(s) = std::env::var("RB_SCENE") { if s.starts_with("league") { a.scene_league(&s); } }
        if std::env::var("RB_SCENE").as_deref() == Ok("board") { a.scene_board(); }
        if std::env::var("RB_SCENE").as_deref() == Ok("xp") { a.scene_board(); a.scene_xp(); }
        if std::env::var("RB_SCENE").as_deref() == Ok("rules") { a.scene_assign(); if let Some(g) = a.g.as_mut() { g.pending = None; } a.overlay = Some(Btn::Help); }
        if std::env::var("RB_SCENE").as_deref() == Ok("over") { a.scene_assign(); if let Some(g) = a.g.as_mut() { g.pending = None; g.winner = Some(you); g.win_reason = "Reached 8 points".into(); } }
        if std::env::var("RB_WEB_DEMO").is_ok() { crate::webdecks::demo_probe(); }
        if std::env::var("RB_SCENE").as_deref() == Ok("builder") { let i = a.library.iter().position(|d| d.meta.is_some()).unwrap_or(0); a.open_builder(Some(i)); }
        // debug: open the deck library (optionally with the import box pre-filled from a file)
        if let Ok(s) = std::env::var("RB_SCENE") { if s.starts_with("theory") { a.scene_theory(&s); } if s == "setup" || s == "setup_bo3" || s == "sideboard" { a.scene_match(&s); } }
        if std::env::var("RB_SCENE").as_deref() == Ok("decks") { a.screen = Screen::Decks; a.deck_sel = a.library.len() - 1; }
        // replays: the list; one opened at a move (RB_AT, default the middle), optionally with a pile or the log open
        if let Ok(s) = std::env::var("RB_SCENE") { if s.starts_with("replay") { a.scene_replay(&s); } }
        if let Ok(s) = std::env::var("RB_SCENE") { if s.starts_with("table") { a.scene_table(&s); } }
        a.mp_env_start();
        if std::env::var("RB_SCENE").as_deref() == Ok("stats") { a.open_stats(); }
        // debug: open a section as its tab would (RB_TAB=friends, theory, replays, ...)
        if let Ok(t) = std::env::var("RB_TAB") { if let Some(t) = shell::Tab::ALL.iter().find(|x| format!("{x:?}").eq_ignore_ascii_case(&t)) { a.nav_to(*t, &egui::Context::default(), 0.0); } }
        // the deck library on deck RB_DECK (an index or part of a name); RB_SPEED=1 starts its speed test
        if let Ok(want) = std::env::var("RB_DECK") {
            let lw = want.to_lowercase();
            if let Some(i) = want.parse::<usize>().ok().filter(|&i| i < a.library.len()).or_else(|| a.library.iter().position(|d| d.name.to_lowercase().contains(&lw))) { a.deck_sel = i; }
            a.screen = Screen::Decks; a.ph.deck_open = true;
            if let Some(y) = std::env::var("RB_LIB_SCROLL").ok().and_then(|v| v.parse().ok()) { a.lib_scroll = y; }
            if std::env::var("RB_SPEED").is_ok() { a.start_speed(a.deck_sel, 0.0); }
        }
        // the collection box with RB_COLL_TEXT's file pasted in; RB_COLL_SAVE=1 saves it
        if let Ok(f) = std::env::var("RB_COLL_TEXT") {
            a.screen = Screen::Decks; a.open_collection();
            if let (Some(b), Ok(t)) = (a.coll_box.as_mut(), std::fs::read_to_string(f)) { b.parsed_for = t.clone(); b.result = Some(rb_engine::collection::parse(&t)); b.text = t; }
            if std::env::var("RB_COLL_SAVE").is_ok() { a.on_coll_btn(Btn::CollSave, &egui::Context::default(), 0.0); }
        }
        if std::env::var("RB_SCENE").as_deref() == Ok("top_update") { a.screen = Screen::TopUpdate; a.top_view = Some(top_ui::sample()); }
        if std::env::var("RB_SCENE").as_deref() == Ok("top_demo") { crate::topdecks::demo(); a.screen = Screen::Decks; a.open_top_update(); if let Some(v) = a.top_view.as_mut() { v.pinned = true; } }
        if std::env::var("RB_SCENE").as_deref() == Ok("meta_update") { a.screen = Screen::MetaUpdate; a.meta_view = Some(meta_ui::MetaView { pinned: true, ..meta_ui::MetaView::build(&meta_ui::sample_lists(), 1) }); }
        if std::env::var("RB_SCENE").as_deref() == Ok("theory_owned") { a.scene_theory("theory_cards"); if let Some(t) = a.theory.as_mut() { t.owned_only = a.coll.is_some(); } }
        if std::env::var("RB_SCENE").as_deref() == Ok("goldfish") { a.start_goldfish(a.deck_sel, std::env::var("RB_SECOND").is_err(), 0.0); if std::env::var("RB_SCENE_OVER").is_ok() { a.goldfish_autoplay(); } }
        // debug: inspect a card by name in the game's reader (RB_INSPECT="Teemo, Strategist")
        if let Ok(n) = std::env::var("RB_INSPECT") { let cat = rb_engine::catalog::catalog(); if let Some(id) = cat.by_name(&n).and_then(|i| cat.cid(i)) { a.sel = Sel::Inspect(id, None); } }
        // puzzles: the page (RB_TODAY=YYYY-MM-DD for another day), today's puzzle, or one by id (RB_PZ=E001)
        if std::env::var("RB_SCENE").as_deref() == Ok("puzzles") { a.open_puzzles(); }
        if std::env::var("RB_SCENE").as_deref() == Ok("puzzle") { let t = puzzle_ui::today(); if let Some(p) = rb_engine::puzzle::daily(t) { a.start_puzzle(p, Some(t), None, 0.0); } }
        if let Ok(id) = std::env::var("RB_PZ") { if let Some(p) = rb_engine::puzzle::by_id(&id) { a.start_puzzle(p, None, Some(p.level), 0.0); } }
        // ...solved (RB_PZ_END=win) or given up (RB_PZ_END=lose: you end the turn)
        if let (Ok(end), Some(run)) = (std::env::var("RB_PZ_END"), a.puzzle.as_ref()) {
            let (sol, me) = (run.p.solution.clone(), run.p.me);
            if let Some(g) = a.g.as_mut() {
                if end == "win" { for i in &sol { let _ = rb_engine::puzzle::apply(g, i); } }
                else { let _ = g.dispatch(me, Action::EndTurn); }
                a.last_log_n = g.log_n; a.last_fx = g.fx_n;
            }
        }
        if std::env::var("RB_PH_DRAWER").is_ok() { a.ph.drawer = true; }
        if let Some(k) = std::env::var("RB_PH_SHEET").ok().and_then(|v| v.parse().ok()) { a.ph.sheet = k; }
        if std::env::var("RB_PH_MORE").is_ok() { a.ph.more = true; }
        if std::env::var("RB_SCENE").as_deref() == Ok("updates") { a.upd = true; }
        a.content.start_if_due(crate::replays::now_secs());
        if let Some(k) = std::env::var("RB_PH_SUB").ok().and_then(|v| v.parse().ok()) { a.ph.sub = k; }
        if let Ok(f) = std::env::var("RB_IMPORT_FILE") {
            let text = std::fs::read_to_string(f).unwrap_or_default();
            a.screen = Screen::Decks;
            a.import = Some(ImportBox { text, name: String::new(), parsed_for: String::new(), result: None });
        }
        a
    }
    fn blank() -> Self {
        // downloaded live content goes in first of all, before anything reads the card data
        let (content_in_use, content_err) = crate::content::load_at_start();
        // an approved meta update goes in before the library reads the meta decks
        let upd = meta_ui::load_and_install();
        let tupd = top_ui::load_and_install();
        let (library, warn) = library::load();
        let mut a = App { screen: Screen::Menu, library, slots: [0, 1], deck_sel: 0, deck_for: None, import: None, builder: None, theory: None, mtch: None, format: 0, thinking: None, lib_scroll: 0.0, grid_scroll: 0.0, scroll_rects: None, lib_scroll_max: (f32::MAX, f32::MAX), first_pref: 0, level: ai::Level::Normal, meta: library::load_meta(), g: None, sel: Sel::None, full_control: false, last_change: 0.0, last_log_n: 0, last_fx: 0,
            toasts: vec![], floats: vec![], pops: HashMap::new(), ghosts: vec![], rects: HashMap::new(), last_hits: vec![], last_abil: vec![], spot: None, banner: None,
            score_pulse: vec![-10.0; 4], drag: None, pick: vec![], amap: vec![], pick_loc: None, prompt_key: None, overlay: None, log_scroll: 0.0, cur_hover: None, rect_ids: HashMap::new(), live: None, rlist: None, viewer: None, names: vec![], scroll_max: Default::default(), seat: 0, mp: None, mp_code: String::new(), mp_note: None, stats: None, goldfish: None, speed: goldfish_ui::load_cache(), speed_job: None, coll: collection_ui::load(), coll_box: None, meta_view: None, meta_updated: upd.clone().ok().flatten(), top_view: None, top_updated: tupd.clone().ok().flatten(), sound: crate::sound::Sound::new(), end_sounded: false, table: None, lg: league_ui::LeagueUi { run: league_ui::load(), loaded: true, ..Default::default() }, form: Form::Desktop, ph: Default::default(), was_focused: true, puzzle: None, pz: Default::default(), drop_g: false, content: crate::content::Live::new(content_in_use), upd: false };
        if let Some(e) = content_err { a.toast(e, WARN, 0.0); }
        if let Err(e) = upd { a.toast(e, WARN, 0.0); }
        if let Err(e) = tupd { a.toast(e, WARN, 0.0); }
        if a.coll.is_some() { crate::prices::ensure(); }
        if let Some(w) = warn { a.toast(w, OPP, 0.0); }
        a
    }
    /// Library indices of the 20 meta decks, in rank order.
    fn meta_decks(&self) -> Vec<usize> { (0..self.library.len()).filter(|&i| self.library[i].meta.is_some()).collect() }
    /// (playable meta decks, total, distinct cards still to script across them)
    fn meta_progress(&self) -> (usize, usize, usize) {
        let ids = self.meta_decks();
        let ready = ids.iter().filter(|&&i| self.library[i].playable.is_ok()).count();
        let mut cards: Vec<usize> = ids.iter().flat_map(|&i| self.library[i].deck.unscripted()).collect();
        cards.sort(); cards.dedup();
        (ready, ids.len(), cards.len())
    }
    /// The cycle unlocks only once every meta deck plays.
    fn meta_ready(&self) -> bool { let (r, n, _) = self.meta_progress(); n > 0 && r == n }
    /// Draw the opponent's next deck from the shuffle bag (persisted) and put it in slot 1.
    fn meta_next(&mut self, seed: u64) -> Option<usize> {
        let (_, foe) = self.seats();
        if !self.meta_ready() { return None; }
        let ids = self.meta_decks();
        let k = self.meta.cycle.next(ids.len(), seed);
        library::save_meta(&self.meta);
        self.slots[foe] = ids[k];
        Some(ids[k])
    }
    /// Straight into a game (autoplay, tests): a match with random battlefield picks for you, the
    /// AI's own pick waited for.
    fn start(&mut self, now: f64) {
        self.start_match(now);
        self.quick_launch(now);
    }
    /// Debug scene for screenshots: a combat waiting on your damage assignment.
    fn scene_assign(&mut self) {
        self.goldfish = None;
        let (you, foe) = self.seats();
        let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 5, Some(you));
        g.dispatch(you, Action::Mulligan(vec![])).unwrap(); g.dispatch(foe, Action::Mulligan(vec![])).unwrap();
        let mk = |g: &mut Game, pi: usize, id: Cid, d: Dest| { let uid = g.uid(); let mut u = Unit::new(uid, id, pi); u.exhausted = false; match d { Dest::Base => g.players[pi].base.push(u), Dest::Bf(i) => g.bfs[i].units.push(u) } uid };
        g.bfs[0].ctrl = Some(foe);
        mk(&mut g, foe, Cid::named("Jeweled Colossus"), Dest::Bf(0)); mk(&mut g, foe, Cid::named("Soaring Scout"), Dest::Bf(0)); mk(&mut g, foe, Cid::named("Recruit"), Dest::Bf(0));
        let a = mk(&mut g, you, Cid::named("Blazing Scorcher"), Dest::Base); let b = mk(&mut g, you, Cid::named("Chemtech Enforcer"), Dest::Base);
        g.dispatch(you, Action::Move { uids: vec![a, b], dest: Dest::Bf(0) }).unwrap();
        for _ in 0..10 { if g.pending.is_some() { break; } let p = g.priority.unwrap(); let _ = g.dispatch(p, Action::Pass); }
        self.last_log_n = g.log_n; self.last_fx = g.fx_n; self.g = Some(g); self.thinking = None; self.screen = Screen::Game;
    }
    /// Debug scene for screenshots: a game in the middle, your main phase, units at both bases and
    /// on both battlefields, a few runes each, a hand to play from.
    fn scene_board(&mut self) {
        self.goldfish = None;
        let (you, foe) = self.seats();
        let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 5, Some(you));
        g.dispatch(you, Action::Mulligan(vec![])).unwrap(); g.dispatch(foe, Action::Mulligan(vec![])).unwrap();
        let mk = |g: &mut Game, pi: usize, id: Cid, d: Dest| { let uid = g.uid(); let mut u = Unit::new(uid, id, pi); u.exhausted = false; match d { Dest::Base => g.players[pi].base.push(u), Dest::Bf(i) => g.bfs[i].units.push(u) } uid };
        for (pi, doms) in [(you, [Dom::Fury, Dom::Chaos]), (foe, [Dom::Mind, Dom::Order])] { g.players[pi].runes.clear(); for (k, d) in doms.iter().cycle().take(5).enumerate() { let uid = g.uid(); g.players[pi].runes.push(Rune { uid, dom: *d, exhausted: pi == foe && k < 2 }); } }
        mk(&mut g, you, Cid::named("Blazing Scorcher"), Dest::Base);
        mk(&mut g, you, Cid::named("Chemtech Enforcer"), Dest::Bf(0)); mk(&mut g, you, Cid::named("Recruit"), Dest::Bf(0));
        mk(&mut g, foe, Cid::named("Jeweled Colossus"), Dest::Bf(1)); mk(&mut g, foe, Cid::named("Soaring Scout"), Dest::Base);
        g.bfs[0].ctrl = Some(you); g.bfs[1].ctrl = Some(foe);
        g.players[you].points = 3; g.players[foe].points = 5;
        self.last_log_n = g.log_n; self.last_fx = g.fx_n; self.g = Some(g); self.thinking = None; self.screen = Screen::Game;
    }
    /// Debug scene for screenshots: the board with XP in play on both sides (Master Yi, Wuju Master
    /// at 7 XP against Kha'Zix, Voidreaver at 2), a Spend-XP unit selected.
    fn scene_xp(&mut self) {
        let (you, foe) = self.seats();
        let Some(g) = self.g.as_mut() else { return };
        g.players[you].legend.id = Cid::named("Master Yi, Wuju Master"); g.players[you].xp = 7;
        g.players[foe].legend.id = Cid::named("Kha'Zix, Voidreaver"); g.players[foe].xp = 2;
        let uid = g.uid(); let mut u = Unit::new(uid, Cid::named("Crowd Favorite"), you); u.exhausted = false; g.players[you].base.push(u);
        let c = g.uid(); g.players[you].hand.push(Card { uid: c, id: Cid::named("Concentrate") });
        self.sel = Sel::Units(vec![uid]);
    }
    /// Debug scene for screenshots: a third battlefield (Baron Pit) on the board; with `pick`, the
    /// card picker open on Lightning Rush.
    fn scene_baron(&mut self, pick: bool) {
        self.goldfish = None;
        let (you, foe) = self.seats();
        let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 5, Some(you));
        g.dispatch(you, Action::Mulligan(vec![])).unwrap(); g.dispatch(foe, Action::Mulligan(vec![])).unwrap();
        let mk = |g: &mut Game, pi: usize, id: Cid, d: Dest| { let uid = g.uid(); let mut u = Unit::new(uid, id, pi); u.exhausted = false; match d { Dest::Base => g.players[pi].base.push(u), Dest::Bf(i) => g.bfs[i].units.push(u) } uid };
        let uid = g.uid();
        g.bfs.push(Battlefield { uid, id: Cid::named("Baron Pit"), ctrl: Some(you), contested: None, units: vec![], facedown: None, facedown2: None });
        mk(&mut g, you, Cid::named("Baron Nashor"), Dest::Bf(2)); mk(&mut g, you, Cid::named("Blazing Scorcher"), Dest::Bf(0));
        mk(&mut g, foe, Cid::named("Jeweled Colossus"), Dest::Bf(1)); mk(&mut g, foe, Cid::named("Recruit"), Dest::Bf(1));
        g.bfs[0].ctrl = Some(you); g.bfs[1].ctrl = Some(foe);
        if pick {
            for d in [Dom::Order, Dom::Chaos] { for _ in 0..2 { let uid = g.uid(); g.players[you].runes.push(Rune { uid, dom: d, exhausted: false }); } }
            let uid = g.uid(); g.players[you].hand.push(Card { uid, id: Cid::named("Lightning Rush") });
            let _ = g.dispatch(you, Action::play(uid));
            for _ in 0..10 { if g.pending.is_some() { break; } let p = g.priority.unwrap(); let _ = g.dispatch(p, Action::Pass); }
        }
        self.last_log_n = g.log_n; self.last_fx = g.fx_n; self.g = Some(g); self.thinking = None; self.screen = Screen::Game;
    }
    fn scene_neeko(&mut self) {
        self.goldfish = None;
        let (you, foe) = self.seats();
        let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 5, Some(you));
        g.dispatch(you, Action::Mulligan(vec![])).unwrap(); g.dispatch(foe, Action::Mulligan(vec![])).unwrap();
        for d in Dom::ALL { for _ in 0..2 { let uid = g.uid(); g.players[you].runes.push(Rune { uid, dom: d, exhausted: false }); } }
        let uid = g.uid(); g.players[you].hand.push(Card { uid, id: Cid::named("Neeko, Blending In") });
        let _ = g.dispatch(you, Action::play(uid));
        for _ in 0..10 { if g.pending.is_some() { break; } let p = g.priority.unwrap(); let _ = g.dispatch(p, Action::Pass); }
        self.last_log_n = g.log_n; self.last_fx = g.fx_n; self.g = Some(g); self.thinking = None; self.screen = Screen::Game;
    }
    /// (the player at this screen, the other one)
    /// (you, the other player) in 1v1; at a table, the "other" is just another seat.
    fn seats(&self) -> (usize, usize) { (self.seat, if self.seat == 0 { 1 } else { 0 }) }
    fn toast(&mut self, text: String, color: Color32, now: f64) { self.toast_card(text, color, now, None) }
    fn toast_card(&mut self, text: String, color: Color32, now: f64, card: Option<Cid>) { let text = clean(&text); self.toasts.push(Toast { text, color, t0: now, card }); if self.toasts.len() > 6 { self.toasts.remove(0); } }
    /// Remember the names of every card in this game (both decks, battlefields, tokens), longest first.
    fn set_names(&mut self, g: &Game) {
        let mut ids: Vec<Cid> = g.bfs.iter().map(|b| b.id).collect();
        for pl in &g.players {
            ids.push(pl.legend.id); ids.push(pl.champion_id);
            ids.extend(pl.deck.iter().chain(pl.hand.iter()).chain(pl.champion.iter()).map(|c| c.id));
            ids.extend(pl.base.iter().map(|u| u.id)); ids.extend(pl.gear.iter().map(|x| x.id));
        }
        ids.extend(defs().iter().filter(|d| d.token && d.scripted).map(|d| d.id));
        ids.sort(); ids.dedup();
        let mut v: Vec<(&'static str, Cid)> = ids.into_iter().map(|c| (def(c).name, c)).collect();
        v.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.0.cmp(b.0)));
        self.names = v;
    }
    /// The card a log line is about: the first card name in it (the longest at that spot).
    fn card_in(&self, text: &str) -> Option<Cid> {
        let mut best: Option<(usize, Cid)> = None;
        for (n, c) in &self.names {
            // whole names only: "Gold" isn't in "Golden"
            let whole = |i: usize| !text[..i].chars().next_back().map_or(false, |ch| ch.is_alphanumeric()) && !text[i + n.len()..].chars().next().map_or(false, |ch| ch.is_alphanumeric());
            if let Some((i, _)) = text.match_indices(n).find(|(i, _)| whole(*i)) {
                if best.map_or(true, |b| i < b.0) { best = Some((i, *c)); }
            }
        }
        best.map(|b| b.1)
    }

    // ------------------------------------------------------------------ engine bridging
    fn human_has_options(&self, g: &Game) -> bool {
        let (you, _) = self.seats();
        if !ai::playables(g, you).is_empty() { return true; }
        let mut srcs = vec![g.players[you].legend.uid];
        srcs.extend(g.players[you].gear.iter().map(|x| x.uid));
        srcs.extend(g.units().iter().filter(|u| u.ctrl == you).map(|u| u.uid));
        srcs.into_iter().any(|s| g.abilities_of(s).iter().any(|e| g.ability_info(you, e).is_ok()))
    }
    fn skip_stop(&self, g: &Game) -> bool {
        let (you, _) = self.seats();
        if self.full_control { return false; }
        if let Some(top) = g.chain.last() { return top.pi == you || top.is_trigger(); }
        matches!(&g.showdown, Some(sd) if !sd.combat && sd.att == you && sd.plays == 0)
    }
    fn should_stop(&self, g: &Game) -> bool { self.human_has_options(g) && !self.skip_stop(g) }
    fn act(&mut self, g: &mut Game, a: Action, now: f64) {
        let (you, _) = self.seats();
        if let Err(e) = self.submit(g, rb_engine::replay::Input::Act { p: you, a }) { self.sound.play(crate::sound::Sfx::Error); self.toast(e, OPP, now); }
        self.changed(g, now);
    }
    fn changed(&mut self, g: &mut Game, now: f64) {
        let (you, foe) = self.seats();
        self.last_change = now;
        if !matches!(self.sel, Sel::Inspect(..)) { self.sel = Sel::None; }
        // effects
        let fxs: Vec<Fx> = g.fx.iter().filter(|f| f.seq >= self.last_fx).cloned().collect();
        self.last_fx = g.fx_n;
        use crate::sound::Sfx;
        let conquered = fxs.iter().any(|f| matches!(f.kind, FxKind::Conquer(_)));
        for f in &fxs {
            match f.kind {
                FxKind::Play { id, .. } => self.sound.play(match def(id).ctype { CType::Spell => Sfx::PlaySpell, CType::Gear => Sfx::PlayGear, _ => Sfx::PlayUnit }),
                FxKind::Dmg(..) => self.sound.play(Sfx::Hit),
                FxKind::Die { .. } => self.sound.play(Sfx::Die),
                FxKind::Conquer(_) => self.sound.play(Sfx::Conquer),
                FxKind::Score(_) if !conquered => self.sound.play(Sfx::Score),
                FxKind::Turn(pi) => self.sound.play(if pi == you { Sfx::YourTurn } else { Sfx::TheirTurn }),
                FxKind::Draw(pi) if pi == you => self.sound.play(Sfx::Draw),
                FxKind::Hide(..) => self.sound.play(Sfx::Hide),
                FxKind::Move(_) => self.sound.play(Sfx::Move),
                FxKind::Combat(_) => self.sound.play(Sfx::Combat),
                FxKind::Channel(pi) if pi == you => self.sound.play(Sfx::Rune),
                _ => {}
            }
        }
        match g.winner {
            Some(w) if !self.end_sounded => { self.end_sounded = true; self.sound.play(if w == you || g.same_team(w, you) { Sfx::Win } else { Sfx::Lose }); }
            None => self.end_sounded = false,
            _ => {}
        }
        for f in fxs {
            match f.kind {
                FxKind::Enter(uid) => { self.pops.insert(uid, now); }
                FxKind::Dmg(uid, n) => self.floats.push(Float { uid, text: format!("-{n}"), t0: now, color: Color32::from_rgb(255, 90, 90) }),
                FxKind::Die { uid, name: _, pi } => { if let Some(r) = self.rects.get(&uid) { let id = self.rect_ids.get(&uid).copied().unwrap_or(Cid::named("Recruit")); self.ghosts.push(Ghost { rect: *r, id, t0: now, mine: pi == you }); } }
                FxKind::Play { pi, id } if pi != you => self.spot = Some((id, now)),
                FxKind::Score(pi) => { if self.score_pulse.len() < g.players.len() { self.score_pulse.resize(g.players.len(), 0.0); } for p in 0..g.players.len() { if g.same_team(p, pi) { self.score_pulse[p] = now; } } }
                FxKind::Turn(pi) => self.banner = Some(if pi == you { ("YOUR TURN".into(), ME, now) } else if g.players.len() > 2 { (format!("{}'S TURN", g.players[pi].name.to_uppercase()), table_ui::seat_col(g, you, pi), now) } else { ("OPPONENT'S TURN".into(), OPP, now) }),
                _ => {}
            }
        }
        let fresh: Vec<LogEntry> = g.log.iter().filter(|l| l.n >= self.last_log_n).cloned().collect();
        self.last_log_n = g.log_n;
        let imp = |t: &str| ["scores", "score ", "Combat", "conquer", "burn", "win", "dies", "returns to", "hide", "recalled", "fizzles", "instead", "trash"].iter().any(|k| t.contains(k));
        let other = |l: &LogEntry| l.pi.map_or(false, |p| p != you);
        let shown: Vec<&LogEntry> = fresh.iter().filter(|l| !l.text.starts_with('—') && (other(l) || imp(&l.text))).collect();
        for l in shown.iter().rev().take(3).rev() { let c = self.card_in(&l.text); let col = match l.pi { Some(p) if p != you && p < g.players.len() => table_ui::seat_col(g, you, p), _ => ME }; self.toast_card(l.text.clone(), col, now, c); }
        let _ = foe;
    }
    /// The AI's level for the game on screen: league opponents are always Normal.
    fn ai_level(&self) -> ai::Level { if self.mtch.as_ref().map_or(false, |m| m.league.is_some()) { ai::Level::Normal } else { self.level } }
    fn tick(&mut self, g: &mut Game, now: f64) {
        let (you, foe) = self.seats();
        if self.puzzle.is_some() { return self.puzzle_tick(g, now); }
        if g.winner.is_some() { return; }
        if self.table_game() { return self.table_tick(g, now); }
        if self.mp.is_some() { return self.mp_tick(g, now); }
        if self.goldfish.is_some() { return self.goldfish_tick(g, now); }
        // Debug/demo mode: the AI also plays your side (RB_AUTOPLAY=1).
        if std::env::var("RB_AUTOPLAY").is_ok() && now - self.last_change > 0.7 {
            let human_turn = g.pending_req().map_or(false, |r| r.player() == you) || (g.phase == Phase::Mulligan && !g.mull[you]) || g.priority == Some(you);
            if human_turn { ai::ai_step(g); self.changed(g, now); return; }
        }
        let since = now - self.last_change;
        if let Some(req) = g.pending_req().cloned() {
            if req.player() == foe && since > 0.45 { let pol = ai::Policy::new(self.ai_level()); ai::ai_step_with(g, [&pol, &pol]); self.changed(g, now); }
            return;
        }
        let pol = ai::Policy::new(self.ai_level());
        if g.phase == Phase::Mulligan { if g.mull[you] && !g.mull[foe] { let a = ai::ai_act_with(g, foe, &pol); let _ = g.dispatch(foe, a); self.changed(g, now); } return; }
        if g.priority == Some(foe) {
            let delay = if !g.chain.is_empty() { 0.55 } else if g.showdown.is_some() { 0.6 } else { 0.8 };
            // think on a worker thread straight away (Hard takes up to about a second), and play the
            // move once the pause for reading has passed: the thinking hides inside that pause
            let key = g.log_n;
            match &self.thinking {
                None => {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let gc = g.clone();
                    std::thread::spawn(move || { let _ = tx.send(ai::ai_act_with(&gc, foe, &pol)); });
                    self.thinking = Some((rx, key));
                }
                Some((rx, k)) => {
                    if *k != key { self.thinking = None; return; }
                    if since <= delay { return; }
                    let Ok(a) = rx.try_recv() else { return };
                    self.thinking = None;
                    if g.dispatch(foe, a).is_err() { let fb = if !g.chain.is_empty() || g.showdown.is_some() { Action::Pass } else { Action::EndTurn }; let _ = g.dispatch(foe, fb); }
                    self.changed(g, now);
                }
            }
            return;
        }
        if g.priority == Some(you) && (!g.chain.is_empty() || g.showdown.is_some()) && !self.should_stop(g) {
            let top_ai = g.chain.last().map_or(false, |t| t.pi == foe);
            if since > if top_ai { 0.9 } else { 0.3 } { let _ = g.dispatch(you, Action::Pass); self.changed(g, now); }
        }
    }

    // ------------------------------------------------------------------ selection logic
    fn select_card(&mut self, g: &Game, card: Card, fh: Option<usize>, now: f64) {
        let (you, _) = self.seats();
        let info = g.play_info(you, &card, fh);
        let hide = if fh.is_none() { g.hide_info(you, &card) } else { Err(String::new()) };
        let p = Params { accelerate: info.can_accel, discount: info.must_discount, ..Default::default() };
        self.sel = Sel::Card { card, from_hidden: fh, info, hide, p, mode: Mode::None, touched: false };
        self.advance(g, false, now);
    }
    /// Returns true if the action was committed.
    fn advance(&mut self, g: &Game, touched: bool, _now: f64) -> Option<Action> {
        let Sel::Card { info, p, mode, touched: t, .. } = &mut self.sel else { return None };
        if touched { *t = true; }
        if *mode == Mode::HideBf { return None; }
        if !info.ok { *mode = Mode::None; return None; }
        if p.discount && p.discard.is_none() { *mode = Mode::Discard; return None; }
        if info.sac.is_some() && p.sac.is_none() { *mode = Mode::Sac; return None; }
        if let Some(tg) = &info.tg { if p.targets.len() < tg.n.min(tg.options.len()) { *mode = Mode::Tg; return None; } }
        if let Some(l) = &info.locs { if l.len() > 1 && p.loc.is_none() { *mode = Mode::Loc; return None; } }
        *mode = Mode::Ready;
        let _ = g;
        if *t { return self.commit_action(); }
        None
    }
    fn commit_action(&mut self) -> Option<Action> {
        let Sel::Card { card, from_hidden, info, p, .. } = &self.sel else { return None };
        let a = Action::Play { uid: if from_hidden.is_some() { None } else { Some(card.uid) }, from_hidden: *from_hidden, loc: if info.locs.is_some() { Some(p.loc.unwrap_or(Dest::Base)) } else { None }, targets: p.targets.clone(), accelerate: p.accelerate && info.can_accel, discount: p.discount, discard_uid: p.discard, sac: p.sac };
        self.sel = Sel::None;
        Some(a)
    }
    fn sel_targets(&self) -> Vec<u32> {
        match &self.sel {
            Sel::Card { info, mode: Mode::Tg, .. } => info.tg.as_ref().map(|t| t.options.clone()).unwrap_or_default(),
            Sel::Card { info, mode: Mode::Sac, .. } => info.sac.clone().unwrap_or_default(),
            Sel::Ability { tg, .. } => tg.options.clone(),
            _ => vec![],
        }
    }
    fn sel_picked(&self) -> Vec<u32> { match &self.sel { Sel::Card { p, .. } => p.targets.iter().copied().chain(p.sac).collect(), _ => vec![] } }
    fn sel_units(&self) -> Vec<u32> { if let Sel::Units(v) = &self.sel { v.clone() } else { vec![] } }
    fn dest_ok(&self, g: &Game, d: Dest) -> bool {
        match &self.sel {
            Sel::Card { info, mode: Mode::Loc | Mode::Ready, .. } if info.ok => info.locs.as_ref().map_or(false, |l| l.contains(&d)),
            Sel::Card { hide: Ok(b), mode: Mode::HideBf, .. } => matches!(d, Dest::Bf(i) if b.contains(&i)),
            Sel::Units(us) => !us.is_empty() && us.iter().all(|u| g.can_move_to(*u, d)),
            _ => false,
        }
    }

    // ------------------------------------------------------------------ click / drop handling
    fn on_hit(&mut self, g: &mut Game, hit: Hit, now: f64, dropped: bool) {
        let (you, _) = self.seats();
        let mut act: Option<Action> = None;
        match hit {
            Hit::Cat(_) => {}
            Hit::Peek(c) => self.sel = Sel::Inspect(c, None),
            Hit::Unit(uid) | Hit::Gear(uid) => {
                let tg = self.sel_targets();
                if tg.contains(&uid) {
                    match &mut self.sel {
                        Sel::Ability { entry, .. } => { act = Some(Action::Ability { payer: entry.payer, src: entry.src, idx: entry.idx, targets: vec![uid] }); self.sel = Sel::None; }
                        Sel::Card { p, mode, .. } => {
                            if *mode == Mode::Sac { p.sac = Some(uid); } else if let Some(i) = p.targets.iter().position(|x| *x == uid) { p.targets.remove(i); } else { p.targets.push(uid); }
                            act = self.advance(g, true, now);
                        }
                        _ => {}
                    }
                } else if let Some(u) = g.unit(uid).cloned() {
                    if dropped { if let Some(Dest::Bf(i)) = g.loc_of(uid).map(|l| match l { Loc::Bf(i) => Dest::Bf(i), Loc::Base(_) => Dest::Base }) { return self.on_hit(g, Hit::Bf(i), now, true); } }
                    if u.ctrl == you && g.is_open_main(you) && !u.exhausted {
                        if let Sel::Units(v) = &mut self.sel { if let Some(i) = v.iter().position(|x| *x == uid) { v.remove(i); if v.is_empty() { self.sel = Sel::None; } } else { v.push(uid); } }
                        else { self.sel = Sel::Units(vec![uid]); }
                    } else { self.sel = Sel::Inspect(u.id, Some(uid)); }
                } else if let Some(x) = g.gear(uid) { self.sel = Sel::Inspect(x.id, Some(uid)); }
            }
            Hit::Bf(i) | Hit::Fd(i) if self.dest_ok(g, Dest::Bf(i)) => {
                match &mut self.sel {
                    Sel::Card { mode: Mode::HideBf, card, .. } => { act = Some(Action::Hide { uid: card.uid, bf: i }); self.sel = Sel::None; }
                    Sel::Card { p, .. } => { p.loc = Some(Dest::Bf(i)); act = self.commit_action(); }
                    Sel::Units(us) => { act = Some(Action::Move { uids: us.clone(), dest: Dest::Bf(i) }); self.sel = Sel::None; }
                    _ => {}
                }
            }
            Hit::Fd(i) => {
                if let Some(f) = &g.bfs[i].facedown { if f.owner == you { let c = f.card.clone(); self.select_card(g, c, Some(i), now); return; } }
                self.sel = Sel::None;
            }
            Hit::Bf(i) => {
                if dropped { if let Sel::Card { mode: Mode::Ready, .. } = self.sel { act = self.commit_action(); } }
                else if matches!(self.sel, Sel::Units(_)) { self.toast("Those units can't move there".into(), OPP, now); }
                else { self.sel = Sel::Inspect(g.bfs[i].id, None); }
            }
            Hit::Base => {
                if self.dest_ok(g, Dest::Base) {
                    match &mut self.sel {
                        Sel::Card { p, .. } => { p.loc = Some(Dest::Base); act = self.commit_action(); }
                        Sel::Units(us) => { act = Some(Action::Move { uids: us.clone(), dest: Dest::Base }); self.sel = Sel::None; }
                        _ => {}
                    }
                } else if dropped { if let Sel::Card { mode: Mode::Ready, .. } = self.sel { act = self.commit_action(); } }
            }
            Hit::Hand(uid) => {
                if let Sel::Card { mode: Mode::Discard, card, info, p, .. } = &mut self.sel {
                    if uid != card.uid && info.discard_opts.contains(&uid) { p.discard = Some(uid); act = self.advance(g, true, now); return self.finish(g, act, now); }
                }
                if let Sel::Card { card, from_hidden: None, mode, .. } = &self.sel { if card.uid == uid { if *mode == Mode::Ready { act = self.commit_action(); } else { self.sel = Sel::None; } return self.finish(g, act, now); } }
                if let Some(c) = g.card_in_hand(you, uid) { self.select_card(g, c, None, now); }
            }
            Hit::Legend(pi) => { self.sel = Sel::Inspect(g.players[pi].legend.id, Some(g.players[pi].legend.uid)); }
            Hit::Chain(i) => { if let Some(it) = g.chain.get(i) { if let ChainKind::Spell { card, .. } = &it.kind { self.sel = Sel::Inspect(card.id, None); } } }
            Hit::Btn(b) => { act = self.on_btn(g, b, now); }
            Hit::Pick(uid) => self.on_pick(g, uid, now),
            Hit::PickLoc(d) => { self.pick_loc = Some(d); }
        }
        self.finish(g, act, now);
    }
    fn finish(&mut self, g: &mut Game, act: Option<Action>, now: f64) { if let Some(a) = act { self.act(g, a, now); } }
    fn on_pick(&mut self, g: &Game, uid: u32, now: f64) {
        match g.pending_req() {
            Some(Req::Discard { n, .. }) => { if let Some(i) = self.pick.iter().position(|x| *x == uid) { self.pick.remove(i); } else if self.pick.len() < *n { self.pick.push(uid); } }
            Some(Req::PickUnit { .. }) | Some(Req::PickCard { .. }) => { self.pick = vec![uid]; }
            Some(Req::Assign { list, total, .. }) => {
                let amt = |m: &Vec<(u32, i32)>, id: u32| m.iter().filter(|e| e.0 == id).map(|e| e.1).sum::<i32>();
                let used: i32 = self.amap.iter().map(|e| e.1).sum();
                let left = total - used;
                let Some(x) = list.iter().find(|x| x.uid == uid) else { return };
                if left <= 0 { self.toast("All damage is assigned — Confirm or Reset".into(), OPP, now); return; }
                if list.iter().all(|y| amt(&self.amap, y.uid) >= y.lethal) { self.amap.push((uid, left)); return; }
                if amt(&self.amap, uid) >= x.lethal { self.toast(format!("{} already has lethal damage", x.name), OPP, now); return; }
                if !x.tank && list.iter().any(|y| y.tank && amt(&self.amap, y.uid) < y.lethal) { self.toast("Tank units must be assigned lethal damage first".into(), OPP, now); return; }
                let add = (x.lethal - amt(&self.amap, uid)).min(left);
                self.amap.push((uid, add));
            }
            None if g.phase == Phase::Mulligan => { if let Some(i) = self.pick.iter().position(|x| *x == uid) { self.pick.remove(i); } else if self.pick.len() < 2 { self.pick.push(uid); } }
            _ => {}
        }
    }
    fn on_btn(&mut self, g: &mut Game, b: Btn, now: f64) -> Option<Action> {
        let (you, _) = self.seats();
        if self.puzzle.is_some() && matches!(b, Btn::Menu | Btn::ToMenu | Btn::PzRestart | Btn::PzShow | Btn::PzNext | Btn::PzBack | Btn::PzHand) { self.on_puzzle_game_btn(g, b, now); return None; }
        match b {
            Btn::Main => { if g.pending.is_none() && g.has_priority(you) { self.sel = Sel::None; return Some(if !g.chain.is_empty() || g.showdown.is_some() { Action::Pass } else { Action::EndTurn }); } }
            Btn::Play => { if let Sel::Card { p, mode, .. } = &mut self.sel { if *mode == Mode::Loc { p.loc = Some(Dest::Base); } return self.commit_action(); } }
            Btn::Hide => { if let Sel::Card { hide: Ok(bfs), card, mode, .. } = &mut self.sel { if bfs.len() == 1 { let a = Action::Hide { uid: card.uid, bf: bfs[0] }; self.sel = Sel::None; return Some(a); } *mode = Mode::HideBf; } }
            Btn::Cancel => self.sel = Sel::None,
            Btn::SoundMute | Btn::SoundVol(_) => self.sound_btn(b),
            Btn::Accel => { if let Sel::Card { p, .. } = &mut self.sel { p.accelerate = !p.accelerate; } }
            Btn::Disc => { if let Sel::Card { p, mode, .. } = &mut self.sel { p.discount = !p.discount; p.discard = None; *mode = Mode::None; } return self.advance(g, false, now); }
            Btn::Ab(i) => {
                let Some(e) = self.last_abil.get(i).cloned() else { return None };
                match g.ability_info(you, &e) {
                    Err(m) => self.toast(m, OPP, now),
                    Ok(Some(tg)) => self.sel = Sel::Ability { entry: e, tg },
                    Ok(None) => { self.sel = Sel::None; return Some(Action::Ability { payer: e.payer, src: e.src, idx: e.idx, targets: vec![] }); }
                }
            }
            Btn::Log | Btn::Help | Btn::Pile(..) => { self.overlay = if self.overlay == Some(b) { None } else { Some(b) }; self.log_scroll = 0.0; }
            Btn::CloseOverlay => self.overlay = None,
            Btn::FullCtl => self.full_control = !self.full_control,
            Btn::Menu | Btn::ToMenu if self.mtch.as_ref().map_or(false, |m| m.league.is_some()) => { self.record_game(g); self.keep_last(g); self.overlay = None; self.league_after_game(now); }
            Btn::Menu | Btn::ToMenu => { self.screen = Screen::Menu; self.overlay = None; }
            Btn::Concede if self.table_game() => {
                let armed = self.table.as_ref().map_or(false, |t| t.concede_armed);
                if !armed { if let Some(t) = self.table.as_mut() { t.concede_armed = true; } }
                else { if let Some(t) = self.table.as_mut() { t.concede_armed = false; } let you = self.seat; if let Err(e) = self.submit(g, rb_engine::replay::Input::Act { p: you, a: Action::Concede }) { self.toast(e, OPP, now); } self.changed(g, now); }
            }
            Btn::TblAgain => { self.save_live(g, now); if self.table.as_ref().and_then(|t| t.net.as_ref()).map_or(false, |n| n.hosting()) { self.party_lobby(); } if let Some(t) = self.table.as_mut() { t.playing = false; } self.screen = Screen::Table; }
            Btn::TblToAi(_) => { let _ = self.on_party_btn(b, now); }
            Btn::Concede => {
                let armed = self.mp.as_ref().map_or(false, |m| m.leave_armed);
                if armed { self.mp_concede(g); } else if let Some(m) = self.mp.as_mut() { m.leave_armed = true; }
            }
            Btn::Chat | Btn::ChatQuick(_) | Btn::ChatSend | Btn::MpLeave | Btn::MpLobby => { self.record_game(g); self.keep_last(g); self.on_mp_btn(b, now) }
            Btn::MullConfirm => { let a = Action::Mulligan(self.pick.clone()); self.pick.clear(); return Some(a); }
            Btn::PDone => { let v = self.pick.clone(); self.respond(g, Ans::Cards(v), now); }
            Btn::PYes => self.respond(g, Ans::Bool(true), now),
            Btn::PMode(i) => self.respond(g, Ans::Mode(i as usize), now),
            Btn::PNo => self.respond(g, Ans::Bool(false), now),
            Btn::PSkip => self.respond(g, Ans::Uid(None), now),
            Btn::PConfirm => {
                match g.pending_req() { Some(Req::PickLoc { .. }) => { if let Some(d) = self.pick_loc { self.respond(g, Ans::Loc(d), now); } } _ => { let v = self.pick.first().copied(); self.respond(g, Ans::Uid(v), now); } }
            }
            Btn::AReset => self.amap.clear(),
            Btn::AAuto => { if let Some(Req::Assign { list, total, .. }) = g.pending_req() { self.amap = auto_assign(list, *total); } }
            Btn::ADone => {
                if let Some(Req::Assign { list, total, .. }) = g.pending_req().cloned() {
                    let mut merged: Vec<(u32, i32)> = vec![];
                    for (u, n) in &self.amap { if let Some(e) = merged.iter_mut().find(|e| e.0 == *u) { e.1 += n; } else { merged.push((*u, *n)); } }
                    match assign_error(&list, total, &merged) { Some(e) => self.toast(e.into(), OPP, now), None => self.respond(g, Ans::Assign(merged), now) }
                }
            }
            Btn::Start | Btn::Again => self.start_match(now),
            Btn::Goldfish(f) => if let Some(lib) = self.goldfish.as_ref().map(|x| x.lib) { self.start_goldfish(lib, f == 0, now); },
            Btn::GoldfishDone => { if let Some(x) = self.goldfish.take() { self.deck_sel = x.lib.min(self.library.len().saturating_sub(1)); } self.screen = Screen::Decks; self.deck_for = None; self.overlay = None; }
            Btn::NextGame | Btn::MatchQuit => { self.record_game(g); self.keep_last(g); self.on_match_btn(b, now) }
            Btn::First(f) => self.first_pref = f,
            _ => {}
        }
        None
    }
    #[cfg(test)]
    fn on_btn_for_test(&mut self, b: Btn, now: f64) { let mut g = self.g.take().unwrap(); let _ = self.on_btn(&mut g, b, now); if self.g.is_none() { self.g = Some(g); } }
    fn respond(&mut self, g: &mut Game, a: Ans, now: f64) {
        let (you, _) = self.seats();
        self.pick.clear(); self.amap.clear(); self.pick_loc = None; self.prompt_key = None;
        // (the next prompt's cards start at the top)
        self.ph.scroll.remove(&phone::pg::PROMPT);
        if let Err(e) = self.submit(g, rb_engine::replay::Input::Ans { p: you, a }) { self.toast(e, OPP, now); }
        self.changed(g, now);
    }
}

// ============================================================================ eframe
impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.frame_ui(ui, frame);
        if crate::platform::PHONE {
            // iPhone: egui has no clipboard there, so copies go to UIPasteboard
            let copies: Vec<String> = ui.ctx().output(|o| o.commands.iter().filter_map(|c| if let egui::OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None }).collect());
            for c in copies { crate::platform::copy(&c); }
            // the screen stays on while a long run goes (it pauses when the app is closed)
            crate::platform::keep_screen_on(self.theory.as_ref().map_or(false, |t| t.running()) || self.speed_job.is_some());
            // the app can be closed at any moment once it's in the background: save a game in progress now
            let focused = ui.ctx().input(|i| i.focused);
            if !focused && self.was_focused { if let Some(g) = self.g.as_ref() { self.snapshot_live(g); } }
            self.was_focused = focused;
        }
    }
    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] { [0.02, 0.063, 0.078, 1.0] }
    /// Closing the window mid-game still saves its replay.
    #[cfg(not(target_os = "ios"))]
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) { if let Some(g) = self.g.take() { self.save_live(&g, 0.0); } }
    #[cfg(target_os = "ios")]
    fn on_exit(&mut self) { if let Some(g) = self.g.take() { self.save_live(&g, 0.0); } }
}

impl App {
    fn frame_ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let (you, _) = self.seats();
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        crate::art::pump(&ctx);
        if self.screen == Screen::Builder && (crate::prices::status().2 || crate::webdecks::status().2) { ctx.request_repaint_after(std::time::Duration::from_millis(300)); }
        // a theorycraft run finishing in the background
        if let Some((m, c)) = self.theory.as_mut().and_then(|t| t.poll()) { self.toast(m, c, now); }
        self.poll_mp(now);
        self.poll_party(now);
        self.poll_speed(&ctx, now);
        self.poll_meta_view(&ctx);
        self.poll_top_view(&ctx);
        // the game log and piles belong to a game or replay: they don't follow you to other screens
        if !matches!(self.screen, Screen::Game | Screen::Replay) && matches!(self.overlay, Some(Btn::Log) | Some(Btn::Pile(..))) { self.overlay = None; }
        // you sit in seat 0 except with a friend (as the guest) or watching a replay you played from seat 1,
        // however you left those (QA pass 6: the replay viewer's Menu button kept seat 1)
        // a puzzle lives on the game screen: anywhere else, it's over (and a puzzle seats you where its winning side sat)
        if self.puzzle.is_some() && self.screen != Screen::Game { self.puzzle = None; }
        if self.mp.is_none() && self.screen != Screen::Replay { self.seat = self.puzzle.as_ref().map_or(0, |r| r.p.me); }
        self.poll_match();
        self.poll_live(now);
        if self.mp.as_ref().map_or(false, |m| !m.connected) { ctx.request_repaint_after(std::time::Duration::from_millis(100)); }
        let view = ui.max_rect();
        let resp = ui.interact(view, ui.scope_id().with("canvas"), Sense::click_and_drag());
        let painter = ui.painter().clone();
        // phone or desktop layouts, by the window's size; on a phone everything stays in the safe area
        self.form = phone::form_of(view);
        background(&painter, view, now, self.form.phone());
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Touch { .. }))) { phone::set_touch(true); }
        let touch = phone::touch();
        // a held finger shouldn't click when it lifts (holding is how you read a card)
        let hold = if touch { 0.42 } else { 0.8 };
        if ctx.options(|o| o.input_options.max_click_duration) != hold { ctx.options_mut(|o| o.input_options.max_click_duration = hold); }
        let full = if self.form.phone() { phone::safe(&ctx, view) } else { view };
        // the phone's game style, and where a finger is pressing (not dragging) for buttons that sink
        let press = if self.form.phone() { ctx.input(|i| if i.pointer.primary_down() && !i.pointer.is_decidedly_dragging() { i.pointer.latest_pos() } else { None }) } else { None };
        crate::draw::set_game_style(self.form.phone(), press);
        // debug: RB_HOVER="x,y" pretends the pointer rests there (screenshots of hover states and tips)
        let fake = std::env::var("RB_HOVER").ok().and_then(|v| { let (a, b) = v.split_once(',')?; Some(pos2(a.trim().parse().ok()?, b.trim().parse().ok()?)) });
        // with fingers there's only "hover" while one is down
        let hp = fake.or_else(|| ctx.input(|i| if touch && !i.pointer.primary_down() { None } else { i.pointer.hover_pos() }));
        self.cur_hover = hp.and_then(|p| phone::pick(p, &self.last_hits));
        let mut fr = Frame::default();
        let mut g_opt = self.g.take();
        // menu screens sit under the section bar; a game in progress takes the whole window
        let nav = self.tab();
        if nav.is_none() { self.ph.more = false; }
        let page = match nav { Some(_) if self.form.phone() => self.phone_page(full), Some(_) => Rect::from_min_max(pos2(full.left(), full.top() + NAV_H), full.max), None => full };
        match self.screen {
            Screen::Menu => self.draw_menu(&painter, page, now, &mut fr),
            Screen::Decks => self.draw_decks(&painter, page, now, &mut fr),
            Screen::Builder => self.draw_builder(&painter, page, now, &mut fr),
            Screen::Theory => self.draw_theory(&painter, page, now, &mut fr),
            Screen::Setup => self.draw_setup(&painter, full, now, &mut fr),
            Screen::Sideboard => self.draw_sideboard(&painter, full, now, &mut fr),
            Screen::Game => if let Some(g) = &g_opt { self.draw_game(&ctx, &painter, full, g, now, &mut fr) },
            Screen::Replays => self.draw_replays(&painter, page, now, &mut fr),
            Screen::Replay => if let Some(v) = &self.viewer { self.draw_game(&ctx, &painter, full, v.game(), now, &mut fr) },
            Screen::Mp => self.draw_mp(&painter, page, now, &mut fr),
            Screen::Stats => self.draw_stats(&painter, page, &mut fr),
            Screen::MetaUpdate => self.draw_meta_update(&painter, page, &mut fr),
            Screen::TopUpdate => self.draw_top_update(&painter, page, &mut fr),
            Screen::Table => self.draw_table(&painter, page, now, &mut fr),
            Screen::League => self.draw_league(&painter, page, now, &mut fr),
            Screen::Puzzles => self.draw_puzzles(&painter, page, now, &mut fr),
        }
        // a phone: a new screen fades in (a game's quick transition, not a cut)
        if self.form.phone() {
            let key = (self.screen, self.ph.deck_open, self.ph.sub);
            if self.ph.seen != Some(key) { if self.ph.seen.is_some() { self.ph.trans = now; } self.ph.seen = Some(key); }
            let t = ((now - self.ph.trans) / 0.24) as f32;
            if (0.0..1.0).contains(&t) { painter.rect_filled(page.expand(2.0), 0.0, alpha(Color32::from_rgb(8, 14, 26), 0.9 * (1.0 - t).powf(1.7))); ctx.request_repaint(); }
        }
        if let Some(t) = nav {
            if self.form.phone() {
                let dialog = fr.hits.iter().any(|h| h.2);
                self.draw_phone_nav(&painter, view, full, t, now, &mut fr);
                if dialog && !self.ph.more { let bar = if self.form == Form::Tall { Rect::from_min_max(pos2(view.left(), full.bottom() - phone::TAB_H), view.max) } else { Rect::from_min_max(view.min, pos2(full.left() + phone::RAIL_W, view.bottom())) }; painter.rect_filled(bar, 0.0, alpha(BG0, 0.82)); }
            } else {
                let bar = self.draw_nav(&painter, full, t, now, &mut fr);
                // under a dialog the bar dims with the page, and its clicks are held back with the page's
                if fr.hits.iter().any(|h| h.2) { painter.rect_filled(bar, 0.0, alpha(BG0, 0.82)); }
            }
        }
        if self.upd { self.draw_updates(&painter, full, &mut fr); }
        // with a friend: chat over the lobby and match screens (the game draws its own), and the connection banner
        if self.mp.is_some() {
            if self.overlay == Some(Btn::Chat) && self.screen != Screen::Game { self.draw_chat(&painter, full, &mut fr); }
            self.draw_mp_banner(&painter, full, now);
        }
        // hover help: the last tip under a resting pointer
        if let Some(hpos) = hp {
            let still = fake.is_some() || ctx.input(|i| i.pointer.time_since_last_movement()) > if touch { 0.4 } else { 0.35 };
            // under a pop-up, only its own buttons may show help
            let modal = fr.hits.iter().any(|h| h.2);
            let over_modal = fr.hits.iter().any(|(r, _, m)| *m && r.contains(hpos));
            if let Some((tr, text)) = fr.tips.iter().rev().find(|(r, _)| r.contains(hpos)).filter(|_| !modal || over_modal) {
                if still { draw_tip(&painter, full, hpos, *tr, text); } else { ctx.request_repaint_after(std::time::Duration::from_millis(120)); }
            }
        }
        // a phone: press and hold a card on a menu screen to read it
        if self.form.phone() && !matches!(self.screen, Screen::Game | Screen::Replay) { self.hold_cat_reader(&ctx, &painter, full); }
        // ---------------- input
        let pointer = ctx.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()));
        let top_hit = |pos: Pos2, hits: &Vec<(Rect, Hit, bool)>| -> Option<Hit> { phone::pick(pos, hits) };
        if resp.clicked() { if let Some(Hit::Btn(_)) = pointer.and_then(|pos| top_hit(pos, &fr.hits)) { self.sound.play(crate::sound::Sfx::Click); } }
        // phone pages scroll under a finger
        // (phone pages scroll; on desktop only a prompt with more cards than fit registers one)
        if !fr.pages.is_empty() { self.phone_scroll(&ctx, pointer, &fr.pages); }
        // the section bar and its sound control work the same on every menu screen (and More, and card art from it)
        let shell_click = if nav.is_some() && resp.clicked() { match pointer.and_then(|pos| top_hit(pos, &fr.hits)) { Some(Hit::Btn(b @ (Btn::Nav(_) | Btn::SoundMute | Btn::SoundVol(_) | Btn::PhMore))) => Some(b), Some(Hit::Btn(Btn::ArtToggle)) if self.ph.more => Some(Btn::ArtToggle), Some(Hit::Btn(Btn::Upd(5))) if self.ph.more => Some(Btn::Upd(5)), _ => None } } else { None };
        // the phone board's drawer: ☰ opens and closes it, anything chosen in it closes it
        if self.form.phone() && matches!(self.screen, Screen::Game | Screen::Replay) && resp.clicked() {
            match pointer.and_then(|pos| top_hit(pos, &fr.hits)) {
                Some(Hit::Btn(Btn::PhDrawer)) => { self.ph.drawer = !self.ph.drawer; }
                Some(Hit::Btn(Btn::SoundMute | Btn::SoundVol(_))) if self.ph.drawer => {}
                Some(Hit::Btn(_)) if self.ph.drawer => self.ph.drawer = false,
                _ => {}
            }
        }
        if !matches!(self.screen, Screen::Game | Screen::Replay) { self.ph.drawer = false; }
        self.poll_content(now);
        if self.upd {
            self.updates_input(&ctx, now);
            if resp.clicked() { if let Some(Hit::Btn(b @ Btn::Upd(_))) = pointer.and_then(|pos| top_hit(pos, &fr.hits)) { self.on_upd_btn(b, now); } }
        } else if let Some(b) = shell_click {
            match b {
                Btn::Nav(k) => { self.ph.more = false; self.nav_to(Tab::ALL[(k as usize).min(Tab::ALL.len() - 1)], &ctx, now) }
                Btn::PhMore => self.ph.more = !self.ph.more,
                Btn::ArtToggle => self.on_menu_btn(Btn::ArtToggle, &ctx, now),
                Btn::Upd(5) => self.open_updates(),
                _ => self.sound_btn(b),
            }
        } else if let Some(g) = g_opt.as_mut().filter(|_| self.screen == Screen::Game) {
            let locked = self.puzzle_locked();
            if resp.drag_started() && !locked {
                let origin = ctx.input(|i| i.pointer.press_origin()).unwrap_or_default();
                let h = top_hit(origin, &fr.hits);
                match h {
                    Some(Hit::Hand(uid)) if g.pending.is_none() => { if !matches!(&self.sel, Sel::Card { card, .. } if card.uid == uid) { if let Some(c) = g.card_in_hand(you, uid) { self.select_card(g, c, None, now); } } self.drag = h; }
                    Some(Hit::Unit(uid)) if g.unit(uid).map_or(false, |u| u.ctrl == you && !u.exhausted) && g.is_open_main(you) && !matches!(self.sel, Sel::Card { .. } | Sel::Ability { .. }) => {
                        let mut v = self.sel_units(); if !v.contains(&uid) { v = vec![uid]; } self.sel = Sel::Units(v); self.drag = h;
                    }
                    _ => {}
                }
            }
            if resp.drag_stopped() {
                if self.drag.take().is_some() { if let Some(pos) = pointer { if let Some(h) = top_hit(pos, &fr.hits) { self.on_hit(g, h, now, true); } } }
            } else if resp.clicked() {
                if let Some(pos) = pointer { match top_hit(pos, &fr.hits) { Some(h) => self.on_hit(g, h, now, false), None => if !matches!(self.sel, Sel::None) && g.pending.is_none() { self.sel = Sel::None } } }
            }
            if resp.secondary_clicked() && !touch { self.sel = Sel::None; }
            if ctx.input(|i| i.key_pressed(Key::Escape)) { self.sel = Sel::None; self.overlay = None; }
            if !locked && self.overlay != Some(Btn::Chat) && ctx.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)) && g.pending.is_none() { let a = self.on_btn(g, Btn::Main, now); self.finish(g, a, now); }
            if self.overlay.is_some() { let dy = if self.form.phone() { self.scroll_dy(&ctx) } else { ctx.input(|i| i.smooth_scroll_delta.y) }; self.overlay_scroll(dy); }
            self.tick(g, now);
        } else if self.screen == Screen::Replay {
            self.replay_input(&ctx, &resp, pointer, &fr, now);
        } else if self.screen == Screen::Replays {
            self.replays_input(&ctx, &resp, pointer, &fr, now);
        } else if self.screen == Screen::Stats {
            self.stats_input(&ctx, &resp, pointer, &fr);
        } else if self.screen == Screen::MetaUpdate {
            self.meta_input(&ctx, &resp, pointer, &fr, now);
        } else if self.screen == Screen::TopUpdate {
            self.top_input(&ctx, &resp, pointer, &fr, now);
        } else if self.screen == Screen::League {
            self.league_input(&ctx, &resp, pointer, &fr, now);
        } else {
            self.menu_input(ui, &ctx, &resp, pointer, &fr, now);
        }
        if std::mem::take(&mut self.drop_g) { g_opt = None; }
        if self.g.is_none() { self.g = g_opt; }
        self.mp_text(ui, &ctx, &fr, now);
        // remember geometry for next frame (hover + death ghosts)
        self.rects.extend(fr.rects.drain());
        self.rect_ids.extend(fr.ids.drain());
        self.last_hits = fr.hits;
        self.last_abil = fr.abil;
        ctx.set_cursor_icon(if self.drag.is_some() { egui::CursorIcon::Grabbing } else if self.cur_hover.is_some() { egui::CursorIcon::PointingHand } else { egui::CursorIcon::Default });
        self.toasts.retain(|t| now - t.t0 < if self.screen == Screen::Game { 9.0 } else { 4.2 });
        self.floats.retain(|f| now - f.t0 < 1.1);
        self.ghosts.retain(|gh| now - gh.t0 < 0.6);
        self.pops.retain(|_, t| now - *t < 0.6);
        ctx.request_repaint();
    }
}

/// A hover tip under (or above) the area it explains, kept on screen.
fn draw_tip(p: &Painter, full: Rect, at: Pos2, area: Rect, text: &str) {
    let gal = p.layout(text.to_string(), body(13.0), TXT, 320.0);
    let sz = gal.size() + vec2(20.0, 14.0);
    let mut pos = pos2(at.x - 12.0, area.bottom() + 6.0);
    if pos.y + sz.y > full.bottom() - 4.0 { pos.y = area.top() - 6.0 - sz.y; }
    pos.x = pos.x.clamp(full.left() + 4.0, full.right() - sz.x - 4.0);
    let r = Rect::from_min_size(pos, sz);
    p.rect_filled(r.expand(1.0), 6.0, alpha(Color32::BLACK, 0.5));
    p.rect_filled(r, 5.0, Color32::from_rgb(14, 22, 32));
    p.rect_stroke(r, 5.0, Stroke::new(1.0, GOLD_DK), egui::StrokeKind::Inside);
    p.galley(r.min + vec2(10.0, 7.0), gal, TXT);
}

/// What a unit or gear on the board is doing now, for the card reader.
pub(crate) fn live_of(g: &Game, uid: u32) -> Option<Live> {
    if let Some(u) = g.unit(uid) {
        let mut notes: Vec<String> = vec![];
        if u.exhausted { notes.push("Exhausted".into()); }
        if u.stunned { notes.push("Stunned".into()); }
        if u.buff { notes.push("Buff".into()); }
        if u.temporary { notes.push("Temporary".into()); }
        let a = g.assault(u); if a > 0 && def(u.id).assault == 0 { notes.push(format!("Assault {a}")); }
        if g.shield(u) > 0 && def(u.id).shield == 0 { notes.push(format!("Shield {}", g.shield(u))); }
        if g.ganking(u) && !def(u.id).ganking { notes.push("Ganking".into()); }
        for e in g.players.iter().flat_map(|p| p.gear.iter()).filter(|e| e.attached == Some(uid)) { notes.push(format!("+ {}", def(e.id).short)); }
        if u.orig_id.is_some() { notes.push(format!("Copy of {}", def(u.id).short)); }
        return Some(Live { might: Some((g.might(u), def(u.id).might)), damage: u.damage, notes });
    }
    if let Some(e) = g.gear(uid) {
        let mut notes: Vec<String> = vec![];
        if e.exhausted { notes.push("Exhausted".into()); }
        if let Some(t) = e.attached { notes.push(format!("On {}", g.name_of(t))); }
        if e.temporary { notes.push("Temporary".into()); }
        return Some(Live { might: None, damage: 0, notes });
    }
    None
}

fn background(p: &Painter, r: Rect, _now: f64, phone: bool) {
    // the client's ground: near-black navy, a cool light from above, a faint hextech lattice
    // (the phone's game style: a deeper navy with a warm gold light from above, like a game's lobby)
    grad_rr(p, r.expand(2.0), 0.0, 0.0, if phone { Color32::from_rgb(12, 24, 42) } else { Color32::from_rgb(6, 20, 34) }, BG0);
    let top = pos2(r.center().x, r.top() - r.height() * 0.25);
    for k in 0..12 { p.circle_filled(top, r.width() * (0.66 - k as f32 * 0.045), alpha(Color32::from_rgb(20, 70, 110), 0.016)); }
    if phone {
        let warm = pos2(r.center().x, r.top() + r.height() * 0.08);
        for k in 0..14 { p.circle_filled(warm, r.width().max(r.height()) * (0.62 - k as f32 * 0.04), alpha(Color32::from_rgb(150, 110, 50), 0.014)); }
    }
    let s = 46.0; let h = s * 0.866;
    let st = Stroke::new(1.0, alpha(GOLD, 0.022));
    let mut y = r.top(); let mut row = 0;
    while y < r.bottom() + h {
        let mut x = r.left() + if row % 2 == 1 { s * 0.75 } else { 0.0 };
        while x < r.right() + s { let c = pos2(x, y); let pts: Vec<Pos2> = (0..7).map(|i| { let t = std::f32::consts::TAU / 6.0 * i as f32; c + vec2(t.cos(), t.sin()) * (s / 2.0) }).collect(); p.add(egui::Shape::line(pts, st)); x += s * 1.5; }
        y += h / 2.0; row += 1;
    }
    for k in 0..8 { let e = k as f32 * 12.0; outline_rr(p, r.shrink(e), 0.0, 0.0, Stroke::new(12.0, alpha(Color32::BLACK, 0.07 * (1.0 - k as f32 / 8.0)))); }
}

// ============================================================================ drawing
impl App {

    fn draw_game(&self, ctx: &egui::Context, p: &Painter, full: Rect, g: &Game, now: f64, fr: &mut Frame) {
        if self.form.phone() { return self.draw_game_phone(ctx, p, full, g, now, fr); }
        let (you, foe) = self.seats();
        let sw = 310.0;
        let board = Rect::from_min_max(full.min, pos2(full.max.x - sw, full.max.y));
        let side = Rect::from_min_max(pos2(board.max.x, full.min.y), full.max);
        let k = (board.height() / 900.0).clamp(0.72, 1.25);
        let uw = 92.0 * k; let uh = 112.0 * k;
        let top_h = 74.0 * k; let bot_h = 214.0 * k; let base_h = uh + 26.0 * k;
        let opp_bar = Rect::from_min_size(board.min, vec2(board.width(), top_h));
        let opp_base = Rect::from_min_size(pos2(board.min.x, opp_bar.max.y), vec2(board.width(), base_h));
        let bottom = Rect::from_min_max(pos2(board.min.x, board.max.y - bot_h), board.max);
        let my_base = Rect::from_min_max(pos2(board.min.x, bottom.min.y - base_h), pos2(board.max.x, bottom.min.y));
        // a puzzle's goal gets a strip of its own over the battlefields
        let pz_h = if self.puzzle.is_some() && self.screen != Screen::Replay { 50.0 } else { 0.0 };
        let pz_strip = Rect::from_min_max(pos2(board.min.x + 14.0, opp_base.max.y + 4.0), pos2(board.max.x - 14.0, opp_base.max.y + 4.0 + pz_h));
        let bf_area = Rect::from_min_max(pos2(board.min.x + 14.0, opp_base.max.y + 6.0 + pz_h), pos2(board.max.x - 14.0, my_base.min.y - 6.0));
        let targets = self.sel_targets(); let picked = self.sel_picked(); let sel_units = self.sel_units();
        // watching a replay: nothing is playable, and the AI's cards can be shown
        let replay = self.screen == Screen::Replay;
        let reveal = (replay && self.viewer.as_ref().map_or(false, |v| v.reveal)) || self.puzzle_reveal();
        let open = g.is_open_main(you) && !replay && !self.puzzle_locked();
        let unit_stats = |u: &Unit| -> UnitStats {
            let mut kws = vec![];
            let a = g.assault(u); if a > 0 { kws.push(if a > 1 { "ASSAULT 2" } else { "ASSAULT" }); }
            if g.shield(u) > 0 { kws.push("SHIELD"); } if g.ganking(u) { kws.push("GANK"); } if def(u.id).deathknell { kws.push("DEATHKNELL"); } if u.temporary { kws.push("TEMP"); }
            if !g.abilities_of(u.uid).is_empty() { kws.push("ABILITY"); }
            UnitStats { might: g.might(u), base: def(u.id).might, damage: u.damage, exhausted: u.exhausted, kws }
        };
        let draw_units = |fr: &mut Frame, units: Vec<&Unit>, row: Rect| {
            let n = units.len() as f32; let gap = 10.0 * k;
            let total = n * uw + (n - 1.0).max(0.0) * gap;
            let scale = if total > row.width() - 20.0 { (row.width() - 20.0) / total } else { 1.0 };
            let mut x = row.center().x - total * scale / 2.0;
            for u in units {
                let r = Rect::from_min_size(pos2(x, row.center().y - uh * scale / 2.0), vec2(uw, uh) * scale);
                let pop = self.pops.get(&u.uid).map(|t| ((now - t) / 0.45).min(1.0) as f32);
                let sc = pop.map(|t| 0.3 + 0.7 * ease_back(t)).unwrap_or(1.0);
                let mine = u.ctrl == you;
                let can = mine && open && !u.exhausted && matches!(self.sel, Sel::None | Sel::Units(_) | Sel::Inspect(..));
                let glow_c = if picked.contains(&u.uid) { Some(Color32::WHITE) } else if targets.contains(&u.uid) { Some(WARN) } else if can { Some(OK) } else { None };
                let hov = self.cur_hover == Some(Hit::Unit(u.uid));
                unit_token(p, r, u.id, &unit_stats(u), UnitLook { glow: glow_c, selected: sel_units.contains(&u.uid), scale: sc * if hov { 1.04 } else { 1.0 }, alpha: 0.0, mine, hover: hov, ring: if g.players.len() > 2 && !mine { Some(table_ui::seat_col(g, you, u.ctrl)) } else { None } });
                fr.hits.push((r, Hit::Unit(u.uid), false)); fr.rects.insert(u.uid, r); fr.ids.insert(u.uid, u.id);
                x += (uw + gap) * scale;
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
                let col = Rect::from_min_size(pos2(area.left() + 14.0 + j as f32 * (cw + 14.0), area.top() + 6.0), vec2(cw, area.height() - 8.0));
                let sc = table_ui::seat_col(g, you, o);
                let pl = &g.players[o];
                let bar = Rect::from_min_size(col.min, vec2(cw, top_h - 10.0));
                let active = g.active == o && g.phase == Phase::Main;
                panel(p, bar, 12.0, alpha(sc, if active { 0.95 } else { 0.5 }));
                if active { glow(p, bar, 3.0, 0.0, sc, 10.0, 0.55 + 0.25 * (now as f32 * 3.0).sin()); }
                let lh = bar.height() - 10.0;
                let pc = pos2(bar.left() + 8.0 + lh / 2.8, bar.center().y);
                self.portrait(p, pc, lh, g, o, fr);
                let tx = pc.x + lh / 2.8 + 10.0;
                let ally = g.mode == rb_engine::game::Mode::Duo && g.same_team(o, you);
                let tag = if g.out[o] { format!("{} · OUT", pl.name) } else if ally { format!("ALLY · {}", pl.name) } else { pl.name.clone() };
                label(p, pos2(tx, bar.top() + 13.0 * k), Align2::LEFT_CENTER, &clip_text(p, &tag, bold(11.0), bar.right() - tx - 70.0), 11.0, sc);
                // points: a number and small pips
                let v = g.victory();
                let step = ((bar.right() - tx - 50.0) / v as f32).min(13.0 * k);
                for pi_ in 0..v { let c = pos2(tx + 4.0 + pi_ as f32 * step, bar.top() + 32.0 * k); let on = pi_ < pl.points; p.add(egui::Shape::convex_polygon(vec![c + vec2(0.0, -5.0) * k, c + vec2(4.5, 0.0) * k, c + vec2(0.0, 5.0) * k, c + vec2(-4.5, 0.0) * k], if on { GOLD } else { Color32::from_rgb(14, 22, 30) }, Stroke::new(1.0, alpha(GOLD_DK, 0.9)))); }
                let pulse = self.score_pulse.get(o).map_or(9.0, |t| now - t);
                text_rot(p, pos2(bar.right() - 10.0, bar.top() + 22.0 * k), Align2::RIGHT_CENTER, &pl.points.to_string(), figure(if pulse < 0.8 { 26.0 } else { 22.0 } * k), GOLD2, 0.0);
                let info = format!("{} in hand · {}/{} runes · deck {}{}", pl.hand.len(), pl.runes.iter().filter(|r| !r.exhausted).count(), pl.runes.len(), pl.deck.len(), if rb_engine::ai::uses_xp(g, o, false) { format!(" · {} XP", pl.xp) } else { String::new() });
                text_rot(p, pos2(tx, bar.bottom() - 11.0 * k), Align2::LEFT_CENTER, &clip_text(p, &info, body(11.5 * k), bar.right() - tx - 8.0), body(11.5 * k), DIM, 0.0);
                // their base: units, then gear on the right; their trash opens from a small tab
                let base = Rect::from_min_max(pos2(col.left(), bar.bottom() + 4.0), col.max);
                zone(p, base, "", sc, false, now);
                let gw = (pl.gear.len().min(4) as f32 * 0.5).ceil() * 2.0 * 30.0 * k;
                let ur = Rect::from_min_max(base.min, pos2(base.max.x - gw.max(0.0), base.max.y));
                let mut ou: Vec<&Unit> = pl.base.iter().collect(); ou.sort_by_key(|u| u.uid);
                draw_units(fr, ou, ur.shrink2(vec2(4.0, 0.0)));
                if gw > 0.0 { self.gear_row(p, g, o, Rect::from_min_max(pos2(base.max.x - gw, base.min.y), base.max), fr, &targets, k * 0.8); }
                let tb = Rect::from_min_size(pos2(base.left() + 4.0, base.top() + 3.0), vec2(56.0 * k, 16.0 * k));
                let bt = Btn::Pile(o as u8, 0);
                p.rect_filled(tb, 2.0, alpha(BG0, 0.85));
                p.text(tb.center(), Align2::CENTER_CENTER, format!("TRASH {}", pl.trash.len()), bold(9.0 * k.max(0.9)), if self.cur_hover == Some(Hit::Btn(bt)) { GOLD2 } else { DIM });
                fr.hits.push((tb, Hit::Btn(bt), false));
            }
        }
        // ---------------- opponent bar + hand backs
        if !multi {
        self.player_bar(p, opp_bar, g, foe, now, fr, k);
        let n = g.players[foe].hand.len();
        let cw = 46.0 * k; let chh = 64.0 * k;
        let hx = opp_bar.left() + 360.0 * k + (opp_bar.width() - 360.0 * k - 440.0 * k) / 2.0;
        for i in 0..n {
            let off = i as f32 - (n as f32 - 1.0) / 2.0;
            let r = Rect::from_center_size(pos2(hx + off * cw * 0.62, opp_bar.top() + chh * 0.32 + off.abs() * 1.5), vec2(cw, chh));
            if reveal { let c = &g.players[foe].hand[i]; card_face(p, r, c.id, CardLook { angle: off * 0.06, glow: (self.cur_hover == Some(Hit::Peek(c.id))).then_some(GOLD2), ..Default::default() }); fr.hits.push((r, Hit::Peek(c.id), false)); }
            else { card_back(p, r, off * 0.06); }
        }
        // ---------------- bases
        if !multi { zone(p, opp_base.shrink2(vec2(14.0, 4.0)), "Opponent base", OPP, false, now); }
        let mut ou: Vec<&Unit> = g.players[foe].base.iter().collect(); ou.sort_by_key(|u| u.uid);
        draw_units(fr, ou, opp_base.shrink2(vec2(110.0 * k, 0.0)));
        self.gear_row(p, g, foe, Rect::from_min_max(pos2(opp_base.max.x - 110.0 * k, opp_base.min.y), opp_base.max), fr, &targets, k);
        self.piles(p, g, foe, Rect::from_min_max(opp_base.min, pos2(opp_base.min.x + 110.0 * k, opp_base.max.y)), fr, k);
        }
        let base_dest = self.dest_ok(g, Dest::Base);
        zone(p, my_base.shrink2(vec2(14.0, 4.0)), "Your base", ME, base_dest, now);
        fr.hits.push((my_base, Hit::Base, false));
        let mu: Vec<&Unit> = g.players[you].base.iter().collect();
        draw_units(fr, mu, my_base.shrink2(vec2(110.0 * k, 0.0)));
        self.gear_row(p, g, you, Rect::from_min_max(pos2(my_base.max.x - 110.0 * k, my_base.min.y), my_base.max), fr, &targets, k);
        self.piles(p, g, you, Rect::from_min_max(my_base.min, pos2(my_base.min.x + 110.0 * k, my_base.max.y)), fr, k);
        // ---------------- battlefields
        let nb = g.bfs.len() as f32; let gap = 18.0;
        let bw = (bf_area.width() - gap * (nb - 1.0)) / nb;
        for (i, b) in g.bfs.iter().enumerate() {
            let r = Rect::from_min_size(pos2(bf_area.min.x + i as f32 * (bw + gap), bf_area.min.y), vec2(bw, bf_area.height()));
            let sd = g.showdown.as_ref().filter(|s| s.bf == i);
            let dest = self.dest_ok(g, Dest::Bf(i));
            let edge = match b.ctrl { Some(c) if c == you => ME, Some(c) if multi => table_ui::seat_col(g, you, c), Some(_) => OPP, None => alpha(GOLD, 0.45) };
            if let Some(_) = sd { glow(p, r, 3.0, 0.0, WARN, 18.0, 0.65 + 0.35 * (now as f32 * 4.0).sin()); }
            if dest { glow(p, r, 3.0, 0.0, OK, 16.0, 0.8); }
            shadow(p, r, 3.0, 0.0, 1.0);
            p.rect_filled(r, 3.0, Color32::from_rgb(8, 16, 26));
            // the battlefield's artwork as a dimmed backdrop
            if let Some((t, sz)) = crate::art::get_cid(b.id) { tex_rr(p, r, 3.0, 0.0, t, art_uv(sz, r.width() / r.height()), Color32::from_rgba_premultiplied(70, 70, 70, 110)); }
            // terrain stripes
            for s in 0..6 { let y = r.top() + r.height() * (0.15 + s as f32 * 0.14); p.line_segment([pos2(r.left() + 20.0, y), pos2(r.right() - 20.0, y)], Stroke::new(1.0, alpha(Color32::WHITE, 0.025))); }
            p.rect_stroke(r, 3.0, Stroke::new(if b.ctrl.is_some() || dest { 1.6 } else { 1.0 }, if dest { OK } else if b.ctrl.is_some() { edge } else { GOLD_DK }), egui::StrokeKind::Inside);
            p.rect_stroke(r.expand(3.5), 3.0, Stroke::new(1.0, alpha(GOLD_DK, 0.5)), egui::StrokeKind::Inside);
            filigree(p, r, 16.0, alpha(GOLD, 0.75));
            fr.hits.push((r, Hit::Bf(i), false));
            let mid_h = 58.0 * k;
            let mid = Rect::from_center_size(r.center(), vec2(r.width() - 2.0, mid_h));
            p.rect_filled(mid, 0.0, alpha(Color32::BLACK, 0.35));
            p.line_segment([mid.left_top(), mid.right_top()], Stroke::new(1.0, alpha(GOLD, 0.35)));
            p.line_segment([mid.left_bottom(), mid.right_bottom()], Stroke::new(1.0, alpha(GOLD, 0.35)));
            let bd = def(b.id);
            // the battlefield card, landscape, at the left of the band; who controls it on a tab under it
            let ch = mid_h + 10.0 * k; let cw = ch * 1.4;
            let card_r = Rect::from_min_size(pos2(mid.left() + 10.0, mid.center().y - ch / 2.0 - 5.0 * k), vec2(cw, ch));
            card_face(p, card_r, b.id, CardLook { glow: (self.cur_hover == Some(Hit::Bf(i))).then_some(GOLD2), ..Default::default() });
            if let Some(c) = b.ctrl {
                let cr = Rect::from_center_size(pos2(card_r.center().x, card_r.bottom()), vec2(46.0 * k, 17.0 * k));
                let tab = if c == you { "YOU".to_string() } else if multi { g.players[c].name.chars().take(8).collect::<String>().to_uppercase() } else { "OPP".into() };
                let cr = if multi { Rect::from_center_size(cr.center(), vec2((p.layout_no_wrap(tab.clone(), bold(10.5 * k), TXT).size().x + 12.0).max(46.0 * k), cr.height())) } else { cr };
                p.rect_filled(cr, 2.0, if c == you { ME } else { edge });
                p.text(cr.center(), Align2::CENTER_CENTER, tab, bold(10.5 * k), Color32::from_rgb(8, 20, 24));
            }
            let txt_l = card_r.right() + 10.0; let txt_r = mid.right() - 70.0 * k;
            let tc = (txt_l + txt_r) / 2.0;
            text_rot(p, pos2(tc, mid.top() + 18.0 * k), Align2::CENTER_CENTER, &clip_text(p, bd.name, display(20.0 * k), txt_r - txt_l), display(20.0 * k), GOLD2, 0.0);
            // reminder text is left to the inspector; shrink the rest until it fits the band
            let short = strip_reminder(bd.text);
            let room = mid_h - 34.0 * k;
            let mut tg = balanced(p, &short, body(11.5 * k), DIM, txt_r - txt_l);
            for sz in [10.5, 9.5] { if tg.size().y <= room { break; } tg = balanced(p, &short, body(sz * k), DIM, txt_r - txt_l); }
            p.galley(pos2(tc - tg.size().x / 2.0, mid.top() + 32.0 * k), tg, DIM);
            if let Some(f) = &b.facedown {
                let fr_r = Rect::from_center_size(pos2(mid.right() - 34.0 * k, mid.center().y), vec2(36.0, 50.0) * k);
                let mine = f.owner == you;
                let ok = mine && g.play_info(you, &f.card, Some(i)).ok;
                if ok && !replay { glow(p, fr_r, 5.0, 0.0, OK, 10.0, 0.9); }
                if mine || reveal { card_face(p, fr_r, f.card.id, CardLook { glow: Some(HIDE), dim: true, ..Default::default() }); }
                else { card_back(p, fr_r, 0.0); p.text(fr_r.center(), Align2::CENTER_CENTER, "?", figure(18.0 * k), GOLD2); }
                fr.hits.push((fr_r, Hit::Fd(i), false));
            }
            let top_row = Rect::from_min_max(r.min, pos2(r.max.x, mid.min.y));
            let bot_row = Rect::from_min_max(pos2(r.min.x, mid.max.y), r.max);
            draw_units(fr, b.units.iter().filter(|u| if multi { u.ctrl != you } else { u.ctrl == foe }).collect(), top_row);
            // closed to you: two others are fighting there (or your teammate's units are)
            if multi && !g.bf_open(you, i) && g.winner.is_none() {
                let lr = Rect::from_min_size(pos2(r.right() - 84.0, r.top() + 8.0), vec2(76.0, 20.0));
                p.rect_filled(lr, 2.0, alpha(BG0, 0.9)); p.rect_stroke(lr, 2.0, Stroke::new(1.0, alpha(DIM, 0.8)), egui::StrokeKind::Inside);
                p.text(lr.center(), Align2::CENTER_CENTER, "CLOSED", bold(10.0), DIM);
            }
            draw_units(fr, b.units.iter().filter(|u| u.ctrl == you).collect(), bot_row);
            if let Some(s) = sd {
                let lab = format!("{}  ·  {}", if s.combat { "COMBAT" } else { "SHOWDOWN" }, if !g.chain.is_empty() { "CHAIN".to_string() } else if s.focus == you { "YOUR FOCUS".into() } else if multi { format!("{}'S FOCUS", g.players[s.focus].name.to_uppercase()) } else { "OPPONENT'S FOCUS".into() });
                let lr = Rect::from_center_size(pos2(r.center().x, r.top()), vec2(230.0, 26.0));
                button_look(p, lr, &lab, selected(), Color32::from_rgb(43, 32, 0), false, true, 0.0);
            }
            // forecast for selected units
            if !sel_units.is_empty() && dest {
                let us: Vec<&Unit> = sel_units.iter().filter_map(|id| g.unit(*id)).collect();
                let theirs: Vec<&Unit> = b.units.iter().filter(|u| u.ctrl != you).collect();
                let (txt, col) = if !theirs.is_empty() {
                    let f = sim_combat(g, &us, &theirs, i);
                    let (l, c) = if f.att_wins { ("WIN", OK) } else if f.att_surv == 0 && f.def_surv > 0 { ("LOSE", OPP) } else if f.def_dead + f.att_dead > 0 { ("TRADE", WARN) } else { ("BOUNCE", WARN) };
                    (format!("{} vs {} · {l}", f.att_dmg, f.def_dmg), c)
                } else if b.ctrl != Some(you) { (format!("CONQUER{}", if g.team_scored(you, i) { "" } else { " +1" }), OK) } else { ("REINFORCE".into(), WARN) };
                let fr_r = Rect::from_center_size(pos2(r.center().x, r.bottom() - 18.0), vec2(200.0, 28.0));
                p.rect_filled(fr_r, 2.0, alpha(BG0, 0.9)); p.rect_stroke(fr_r, 2.0, Stroke::new(1.0, col), egui::StrokeKind::Inside);
                p.text(fr_r.center(), Align2::CENTER_CENTER, txt, bold(13.0), col);
            }
        }
        // ---------------- my bar + hand
        let my_panel = Rect::from_min_size(pos2(bottom.min.x, bottom.min.y + 10.0), vec2(300.0 * k, bot_h - 20.0));
        self.player_panel(p, my_panel, g, you, now, fr, k);
        let hand_area = Rect::from_min_max(pos2(my_panel.max.x + 10.0, bottom.min.y), bottom.max);
        self.draw_hand(p, hand_area, g, now, fr, k);
        // ---------------- sidebar
        if replay { self.draw_replay_side(p, side, g, now, fr); } else { self.draw_side(ctx, p, side, g, now, fr); }
        // ---------------- overlays: death ghosts, floats, arrow, drag ghost, spotlight, banner, toasts
        for gh in &self.ghosts { let t = ((now - gh.t0) / 0.6) as f32; unit_token(p, gh.rect, gh.id, &UnitStats { might: 0, base: 0, damage: 0, exhausted: false, kws: vec![] }, UnitLook { scale: 1.0 - 0.4 * t, alpha: (1.0 - t).max(0.01), mine: gh.mine, glow: Some(OPP), ..Default::default() }); }
        for f in &self.floats { if let Some(r) = fr.rects.get(&f.uid).or(self.rects.get(&f.uid)) { let t = ((now - f.t0) / 1.1) as f32; let pos = r.center() - vec2(0.0, 30.0 * t + 10.0); text_rot(p, pos + vec2(2.0, 2.0), Align2::CENTER_CENTER, &f.text, figure(30.0 * (1.0 + 0.3 * (1.0 - t))), alpha(Color32::BLACK, (1.0 - t) * 0.8), 0.0); text_rot(p, pos, Align2::CENTER_CENTER, &f.text, figure(30.0 * (1.0 + 0.3 * (1.0 - t))), alpha(f.color, 1.0 - t), 0.0); } }
        if let Some(src) = self.arrow_source(fr) { if let Some(pt) = ctx.pointer_hover_pos() { if !matches!(self.sel, Sel::Card { mode: Mode::Ready, .. }) || self.drag.is_some() { arrow_curve(p, src, pt, if matches!(self.sel, Sel::Units(_)) { ME } else { WARN }, now); } } }
        if let (Some(Hit::Hand(uid)), Some(pt)) = (self.drag, ctx.pointer_hover_pos()) {
            if let Some(c) = g.card_in_hand(you, uid) { if matches!(&self.sel, Sel::Card { mode: Mode::Ready | Mode::Loc, .. }) { card_face(p, Rect::from_center_size(pt, vec2(120.0, 168.0)), c.id, CardLook { glow: Some(OK), alpha: 0.85, ..Default::default() }); } }
        }
        if let Some((id, t0)) = self.spot { let t = ((now - t0) / 1.4) as f32; if t < 1.0 { let a = if t < 0.15 { t / 0.15 } else if t > 0.8 { (1.0 - t) / 0.2 } else { 1.0 }; let sz = vec2(220.0, 308.0) * (0.85 + 0.15 * a); let r = Rect::from_center_size(pos2(board.center().x, board.center().y - 20.0), sz); card_face(p, r, id, CardLook { glow: Some(OPP), alpha: a, ..Default::default() }); text_rot(p, r.center_top() - vec2(0.0, 20.0), Align2::CENTER_CENTER, "OPPONENT PLAYS", bold(15.0), alpha(OPP, a), 0.0); } }
        if let Some((txt, col, t0)) = &self.banner { let t = ((now - t0) / 1.2) as f32; if t < 1.0 { let a = if t < 0.2 { t / 0.2 } else if t > 0.7 { (1.0 - t) / 0.3 } else { 1.0 }; let r = Rect::from_center_size(bf_area.center(), vec2(board.width(), 80.0)); p.rect_filled(r, 0.0, alpha(Color32::BLACK, 0.55 * a)); p.line_segment([r.left_top(), r.right_top()], Stroke::new(2.0, alpha(*col, a))); p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(2.0, alpha(*col, a))); text_rot(p, r.center(), Align2::CENTER_CENTER, txt, display(54.0), alpha(*col, a), 0.0); } }
        // ---------------- modal layers (a replay shows whose choice it is instead)
        if replay {
            let msg = if g.winner.is_some() { None } else if g.phase == Phase::Mulligan { Some(("Mulligan: both players choose cards to set aside".to_string(), GOLD2)) }
                else { g.pending_req().map(|r| (format!("{} choosing: {}", if r.player() == you { "You are".to_string() } else if multi { format!("{} is", g.players[r.player()].name) } else { "Opponent is".into() }, clean(r.prompt())), if r.player() == you { ME } else if multi { table_ui::seat_col(g, you, r.player()) } else { OPP })) };
            if let Some((t, col)) = msg {
                let gw = p.layout_no_wrap(t.clone(), bold(14.0), TXT).size().x.min(bf_area.width() - 40.0);
                let r = Rect::from_center_size(pos2(bf_area.center().x, bf_area.top() + 4.0), vec2(gw + 36.0, 30.0));
                p.rect_filled(r, 2.0, alpha(BG0, 0.94)); p.rect_stroke(r, 2.0, Stroke::new(1.2, col), egui::StrokeKind::Inside);
                text_rot(p, r.center(), Align2::CENTER_CENTER, &clip_text(p, &t, bold(14.0), gw), bold(14.0), col, 0.0);
            }
        }
        else if self.puzzle_locked() {}
        else if g.winner.is_some() { if self.puzzle.is_none() { self.draw_game_over(p, full, g, now, fr); } }
        else if g.phase == Phase::Mulligan && !g.mull[you] { self.draw_mulligan(p, full, g, now, fr); }
        else if let Some(req) = g.pending_req().filter(|r| r.player() == you) { self.draw_prompt(p, full, g, req, now, fr); }
        if self.puzzle.is_some() && !replay { self.draw_puzzle_layer(p, full, pz_strip, g, fr); }
        if let Some(o) = self.overlay { fr.cover(); self.draw_overlay(p, full, g, o, fr); }
    }
    fn arrow_source(&self, fr: &Frame) -> Option<Pos2> {
        match &self.sel {
            Sel::Card { card, mode: Mode::Tg | Mode::Sac | Mode::Loc | Mode::HideBf | Mode::Ready, from_hidden, .. } => fr.hits.iter().find(|h| h.1 == Hit::Hand(card.uid) || from_hidden.map_or(false, |i| h.1 == Hit::Fd(i))).map(|h| h.0.center_top() + vec2(0.0, 30.0)),
            Sel::Ability { entry, .. } => fr.rects.get(&entry.payer).map(|r| r.center()).or_else(|| fr.hits.iter().find(|h| matches!(h.1, Hit::Legend(_))).map(|h| h.0.center())),
            Sel::Units(us) => { let pts: Vec<Pos2> = us.iter().filter_map(|u| fr.rects.get(u)).map(|r| r.center()).collect(); if pts.is_empty() { None } else { Some(pts.iter().fold(Pos2::ZERO, |a, b| a + b.to_vec2()) / pts.len() as f32) } }
            _ => None,
        }
    }
    /// Mute on/off, or a volume step (1-5: 20% to 100%; choosing a step also unmutes).
    fn sound_btn(&mut self, b: Btn) {
        let mut st = self.sound.settings;
        match b { Btn::SoundMute => st.muted = !st.muted, Btn::SoundVol(k) => { st.volume = (k.clamp(1, 5) as f32) / 5.0; st.muted = false; } _ => return }
        self.sound.set(st);
        if !st.muted { self.sound.play(crate::sound::Sfx::Click); }
    }
    /// A speaker (click: mute) with five volume bars to its left when `bars`; `right_top` is its top-right corner.
    fn sound_widget(&self, p: &Painter, right_top: Pos2, bars: bool, fr: &mut Frame) {
        let st = self.sound.settings;
        // (on a phone the same control, with finger-sized targets that don't overlap)
        let ph = self.form.phone();
        let (sw, sh) = if ph { (40.0, 40.0) } else { (30.0, 26.0) };
        let sr = Rect::from_min_size(right_top - vec2(sw, (sh - 26.0) / 2.0), vec2(sw, sh));
        let hov = self.cur_hover == Some(Hit::Btn(Btn::SoundMute));
        let col = if hov { GOLD2 } else if st.muted { DIM } else { TXT };
        // the speaker: a box and a cone
        let c = sr.center() + vec2(-4.0, 0.0);
        p.rect_filled(Rect::from_center_size(c + vec2(-4.0, 0.0), vec2(5.0, 8.0)), 1.0, col);
        p.add(egui::Shape::convex_polygon(vec![c + vec2(-2.0, -4.0), c + vec2(4.0, -8.0), c + vec2(4.0, 8.0), c + vec2(-2.0, 4.0)], col, Stroke::NONE));
        if st.muted {
            for d in [1.0f32, -1.0] { p.line_segment([c + vec2(7.0, -4.0 * d), c + vec2(13.0, 4.0 * d)], Stroke::new(1.6, OPP)); }
        } else {
            for (k, r) in [5.0f32, 9.0].iter().enumerate() { if k == 0 || st.volume > 0.5 {
                let pts: Vec<Pos2> = (0..=8).map(|i| { let a = -0.8 + 1.6 * i as f32 / 8.0; c + vec2(4.0 + r * a.cos(), r * a.sin()) }).collect();
                p.add(egui::Shape::line(pts, Stroke::new(1.4, col)));
            } }
        }
        fr.hits.push((sr, Hit::Btn(Btn::SoundMute), false));
        if bars {
            let lit = if st.muted { 0 } else { (st.volume * 5.0).round() as u8 };
            for k in 1..=5u8 {
                let (h, x, hit) = if ph {
                    let sl = sr.left() - 4.0 - (6 - k) as f32 * 20.0;
                    (6.0 + k as f32 * 4.0, sl + 6.5, Rect::from_min_max(pos2(sl, sr.top()), pos2(sl + 20.0, sr.bottom())))
                } else {
                    let x = sr.left() - 6.0 - (5 - k) as f32 * 8.0 - 5.0;
                    (5.0 + k as f32 * 3.0, x, Rect::from_min_max(pos2(x - 2.0, sr.top()), pos2(x + 7.0, sr.bottom())))
                };
                let bar = Rect::from_min_size(pos2(x, sr.center().y + if ph { 13.0 } else { 9.0 } - h), vec2(if ph { 7.0 } else { 5.0 }, h));
                let hv = self.cur_hover == Some(Hit::Btn(Btn::SoundVol(k)));
                p.rect_filled(bar, 1.0, if k <= lit { if hv { GOLD2 } else { GOLD } } else if hv { alpha(GOLD2, 0.6) } else { alpha(DIM, 0.4) });
                fr.hits.push((hit, Hit::Btn(Btn::SoundVol(k)), false));
            }
        }
    }
    /// Gear as small cards, two to a row; exhausted gear is turned and dimmed like units.
    fn gear_row(&self, p: &Painter, g: &Game, pi: usize, r: Rect, fr: &mut Frame, targets: &[u32], k: f32) {
        let (you, _) = self.seats();
        let n = g.players[pi].gear.len();
        let rows = ((n + 1) / 2).max(1) as f32;
        let ch = ((r.height() - 12.0) / rows - 6.0).min(64.0 * k); let cw = ch / 1.4;
        for (j, x) in g.players[pi].gear.iter().enumerate() {
            let c = pos2(r.center().x + if j % 2 == 0 { -1.0 } else { 1.0 } * (cw / 2.0 + 4.0), r.top() + 8.0 + ch / 2.0 + (j / 2) as f32 * (ch + 6.0));
            let gr = Rect::from_center_size(c, vec2(cw, ch));
            let usable = pi == you && self.screen != Screen::Replay && g.abilities_of(x.uid).iter().any(|e| g.ability_info(you, e).is_ok());
            let hov = self.cur_hover == Some(Hit::Gear(x.uid));
            let glow_c = if targets.contains(&x.uid) { Some(WARN) } else if usable { Some(OK) } else if hov { Some(GOLD2) } else { None };
            card_face(p, gr, x.id, CardLook { glow: glow_c, angle: if x.exhausted { 0.16 } else { 0.0 }, dim: x.exhausted, ribbon: x.temporary.then_some("TEMP"), ..Default::default() });
            fr.hits.push((gr, Hit::Gear(x.uid), false)); fr.rects.insert(x.uid, gr);
        }
    }
    /// Trash and banished cards, side by side: the top card face up with the count on it. Click to look through them.
    fn piles(&self, p: &Painter, g: &Game, pi: usize, r: Rect, fr: &mut Frame, k: f32) {
        let pl = &g.players[pi];
        let ch = (r.height() - 34.0 - 20.0 * k).min(62.0 * k); let cw = ch / 1.4;
        for (j, (cards, lab)) in [(&pl.trash, "Trash"), (&pl.banished, "Banished")].into_iter().enumerate() {
            let b = Btn::Pile(pi as u8, j as u8);
            let hov = self.cur_hover == Some(Hit::Btn(b));
            let c = pos2(r.left() + 14.0 + 6.0 + cw / 2.0 + j as f32 * (cw + 10.0 * k), r.top() + 34.0 + ch / 2.0);
            let cr = Rect::from_center_size(c, vec2(cw, ch));
            match cards.last() {
                Some(top) => card_face(p, cr, top.id, CardLook { glow: hov.then_some(GOLD2), dim: !hov, ..Default::default() }),
                None => { p.rect_stroke(cr, 3.0, Stroke::new(1.0, alpha(if hov { GOLD } else { LINE }, 0.9)), egui::StrokeKind::Inside); }
            }
            if !cards.is_empty() {
                let br = Rect::from_center_size(cr.center(), vec2(24.0, 18.0));
                p.rect_filled(br, 2.0, alpha(BG0, 0.92)); p.rect_stroke(br, 2.0, Stroke::new(1.0, GOLD_DK), egui::StrokeKind::Inside);
                p.text(br.center(), Align2::CENTER_CENTER, cards.len().to_string(), bold(12.0), TXT);
            }
            text_rot(p, pos2(cr.center().x, cr.bottom() + 9.0 * k), Align2::CENTER_CENTER, lab, body(9.5 * k.max(0.9)), if hov { GOLD2 } else { DIM }, 0.0);
            fr.hits.push((cr.expand(3.0), Hit::Btn(b), false));
        }
    }
    fn player_bar(&self, p: &Painter, r: Rect, g: &Game, pi: usize, now: f64, fr: &mut Frame, k: f32) {
        let pl = &g.players[pi];
        let pr = Rect::from_min_size(r.min + vec2(14.0, 8.0), vec2(330.0 * k, r.height() - 16.0));
        panel(p, pr, 14.0, alpha(OPP, 0.6));
        let lh = pr.height() - 8.0;
        let c = pos2(pr.left() + 12.0 + lh / 2.8, pr.center().y);
        self.portrait(p, c, lh, g, pi, fr);
        let tx = c.x + lh / 2.8 + 14.0;
        let who = if self.mp.is_some() { self.foe_name() } else if self.goldfish.is_some() { "Goldfish".into() } else { "Opponent".into() };
        label(p, pos2(tx, pr.top() + 15.0 * k), Align2::LEFT_CENTER, &who, 11.0, OPP);
        if rb_engine::ai::uses_xp(g, pi, false) {
            let w = p.layout_no_wrap(who.to_uppercase(), bold(11.0), TXT).size().x * 1.12 + 14.0;
            let br = xp_badge(p, pos2(tx + w, pr.top() + 15.0 * k), pl.xp, k, false);
            fr.tip(br, xp_tip(pl.xp, false));
        }
        points_track(p, pos2(tx, pr.top() + 38.0 * k), pl.points, g.victory(), now - self.score_pulse.get(pi).copied().unwrap_or(-10.0), k);
        // runes + counts on the right side
        let rr = Rect::from_min_size(pos2(r.max.x - 14.0 - 420.0 * k, pr.min.y), vec2(420.0 * k, pr.height()));
        panel(p, rr, 14.0, LINE);
        let txt = format!("{}/{} runes · {} in hand · deck {}{}", pl.runes.iter().filter(|r| !r.exhausted).count(), pl.runes.len(), pl.hand.len(), pl.deck.len(), if pl.champion.is_some() { " · champion ready" } else { "" });
        let tr = text_rot(p, pos2(rr.right() - 14.0, rr.center().y), Align2::RIGHT_CENTER, &txt, body(13.0 * k), DIM, 0.0);
        runes_row(p, pos2(rr.left() + 16.0, rr.center().y), &pl.runes, k, tr.left() - rr.left() - 30.0);
    }
    fn player_panel(&self, p: &Painter, r: Rect, g: &Game, pi: usize, now: f64, fr: &mut Frame, k: f32) {
        let pl = &g.players[pi];
        panel(p, r, 16.0, alpha(ME, 0.6));
        let lh = 92.0 * k;
        let c = pos2(r.left() + 16.0 + lh / 2.8, r.top() + 10.0 + lh / 2.0);
        self.portrait(p, c, lh, g, pi, fr);
        let tx = c.x + lh / 2.8 + 14.0;
        let me_lab = match g.ally(pi) { Some(a) if g.mode == rb_engine::game::Mode::Duo => format!("You · with {}", g.players[a].name), _ if g.out.get(pi).copied().unwrap_or(false) => "You · out".to_string(), _ => "You".to_string() };
        label(p, pos2(tx, r.top() + 26.0 * k), Align2::LEFT_CENTER, &clip_text(p, &me_lab, bold(11.0), r.right() - tx - 10.0), 11.0, ME);
        text_rot(p, pos2(tx, r.top() + 46.0 * k), Align2::LEFT_CENTER, &clip_text(p, def(pl.legend.id).name, body(12.0 * k), r.right() - tx - 12.0), body(12.0 * k), DIM, 0.0);
        points_track(p, pos2(tx, r.top() + 72.0 * k), pl.points, g.victory(), now - self.score_pulse.get(pi).copied().unwrap_or(-10.0), k);
        if rb_engine::ai::uses_xp(g, pi, true) {
            let br = xp_badge(p, pos2(r.right() - 16.0, r.top() + 26.0 * k), pl.xp, k, true);
            fr.tip(br, xp_tip(pl.xp, true));
        }
        runes_row(p, pos2(r.left() + 18.0, r.top() + 122.0 * k), &pl.runes, k, r.width() - 36.0);
        let txt = format!("{} of {} runes ready  ·  deck {}  ·  trash {}", pl.runes.iter().filter(|r| !r.exhausted).count(), pl.runes.len(), pl.deck.len(), pl.trash.len());
        text_rot(p, pos2(r.left() + 18.0, r.bottom() - 20.0 * k), Align2::LEFT_CENTER, &txt, body(12.5 * k), DIM, 0.0);
    }
    /// The legend as a small card (exhausted: turned and dimmed), centred on `c` and `h` tall.
    fn portrait(&self, p: &Painter, c: Pos2, h: f32, g: &Game, pi: usize, fr: &mut Frame) {
        let (you, _) = self.seats();
        let l = &g.players[pi].legend;
        let usable = pi == you && self.screen != Screen::Replay && g.abilities_of(l.uid).iter().any(|e| g.ability_info(you, e).is_ok());
        let r = Rect::from_center_size(c, vec2(h / 1.4, h));
        let hov = self.cur_hover == Some(Hit::Legend(pi));
        card_face(p, r, l.id, CardLook { glow: if usable { Some(OK) } else if hov { Some(GOLD2) } else { None }, angle: if l.exhausted { 0.16 } else { 0.0 }, dim: l.exhausted, ..Default::default() });
        fr.hits.push((r, Hit::Legend(pi), false));
    }
    fn draw_hand(&self, p: &Painter, area: Rect, g: &Game, now: f64, fr: &mut Frame, k: f32) {
        let (you, _) = self.seats();
        let me = &g.players[you];
        let mut cards: Vec<(Card, Option<&'static str>)> = vec![];
        if let Some(c) = &me.champion { cards.push((c.clone(), Some("CHAMPION"))); }
        for c in &me.hand { cards.push((c.clone(), None)); }
        let ch = (area.height() - 22.0).min(196.0 * k); let cw = ch / 1.4;
        let n = cards.len() as f32;
        let spacing = (cw * 0.82).min((area.width() - cw - 20.0) / (n - 1.0).max(1.0));
        let total = spacing * (n - 1.0).max(0.0) + cw;
        let x0 = area.center().x - total / 2.0;
        let hover = match self.cur_hover { Some(Hit::Hand(u)) => Some(u), _ => None };
        let mut order: Vec<usize> = (0..cards.len()).collect();
        if let Some(h) = hover { if let Some(i) = cards.iter().position(|c| c.0.uid == h) { order.retain(|x| *x != i); order.push(i); } }
        let sel_uid = if let Sel::Card { card, from_hidden: None, .. } = &self.sel { Some(card.uid) } else { None };
        let discard_mode = matches!(&self.sel, Sel::Card { mode: Mode::Discard, .. });
        for i in order {
            let (c, rib) = &cards[i];
            let off = i as f32 - (n - 1.0) / 2.0;
            let base_c = pos2(x0 + cw / 2.0 + i as f32 * spacing, area.bottom() - ch / 2.0 - 16.0 + off.abs().powf(1.5) * 1.6);
            let hov = hover == Some(c.uid);
            let sel = sel_uid == Some(c.uid);
            let lift = if hov || sel { 1.0 } else { 0.0 };
            let ang = if hov || sel { 0.0 } else { off * 0.035 };
            let scale = 1.0 + 0.32 * lift;
            let center = base_c - vec2(0.0, lift * (ch * 0.32 + 10.0));
            let r = Rect::from_center_size(center, vec2(cw, ch) * scale);
            let info = g.play_info(you, c, None);
            let can = info.ok; let hidecan = !can && g.hide_info(you, c).is_ok();
            let pick = discard_mode && matches!(&self.sel, Sel::Card { info, card, .. } if info.discard_opts.contains(&c.uid) && card.uid != c.uid);
            let glow_c = if sel { Some(GOLD2) } else if pick { Some(WARN) } else if can { Some(OK) } else if hidecan { Some(HIDE) } else { None };
            let cost = g.base_cost(you, c.id, false, false).energy;
            if self.drag == Some(Hit::Hand(c.uid)) && matches!(&self.sel, Sel::Card { mode: Mode::Ready | Mode::Loc, .. }) { continue; }
            card_face(p, r, c.id, CardLook { glow: glow_c, angle: ang, cost: Some(cost), cheaper: cost < def(c.id).energy, ribbon: *rib, dim: discard_mode && !pick && !sel, ..Default::default() });
            // hit rect: the unlifted card body for stability, enlarged when hovered
            let hr = if hov || sel { r } else { Rect::from_center_size(base_c, vec2(spacing.min(cw), ch)) };
            fr.hits.push((hr, Hit::Hand(c.uid), false));
            let _ = now;
        }
        if cards.is_empty() { text_rot(p, area.center(), Align2::CENTER_CENTER, "No cards in hand", body(15.0), DIM, 0.0); }
    }

    fn draw_side(&self, ctx: &egui::Context, p: &Painter, side: Rect, g: &Game, now: f64, fr: &mut Frame) {
        let (you, foe) = self.seats();
        let _ = ctx;
        p.rect_filled(side, 0.0, Color32::from_rgb(5, 13, 22));
        p.line_segment([side.left_top(), side.left_bottom()], Stroke::new(1.0, GOLD_DK));
        p.line_segment([side.left_top() + vec2(3.0, 0.0), side.left_bottom() + vec2(3.0, 0.0)], Stroke::new(1.0, alpha(GOLD_DK, 0.4)));
        let pad = 16.0;
        // inspector
        let ins = self.inspect_target(g);
        // (a strip above for the sound button, so it never sits on the card's Might)
        let cr = Rect::from_min_size(side.min + vec2(pad, pad + 22.0), vec2(side.width() - pad * 2.0, (side.height() * 0.5).clamp(260.0, 470.0)));
        let used = match ins {
            Some((id, uid)) => { let lv = uid.and_then(|u| live_of(g, u)); card_reader(p, cr, id, lv.as_ref()) }
            None => { let er = Rect::from_min_size(cr.min, vec2(cr.width(), 120.0)); p.rect_stroke(er, 6.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside); filigree(p, er, 10.0, alpha(GOLD, 0.4)); p.text(er.center(), Align2::CENTER_CENTER, "Hover a card", body(14.0), DIM); 120.0 }
        };
        self.sound_widget(p, pos2(side.right() - 8.0, side.top() + 8.0), false, fr);
        let mut y = cr.top() + used + 12.0;
        // selection details & buttons
        let btn = |fr: &mut Frame, y: &mut f32, label: &str, b: Btn, look: (Color32, Color32), txt: Color32, enabled: bool| {
            let r = Rect::from_min_size(pos2(side.left() + pad, *y), vec2(side.width() - pad * 2.0, 34.0));
            button_look(p, r, label, look, txt, self.cur_hover == Some(Hit::Btn(b)), enabled, 0.0);
            if enabled { fr.hits.push((r, Hit::Btn(b), false)); }
            *y += 40.0;
        };
        let status = |y: &mut f32, s: &str, c: Color32| { let h = text_wrap(p, pos2(side.left() + pad, *y), side.width() - pad * 2.0, s, body(13.5), c, 0.0, side.center()); *y += h + 8.0; };
        match &self.sel {
            Sel::Card { card, info, hide, p: pr, mode, from_hidden, .. } => {
                let msg = if !info.ok { (info.reason.clone(), OPP) } else { (match mode { Mode::Discard => "Pick a card to discard".into(), Mode::Sac => "Pick a unit to kill (extra cost)".into(), Mode::Tg => info.tg.as_ref().map(|t| format!("{} ({}/{})", t.prompt, pr.targets.len(), t.n.min(t.options.len()))).unwrap_or_default(), Mode::Loc => "Pick your base or a battlefield".into(), Mode::HideBf => "Pick a battlefield to hide it at".into(), _ => if from_hidden.is_some() { "Free from hiding".into() } else { info.cost.as_ref().map(|c| format!("Cost: {} Energy{}", c.energy, if c.power > 0 { format!(" + {} {} power", c.power, c.dom.map(|d| d.name()).unwrap_or("")) } else { String::new() })).unwrap_or_default() } }, WARN) };
                status(&mut y, &msg.0, msg.1);
                if info.ok && info.can_accel && from_hidden.is_none() { btn(fr, &mut y, &format!("{}Accelerate", if pr.accelerate { "✓ " } else { "" }), Btn::Accel, if pr.accelerate { selected() } else { slate() }, TXT, true); }
                if info.ok && info.can_discount && !info.must_discount { btn(fr, &mut y, &format!("{}{}", if pr.discount { "✓ " } else { "" }, info.extra_label.clone().unwrap_or_else(|| { let pm = &def(card.id).script.play; if pm.paid_discount > 0 { format!("Discard {} for −{} cost", pm.discard_extra, pm.paid_discount) } else { format!("Discard {} (additional cost)", pm.discard_extra) } })), Btn::Disc, if pr.discount { selected() } else { slate() }, TXT, true); }
                if info.ok && matches!(mode, Mode::Ready | Mode::Loc) { btn(fr, &mut y, if *mode == Mode::Loc { "Play to base" } else if from_hidden.is_some() { "Play from hiding" } else { "Play" }, Btn::Play, accent(), Color32::from_rgb(3, 33, 14), true); }
                if let Ok(_) = hide { if *mode != Mode::HideBf { btn(fr, &mut y, "Hide", Btn::Hide, slate(), HIDE, true); } }
                btn(fr, &mut y, "Cancel", Btn::Cancel, slate(), DIM, true);
            }
            Sel::Units(us) => {
                let tot: i32 = us.iter().filter_map(|u| g.unit(*u)).map(|u| g.might(u)).sum();
                status(&mut y, &format!("{} unit{} · {tot} Might · pick a battlefield", us.len(), if us.len() > 1 { "s" } else { "" }), WARN);
                if us.len() == 1 { for (i, e) in g.abilities_of(us[0]).into_iter().enumerate() { let ok = g.ability_info(you, &e).is_ok(); fr.abil.push(e.clone()); let _ = i; btn(fr, &mut y, &ab_label(&e), Btn::Ab(fr.abil.len() - 1), if ok { accent() } else { slate() }, TXT, ok); } }
                btn(fr, &mut y, "Cancel", Btn::Cancel, slate(), DIM, true);
            }
            Sel::Ability { tg, .. } => { status(&mut y, &tg.prompt, WARN); btn(fr, &mut y, "Cancel", Btn::Cancel, slate(), DIM, true); }
            Sel::Inspect(_, Some(uid)) => {
                let es = g.abilities_of(*uid);
                if g.obj(*uid).map_or(false, |o| o.1 == you) { for e in es { let ok = g.ability_info(you, &e); let lab = ab_label(&e); fr.abil.push(e.clone()); btn(fr, &mut y, &lab, Btn::Ab(fr.abil.len() - 1), if ok.is_ok() { accent() } else { slate() }, TXT, ok.is_ok()); if let Err(m) = ok { status(&mut y, &m, DIM); } } }
            }
            _ => {
                let thinking = if g.players.len() > 2 { let w = g.pending_req().map(|r| r.player()).or(g.priority).unwrap_or(g.active); format!("{} is thinking…", g.players[w].name) } else { format!("{} is thinking…", self.foe_name()) };
                let hint = if g.winner.is_some() { "" } else if g.has_priority(you) && !g.chain.is_empty() { if self.should_stop(g) { "Respond or pass" } else { "Passing…" } } else if g.has_priority(you) && g.showdown.is_some() { if self.should_stop(g) { "Showdown: play or pass" } else { "Passing…" } } else if g.is_open_main(you) { "Your turn" } else if g.priority == Some(foe) { if self.mp.is_some() { thinking.as_str() } else { "Opponent is thinking…" } } else { "" };
                status(&mut y, hint, DIM);
            }
        }
        // chain
        if !g.chain.is_empty() {
            y += 4.0;
            label(p, pos2(side.left() + pad, y + 8.0), Align2::LEFT_CENTER, "Chain", 10.0, GOLD2); y += 22.0;
            for (j, it) in g.chain.iter().enumerate().rev() {
                let top = j + 1 == g.chain.len();
                let tn0 = if it.targets.is_empty() { String::new() } else { format!(" → {}", it.targets.iter().map(|t| g.name_of(*t)).collect::<Vec<_>>().join(", ")) };
                let gh = p.layout(format!("{}{tn0}", it.name), bold(12.5), TXT, side.width() - pad * 2.0 - 20.0).size().y;
                let r = Rect::from_min_size(pos2(side.left() + pad, y), vec2(side.width() - pad * 2.0, 30.0 + gh));
                p.rect_filled(r, 2.0, Color32::from_rgb(14, 22, 30)); p.rect_stroke(r, 2.0, Stroke::new(1.0, if top { GOLD } else { LINE }), egui::StrokeKind::Inside);
                p.rect_filled(Rect::from_min_size(r.min + vec2(1.0, 1.0), vec2(3.0, r.height() - 2.0)), 0.0, if it.pi == you { ME } else { OPP });
                let who = if it.pi == you { "You" } else { "Opponent" };
                p.text(r.left_top() + vec2(10.0, 7.0), Align2::LEFT_TOP, format!("{who}{}", if it.is_trigger() { " · trigger" } else { "" }), body(11.0), if it.pi == you { ME } else { OPP });
                let tn = if it.targets.is_empty() { String::new() } else { format!(" → {}", it.targets.iter().map(|t| g.name_of(*t)).collect::<Vec<_>>().join(", ")) };
                let gal = p.layout(format!("{}{tn}", it.name), bold(12.5), TXT, r.width() - 20.0);
                p.galley(r.left_top() + vec2(10.0, 22.0), gal, TXT);
                fr.hits.push((r, Hit::Chain(j), false));
                y += r.height() + 6.0;
                if y > side.bottom() - 220.0 { break; }
            }
        }
        // main button: orange whenever the next move is yours
        let mb = Rect::from_min_size(pos2(side.left() + pad, side.bottom() - 150.0), vec2(side.width() - pad * 2.0, 64.0));
        // what just happened: newest at the bottom, just above the button, fading with age
        {
            let floor = mb.top() - 14.0;
            let mut fy = floor;
            let w = side.width() - pad * 2.0;
            let items: Vec<&Toast> = self.toasts.iter().rev().collect();
            let mut drawn = 0;
            for t in items {
                let age = (now - t.t0) as f32;
                let a = if age < 0.2 { age / 0.2 } else if age > 7.0 { ((9.0 - age) / 2.0).max(0.0) } else { 1.0 };
                // lines about a card lead with its thumbnail; hover it to see the card
                let th = 40.0; let tw = th * 0.72;
                let tx = if t.card.is_some() { 14.0 + tw + 8.0 } else { 14.0 };
                let gal = p.layout(t.text.clone(), body(13.0), TXT, w - tx - 8.0);
                let h = if t.card.is_some() { gal.size().y.max(th) + 12.0 } else { gal.size().y + 14.0 };
                if fy - h < y + 18.0 { break; }
                fy -= h;
                let r = Rect::from_min_size(pos2(side.left() + pad, fy), vec2(w, h));
                let peek = t.card.map(Hit::Peek);
                let hot = peek.is_some() && self.cur_hover == peek;
                p.rect_filled(r, 2.0, alpha(if hot { Color32::from_rgb(20, 30, 40) } else { Color32::from_rgb(12, 20, 28) }, 0.95 * a));
                p.rect_filled(Rect::from_min_size(r.min, vec2(3.0, h)), 0.0, alpha(t.color, a));
                if let Some(c) = t.card { thumb(p, Rect::from_min_size(r.min + vec2(12.0, (h - th) / 2.0), vec2(tw, th)), c, hot); }
                if let Some(hp) = peek { fr.hits.push((r, hp, false)); }
                p.galley(r.min + vec2(tx, (h - gal.size().y) / 2.0), gal, alpha(TXT, a));
                fy -= 6.0;
                drawn += 1;
            }
            if drawn > 0 { label(p, pos2(side.left() + pad, fy - 10.0), Align2::LEFT_CENTER, "Recent", 10.0, DIM); }
        }
        let (label, look, txtc, enabled, pulse) = if g.winner.is_some() || g.phase == Phase::Mulligan || g.pending.is_some() { ("…".to_string(), slate(), DIM, false, 0.0) }
            else if g.has_priority(you) && (!g.chain.is_empty() || g.showdown.is_some()) { ("PASS".into(), accent(), ON_ACCENT, true, 0.0) }
            else if g.is_open_main(you) { let idle = !self.human_has_options(g) && g.movable_units(you).is_empty(); ("END TURN".into(), accent(), ON_ACCENT, true, if idle { 0.45 + 0.35 * (now as f32 * 2.0).sin() } else { 0.0 }) }
            else { (if g.active == you { "WAIT".into() } else { "OPPONENT'S TURN".into() }, slate(), DIM, false, 0.0) };
        button_look(p, mb, &label, look, txtc, self.cur_hover == Some(Hit::Btn(Btn::Main)), enabled, pulse);
        if enabled { fr.hits.push((mb, Hit::Btn(Btn::Main), false)); }
        fr.tip(mb, "Space / Enter");
        let bw = (side.width() - pad * 2.0 - 16.0) / 3.0;
        let unread = self.mp.as_ref().map_or(0, |m| m.unread);
        let chat = if unread > 0 { format!("Chat ({unread})") } else { "Chat".into() };
        let armed = self.mp.as_ref().map_or(false, |m| m.leave_armed);
        let t_armed = self.table.as_ref().map_or(false, |t| t.concede_armed);
        let out = g.out.get(you).copied().unwrap_or(false) || g.winner.is_some();
        let row: Vec<(&str, Btn)> = if self.table_game() { vec![("Log", Btn::Log), (if out { "Rules" } else if t_armed { "Sure?" } else { "Concede" }, if out { Btn::Help } else { Btn::Concede }), ("Menu", Btn::Menu)] }
            else if self.mp.is_some() { vec![("Log", Btn::Log), (&chat, Btn::Chat), (if armed { "Sure?" } else { "Concede" }, Btn::Concede)] } else { vec![("Log", Btn::Log), ("Rules", Btn::Help), ("Menu", Btn::Menu)] };
        // hosting a table: a friend who's gone can be handed to the AI
        if self.table_game() && self.table.as_ref().and_then(|t| t.net.as_ref()).map_or(false, |n| n.hosting()) {
            let away: Vec<(usize, String)> = self.table.as_ref().map(|t| t.seats.iter().enumerate().filter_map(|(i, x)| match &x.who { table_ui::Who::Friend { name, connected: false, .. } => Some((i, name.clone())), _ => None }).collect()).unwrap_or_default();
            for (j, (i, name)) in away.iter().enumerate() {
                let r = Rect::from_min_size(pos2(side.left() + pad, side.bottom() - 100.0 - j as f32 * 42.0), vec2(side.width() - pad * 2.0, 34.0));
                let b = Btn::TblToAi(*i as u8);
                button_look(p, r, &format!("{name} is away: let the AI play"), red(), Color32::WHITE, self.cur_hover == Some(Hit::Btn(b)), true, 0.0);
                fr.hits.push((r, Hit::Btn(b), false));
            }
        }
        for (j, (lab, b)) in row.iter().enumerate() {
            let r = Rect::from_min_size(pos2(side.left() + pad + j as f32 * (bw + 8.0), side.bottom() - 56.0), vec2(bw, 34.0));
            button_look(p, r, lab, slate(), TXT, self.cur_hover == Some(Hit::Btn(*b)), true, 0.0);
            fr.hits.push((r, Hit::Btn(*b), false));
        }
    }
    /// The hovered (or selected) card and, when it's a unit or gear on the board, its object id.
    fn inspect_target(&self, g: &Game) -> Option<(Cid, Option<u32>)> {
        let reveal = self.screen == Screen::Replay && self.viewer.as_ref().map_or(false, |v| v.reveal);
        if let Some(h) = self.cur_hover {
            if let Some(id) = self.hit_card(g, h, reveal) { return Some((id, match h { Hit::Unit(u) | Hit::Gear(u) => Some(u), _ => None })); }
        }
        match &self.sel { Sel::Card { card, .. } => Some((card.id, None)), Sel::Inspect(id, u) => Some((*id, *u)), Sel::Units(v) if v.len() == 1 => g.unit(v[0]).map(|u| (u.id, Some(u.uid))), _ => None }
    }

    /// One chip per deck source ("✓ Piltover Archive · 96", "✗ riftdecks.com"), details on hover,
    /// and a Copy button for a source test. Returns the y below them.
    fn source_chips(&self, p: &Painter, left: f32, mut y: f32, right: f32, rep: &[crate::webdecks::SourceReport], copy: Option<Btn>, fr: &mut Frame) -> f32 {
        let mut x = left;
        for sr in rep {
            let lab = if sr.ok { format!("✓ {} · {}", sr.name, sr.decks) } else { format!("✗ {}", sr.name) };
            let cw = p.layout_no_wrap(lab.clone(), bold(11.5), TXT).size().x + 18.0;
            if x + cw > right && x > left { x = left; y += 26.0; }
            let cr = Rect::from_min_size(pos2(x, y), vec2(cw, 22.0));
            let c = if sr.ok { OK } else { WARN };
            p.rect_filled(cr, 11.0, alpha(c, 0.12)); p.rect_stroke(cr, 11.0, Stroke::new(1.0, alpha(c, 0.6)), egui::StrokeKind::Inside);
            p.text(cr.center(), Align2::CENTER_CENTER, &lab, bold(11.5), c);
            fr.tip(cr, format!("{}{}", crate::webdecks::source_line(sr), if sr.detail.is_empty() { String::new() } else { format!("\n\n{}", sr.detail.iter().take(4).cloned().collect::<Vec<_>>().join("\n")) }));
            x += cw + 6.0;
        }
        if let Some(b) = copy {
            if x + 64.0 > right { x = left; y += 26.0; }
            let cb = Rect::from_min_size(pos2(x, y), vec2(64.0, 22.0));
            button_look(p, cb, "COPY", slate(), TXT, self.cur_hover == Some(Hit::Btn(b)), true, 0.0);
            fr.hits.push((cb, Hit::Btn(b), false));
            fr.tip(cb, "Copy the test report");
        }
        if rep.is_empty() && copy.is_none() { y } else { y + 28.0 }
    }

    // ------------------------------------------------------------------ modals
    fn modal_frame(&self, p: &Painter, full: Rect, w: f32, h: f32, title: &str, sub: &str, fr: &mut Frame) -> Rect {
        p.rect_filled(full, 0.0, alpha(Color32::BLACK, 0.62));
        fr.hits.push((Rect::NOTHING, Hit::Btn(Btn::Cancel), true)); // marks a modal: only modal hits count
        let r = Rect::from_center_size(full.center(), vec2(w.min(full.width() - 40.0), h.min(full.height() - 40.0)));
        frame(p, r, true);
        text_rot(p, r.left_top() + vec2(28.0, 34.0), Align2::LEFT_CENTER, title, display(22.0), GOLD2, 0.0);
        if !sub.is_empty() { text_wrap(p, r.left_top() + vec2(28.0, 58.0), r.width() - 56.0, sub, body(14.0), DIM, 0.0, r.center()); }
        r
    }
    fn modal_btn(&self, p: &Painter, r: Rect, label: &str, b: Btn, look: (Color32, Color32), enabled: bool, fr: &mut Frame) {
        button_look(p, r, label, look, if look == accent() || look == accent() { Color32::from_rgb(20, 24, 8) } else { TXT }, self.cur_hover == Some(Hit::Btn(b)), enabled, 0.0);
        if enabled { fr.hits.push((r, Hit::Btn(b), true)); }
    }
    fn draw_game_over(&self, p: &Painter, full: Rect, g: &Game, now: f64, fr: &mut Frame) {
        let (you, foe) = self.seats();
        p.rect_filled(full, 0.0, alpha(Color32::BLACK, 0.72));
        fr.hits.push((Rect::NOTHING, Hit::Btn(Btn::Cancel), true));
        let win = g.winner == Some(you);
        // a phone: smaller words, the buttons one under another
        let ph = self.form.phone();
        let c = if ph { pos2(full.center().x, full.center().y - 60.0) } else { full.center() }; let pulse = 0.85 + 0.15 * (now as f32 * 2.0).sin();
        // solid band so board text never shows through the title
        let band = if ph { Rect::from_min_max(pos2(full.left(), c.y - 130.0), pos2(full.right(), c.y + 230.0)) } else { Rect::from_min_max(pos2(full.left(), c.y - 170.0), pos2(full.right(), c.y + 130.0)) };
        p.rect_filled(band, 0.0, alpha(BG0, 0.94));
        for y in [band.top(), band.bottom()] { p.line_segment([pos2(band.left(), y), pos2(band.right(), y)], Stroke::new(1.0, alpha(GOLD_DK, 0.8))); }
        text_rot(p, c - vec2(0.0, 80.0), Align2::CENTER_CENTER, if win { "VICTORY" } else { "DEFEAT" }, display(if ph { 52.0 } else { 110.0 } * pulse.max(0.95)), if win { GOLD2 } else { OPP }, 0.0);
        text_rot(p, c, Align2::CENTER_CENTER, &format!("{} · {}–{} · {} turn{}", g.win_reason, g.players[you].points, g.players[foe].points, g.turn_num, if g.turn_num == 1 { "" } else { "s" }), body(17.0), DIM, 0.0);
        let bw = (full.width() - 40.0).min(300.0);
        let (r1, r2) = if ph { (Rect::from_center_size(c + vec2(0.0, 84.0), vec2(bw, 48.0)), Rect::from_center_size(c + vec2(0.0, 140.0), vec2(bw, 48.0))) }
            else { (Rect::from_center_size(c + vec2(-130.0, 80.0), vec2(230.0, 56.0)), Rect::from_center_size(c + vec2(130.0, 80.0), vec2(230.0, 56.0))) };
        if self.table_game() {
            let w = g.winner.unwrap_or(0);
            let won = g.same_team(w, you);
            let title = if won { if g.mode == rb_engine::game::Mode::Duo { "YOUR TEAM WINS" } else { "VICTORY" } } else { "DEFEAT" };
            // (the title above said VICTORY/DEFEAT already for 1v1; redo it for tables)
            p.rect_filled(Rect::from_min_max(pos2(full.left(), c.y - 150.0), pos2(full.right(), c.y - 15.0)), 0.0, BG0);
            text_rot(p, c - vec2(0.0, 80.0), Align2::CENTER_CENTER, title, display(if ph { 44.0 } else { 96.0 } * pulse.max(0.95)), if won { GOLD2 } else { OPP }, 0.0);
            let who = match g.ally(w) { Some(a) if g.mode == rb_engine::game::Mode::Duo => format!("{} & {}", g.players[w].name, g.players[a].name), _ => g.players[w].name.clone() };
            let mut order: Vec<usize> = (0..g.players.len()).collect(); order.sort_by_key(|&q| -g.players[q].points);
            let line = order.iter().map(|&q| format!("{} {}", if q == you { "You".into() } else { g.players[q].name.clone() }, g.players[q].points)).collect::<Vec<_>>().join(" · ");
            text_rot(p, c - vec2(0.0, 18.0), Align2::CENTER_CENTER, &format!("{who}: {} · {} turn{}", g.win_reason, g.turn_num, if g.turn_num == 1 { "" } else { "s" }), body(17.0), DIM, 0.0);
            text_rot(p, c + vec2(0.0, 18.0), Align2::CENTER_CENTER, &line, bold(16.0), GOLD2, 0.0);
            let guest = self.table.as_ref().and_then(|t| t.net.as_ref()).map_or(false, |n| !n.hosting());
            self.modal_btn(p, r1, if guest { "BACK TO THE TABLE" } else { "TABLE · PLAY AGAIN" }, Btn::TblAgain, accent(), true, fr);
            self.modal_btn(p, r2, "Menu", Btn::ToMenu, slate(), true, fr);
            return;
        }
        let foe_name = self.foe_name();
        if self.mp.is_some() {
            let leave = if self.mp.as_ref().map_or(false, |m| m.leave_armed) { "Leave? Click again" } else { "Leave" };
            match self.mtch.as_ref() {
                Some(m) if m.bo3 && !m.decided() => {
                    text_rot(p, c + vec2(0.0, 30.0), Align2::CENTER_CENTER, &format!("Best of 3 · You {} – {} {foe_name}", m.wins[you], m.wins[foe]), bold(18.0), GOLD2, 0.0);
                    let side = !m.decks[you].side.is_empty();
                    self.modal_btn(p, r1, if side { "SIDEBOARD & NEXT GAME" } else { "NEXT GAME" }, Btn::NextGame, accent(), true, fr);
                }
                Some(m) => {
                    if m.bo3 { let won = m.wins[you] > m.wins[foe]; text_rot(p, c + vec2(0.0, 30.0), Align2::CENTER_CENTER, &format!("{} the match {}–{}", if won { "You win".to_string() } else { format!("{foe_name} wins") }, m.wins[you].max(m.wins[foe]), m.wins[you].min(m.wins[foe])), bold(18.0), if won { GOLD2 } else { OPP }, 0.0); }
                    self.modal_btn(p, r1, "BACK TO LOBBY", Btn::MpLobby, accent(), true, fr);
                }
                None => {}
            }
            self.modal_btn(p, r2, leave, Btn::MpLeave, slate(), true, fr);
            return;
        }
        if let Some(gfi) = &self.goldfish {
            let t = Self::your_turn(g, you);
            let avg = self.speed_of(gfi.lib).and_then(|s| s.avg).map_or(String::new(), |a| format!(" · the speed test averages {a:.1}"));
            if win { text_rot(p, c + vec2(0.0, 30.0), Align2::CENTER_CENTER, &format!("Won on your turn {t} going {}{avg}", if gfi.first { "first" } else { "second" }), bold(18.0), GOLD2, 0.0); }
            let w = 214.0;
            let rs = if ph { [0.0f32, 1.0, 2.0].map(|k| Rect::from_center_size(c + vec2(0.0, 84.0 + k * 56.0), vec2(bw, 48.0))) } else { [-1.0f32, 0.0, 1.0].map(|k| Rect::from_center_size(c + vec2(k * (w + 16.0), 80.0), vec2(w, 56.0))) };
            self.modal_btn(p, rs[0], "AGAIN · GO FIRST", Btn::Goldfish(0), if gfi.first { accent() } else { slate() }, true, fr);
            self.modal_btn(p, rs[1], "AGAIN · GO SECOND", Btn::Goldfish(1), if gfi.first { slate() } else { accent() }, true, fr);
            self.modal_btn(p, rs[2], "Back to the deck", Btn::GoldfishDone, slate(), true, fr);
            return;
        }
        if let Some(m) = self.mtch.as_ref().filter(|m| m.league.is_some()) {
            let opp = m.league.clone().unwrap_or_default();
            let (a, b) = (m.wins[you], m.wins[foe]);
            if !m.decided() {
                text_rot(p, c + vec2(0.0, 30.0), Align2::CENTER_CENTER, &format!("Sealed League · You {a} – {b} {opp}"), bold(18.0), GOLD2, 0.0);
                self.modal_btn(p, r1, "NEXT GAME", Btn::NextGame, accent(), true, fr);
                self.modal_btn(p, r2, "Rebuild First", Btn::MatchQuit, slate(), true, fr);
            } else {
                let won = a > b;
                text_rot(p, c + vec2(0.0, 30.0), Align2::CENTER_CENTER, &format!("{} the match {}–{} · {}", if won { "You win" } else { "You lose" }, a.max(b), a.min(b), if won { "two prize packs" } else { "one prize pack" }), bold(18.0), if won { GOLD2 } else { OPP }, 0.0);
                self.modal_btn(p, r1, "TO THE LEAGUE", Btn::NextGame, accent(), true, fr);
            }
            return;
        }
        match self.mtch.as_ref().filter(|m| m.bo3) {
            Some(m) if !m.decided() => {
                text_rot(p, c + vec2(0.0, 30.0), Align2::CENTER_CENTER, &format!("Best of 3 · You {} – {} AI", m.wins[you], m.wins[foe]), bold(18.0), GOLD2, 0.0);
                let side = !m.decks[you].side.is_empty();
                self.modal_btn(p, r1, if side { "SIDEBOARD & NEXT GAME" } else { "NEXT GAME" }, Btn::NextGame, accent(), true, fr);
                self.modal_btn(p, r2, "Quit Match", Btn::MatchQuit, slate(), true, fr);
            }
            Some(m) => {
                let won = m.wins[you] > m.wins[foe];
                text_rot(p, c + vec2(0.0, 30.0), Align2::CENTER_CENTER, &format!("{} the match {}–{}", if won { "You win" } else { "The AI wins" }, m.wins[you].max(m.wins[foe]), m.wins[you].min(m.wins[foe])), bold(18.0), if won { GOLD2 } else { OPP }, 0.0);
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
    fn overlay_preview(&self, p: &Painter, r: Rect) {
        match self.cur_hover { Some(Hit::Peek(c)) => { card_reader(p, Rect::from_min_size(r.min, vec2(r.width().max(240.0), r.height())), c, None); }
            _ => { let er = Rect::from_min_size(r.min, vec2(r.width(), 110.0)); p.rect_stroke(er, 6.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside); p.text(er.center(), Align2::CENTER_CENTER, "Hover a card", body(14.0), DIM); } }
    }
    /// Look through either player's trash or banished cards, newest first.
    fn draw_pile(&self, p: &Painter, full: Rect, g: &Game, pi: usize, kind: u8, fr: &mut Frame) {
        let (you, foe) = self.seats();
        let whose = |q: usize| if q == you { "Your" } else { "Opponent's" };
        let zone = |q: usize, k: u8| if k == 0 { &g.players[q].trash } else { &g.players[q].banished };
        let r = self.modal_frame(p, full, 1120.0, full.height() - 80.0, &format!("{} {}", whose(pi), if kind == 0 { "trash" } else { "banished cards" }), "Newest first", fr);
        self.modal_btn(p, Rect::from_min_size(pos2(r.right() - 188.0, r.bottom() - 62.0), vec2(160.0, 42.0)), "Close", Btn::CloseOverlay, slate(), true, fr);
        let pw = (r.height() - 200.0).min(420.0) / 1.4;
        // tabs: the four piles
        let tw = ((r.width() - pw - 104.0) - 3.0 * 8.0) / 4.0;
        for (j, (q, k)) in [(you, 0u8), (you, 1), (foe, 0), (foe, 1)].into_iter().enumerate() {
            let b = Btn::Pile(q as u8, k);
            let tr = Rect::from_min_size(pos2(r.left() + 28.0 + j as f32 * (tw + 8.0), r.top() + 84.0), vec2(tw, 34.0));
            let lab = format!("{} {} ({})", if q == you { "Your" } else { "Opp." }, if k == 0 { "trash" } else { "banished" }, zone(q, k).len());
            button_look(p, tr, &lab, if q == pi && k == kind { selected() } else { slate() }, if q == you { mix(ME, TXT, 0.5) } else { mix(OPP, TXT, 0.5) }, self.cur_hover == Some(Hit::Btn(b)), true, 0.0);
            fr.hits.push((tr, Hit::Btn(b), true));
        }
        let grid = Rect::from_min_max(pos2(r.left() + 28.0, r.top() + 134.0), pos2(r.right() - pw - 76.0, r.bottom() - 76.0));
        self.overlay_preview(p, Rect::from_min_size(pos2(r.right() - pw - 28.0, grid.top()), vec2(pw, pw * 1.4)));
        let cards = zone(pi, kind);
        if cards.is_empty() { text_rot(p, grid.center(), Align2::CENTER_CENTER, "Nothing here yet.", body(15.0), DIM, 0.0); return; }
        let gap = 12.0; let cw = 116.0; let ch = cw * 1.4;
        let cols = ((grid.width() + gap) / (cw + gap)).floor().max(1.0) as usize;
        let rows = (cards.len() + cols - 1) / cols;
        let max_off = (rows as f32 * (ch + gap) - gap - grid.height()).max(0.0);
        self.scroll_max.set(max_off);
        let off = self.log_scroll.min(max_off);
        let pc = p.with_clip_rect(grid);
        for (i, c) in cards.iter().rev().enumerate() {
            let cr = Rect::from_min_size(pos2(grid.left() + (i % cols) as f32 * (cw + gap), grid.top() + (i / cols) as f32 * (ch + gap) - off), vec2(cw, ch));
            if cr.bottom() < grid.top() || cr.top() > grid.bottom() { continue; }
            let hov = self.cur_hover == Some(Hit::Peek(c.id));
            card_face(&pc, cr, c.id, CardLook { glow: hov.then_some(GOLD2), ..Default::default() });
            fr.hits.push((cr.intersect(grid), Hit::Peek(c.id), true));
        }
        if max_off > 0.0 { let f = grid.height() / (max_off + grid.height()); let tr = Rect::from_min_size(pos2(grid.right() + 8.0, grid.top() + off / (max_off + grid.height()) * grid.height()), vec2(3.0, grid.height() * f)); p.rect_filled(tr, 1.5, alpha(GOLD_DK, 0.8)); }
    }
    /// Scroll the open overlay: the log runs from the bottom, the piles from the top.
    fn overlay_scroll(&mut self, dy: f32) {
        if dy == 0.0 { return; }
        if matches!(self.overlay, Some(Btn::Pile(..)) | Some(Btn::Help)) { self.log_scroll = (self.log_scroll - dy).clamp(0.0, self.scroll_max.get()); } else { self.log_scroll = (self.log_scroll + dy).max(0.0); }
    }
    fn draw_overlay(&self, p: &Painter, full: Rect, g: &Game, o: Btn, fr: &mut Frame) {
        if o == Btn::Chat { return self.draw_chat(p, full, fr); }
        if o == Btn::PzHand { return self.draw_their_hand(p, full, g, fr); }
        if self.form.phone() { return self.draw_overlay_phone(p, full, g, o, fr); }
        if o == Btn::Log {
            let r = self.modal_frame(p, full, 1040.0, full.height() - 80.0, "Game Log", "", fr);
            self.modal_btn(p, Rect::from_min_size(pos2(r.right() - 188.0, r.bottom() - 62.0), vec2(160.0, 42.0)), "Close", Btn::CloseOverlay, slate(), true, fr);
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
            let th = text_wrap(&pc, clip.left_top() - vec2(0.0, self.log_scroll), clip.width(), txt, body(14.5), TXT, 0.0, r.center());
            self.scroll_max.set((th - clip.height()).max(0.0));
            let fb = Rect::from_min_size(pos2(r.left() + 28.0, r.bottom() - 62.0), vec2(r.width() - 260.0, 42.0));
            self.modal_btn(p, fb, &format!("{}Full control — also stop on your own spells & triggers", if self.full_control { "✓ " } else { "" }), Btn::FullCtl, if self.full_control { selected() } else { slate() }, true, fr);
            self.modal_btn(p, Rect::from_min_size(pos2(r.right() - 188.0, r.bottom() - 62.0), vec2(160.0, 42.0)), "Close", Btn::CloseOverlay, slate(), true, fr);
        }
    }
}

/// How the sim plays: the Rules overlay.
const HELP_TEXT: &str = "• Win: first to 8 points. Conquer a battlefield (+1) by being the only player left there after a showdown or combat; Hold it (+1) at the start of each of your turns. Your 8th point from conquering needs both battlefields scored that turn — otherwise you draw instead.\n\n• Runes: you channel 2 a turn. Costs are paid for you: exhausting a rune gives Energy, recycling it gives Power of its domain (one rune can do both).\n\n• Playing: glowing cards are legal right now. Click a card then its target or location, or drag it there. Units and gear resolve immediately; spells and abilities go on the chain.\n\n• Moving: click ready units (glowing) and then a battlefield, or drag a unit onto one. The battlefield shows a combat forecast.\n\n• Chain & priority: the caster gets priority first, then the opponent. Priority passes for you whenever you have nothing legal to respond with, and on your own spells and on triggered abilities (turn on Full control below to stop for those too).\n\n• Showdowns: moving onto a battlefield you don't control contests it. Once the chain is empty a showdown (or combat, if enemies are there) starts and the mover has Focus; players alternate until everyone passes in a row.\n\n• Combat damage: you always assign your own damage (attacker first). Tank units first; full lethal before the next unit.\n\n• Hidden: hide a Hidden card at a battlefield you control (recycle 1 rune). From your next turn it can be played free as a Reaction — click its card on the battlefield. Its choices are limited to that battlefield.\n\n• Abilities without Action/Reaction (Viktor's legend, Orb of Regret, Vi) only work in your main phase, outside showdowns.";

// ---------------------------------------------------------------- small helpers
/// Strip symbols the bundled fonts don't carry.
pub fn clean(t: &str) -> String { t.replace("⚔ ", "").replace("🏆 ", "").replace('⚔', "").replace('🏆', "") }
pub(super) fn ease_back(t: f32) -> f32 { let c1 = 1.70158; let c3 = c1 + 1.0; 1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2) }
fn zone(p: &Painter, r: Rect, label: &str, col: Color32, dest: bool, now: f64) {
    if crate::draw::game_style() {
        // a lane on the playmat, tinted by whose it is
        if dest { glow(p, r, 12.0, 0.0, OK, 14.0, 0.7 + 0.3 * (now as f32 * 4.0).sin()); }
        grad_rr(p, r, 12.0, 0.0, alpha(mix(col, Color32::from_rgb(12, 22, 38), 0.86), 0.78), alpha(Color32::from_rgb(6, 12, 22), 0.78));
        outline_rr(p, r, 12.0, 0.0, Stroke::new(1.2, if dest { OK } else { alpha(mix(col, GOLD_DK, 0.55), 0.7) }));
        if !label.is_empty() { crate::draw::label(p, r.left_top() + vec2(14.0, 14.0), Align2::LEFT_CENTER, label, 10.0, mix(col, TXT, 0.25)); }
        return;
    }
    if dest { glow(p, r, 2.0, 0.0, OK, 14.0, 0.7 + 0.3 * (now as f32 * 4.0).sin()); }
    p.rect_filled(r, 2.0, alpha(Color32::from_rgb(8, 16, 26), 0.75));
    p.rect_stroke(r, 2.0, Stroke::new(1.0, if dest { OK } else { LINE }), egui::StrokeKind::Inside);
    p.rect_filled(Rect::from_min_size(r.left_top() + vec2(1.0, 12.0), vec2(3.0, 22.0)), 0.0, alpha(col, 0.9));
    crate::draw::label(p, r.left_top() + vec2(14.0, 23.0), Align2::LEFT_CENTER, label, 10.0, mix(col, TXT, 0.25));
}
fn points_track(p: &Painter, at: Pos2, pts: i32, goal: i32, since_score: f64, k: f32) {
    let pulse = if since_score < 1.0 { 1.0 - since_score as f32 } else { 0.0 };
    // 2v2's 11 points fit in the same width as 8
    let step = 21.0 * k * if goal > 9 { 9.0 / goal as f32 } else { 1.0 };
    for i in 0..goal {
        let c = at + vec2(i as f32 * step + 8.0, 0.0);
        let on = i < pts;
        if on && i == pts - 1 && pulse > 0.0 { for j in 0..5 { p.circle_stroke(c, 8.0 * k + j as f32 * 3.0 * pulse, Stroke::new(2.0, alpha(GOLD2, 0.5 * pulse))); } }
        p.add(egui::Shape::convex_polygon(vec![c + vec2(0.0, -8.0) * k, c + vec2(7.0, 0.0) * k, c + vec2(0.0, 8.0) * k, c + vec2(-7.0, 0.0) * k], if on { GOLD } else { Color32::from_rgb(14, 22, 30) }, Stroke::new(1.2, if on { GOLD2 } else { GOLD_DK })));
        if on { p.add(egui::Shape::convex_polygon(vec![c + vec2(0.0, -4.0) * k, c + vec2(3.5, 0.0) * k, c + vec2(0.0, 4.0) * k, c + vec2(-3.5, 0.0) * k], GOLD2, Stroke::NONE)); }
    }
    text_rot(p, at + vec2(goal as f32 * step + 10.0, 0.0), Align2::LEFT_CENTER, &pts.to_string(), figure(24.0 * k), GOLD2, 0.0);
}
/// An ability's button label: whose it is when borrowed (Gardens of Becoming), and its XP cost.
pub(super) fn ab_label(e: &rb_engine::AbEntry) -> String {
    format!("{}{}{}", e.borrowed.map(|b| format!("{b}: ")).unwrap_or_default(), e.ab.label, if e.ab.xp > 0 { format!(" · {} XP", e.ab.xp) } else { String::new() })
}
/// XP's colour: jungle jade (Unleashed).
pub(super) const XP_COL: Color32 = Color32::from_rgb(96, 214, 160);
/// An XP counter: a jade hexagon with the amount and "XP", left-aligned at `at` (right-aligned when
/// `right`), vertically centred. Returns its rect.
pub(super) fn xp_badge(p: &Painter, at: Pos2, xp: i32, k: f32, right: bool) -> Rect {
    let txt = format!("{xp} XP");
    let tw = p.layout_no_wrap(txt.clone(), bold(12.0 * k), TXT).size().x;
    let w = tw + 30.0 * k; let h = 20.0 * k;
    let r = if right { Rect::from_min_size(pos2(at.x - w, at.y - h / 2.0), vec2(w, h)) } else { Rect::from_min_size(pos2(at.x, at.y - h / 2.0), vec2(w, h)) };
    p.rect_filled(r, h / 2.0, alpha(Color32::from_rgb(10, 34, 30), 0.95));
    p.rect_stroke(r, h / 2.0, Stroke::new(1.0, alpha(XP_COL, if xp > 0 { 0.9 } else { 0.45 })), egui::StrokeKind::Inside);
    xp_hex(p, pos2(r.left() + 11.0 * k, r.center().y), 6.5 * k, xp > 0);
    text_rot(p, pos2(r.left() + 21.0 * k, r.center().y), Align2::LEFT_CENTER, &txt, bold(12.0 * k), if xp > 0 { XP_COL } else { DIM }, 0.0);
    r
}
/// The XP mark: a small hexagon, filled when there's XP.
pub(super) fn xp_hex(p: &Painter, c: Pos2, rad: f32, on: bool) {
    let pts: Vec<Pos2> = (0..6).map(|i| { let a = std::f32::consts::PI / 3.0 * i as f32 + std::f32::consts::PI / 6.0; c + vec2(a.cos(), a.sin()) * rad }).collect();
    p.add(egui::Shape::convex_polygon(pts.clone(), if on { alpha(XP_COL, 0.85) } else { Color32::from_rgb(20, 40, 36) }, Stroke::new(1.0, XP_COL)));
    if on { p.add(egui::Shape::convex_polygon((0..6).map(|i| { let a = std::f32::consts::PI / 3.0 * i as f32 + std::f32::consts::PI / 6.0; c + vec2(a.cos(), a.sin()) * rad * 0.45 }).collect(), Color32::from_rgb(220, 255, 236), Stroke::NONE)); }
}
/// What the XP counter's tip says.
pub(super) fn xp_tip(xp: i32, yours: bool) -> String {
    let next = [3, 6, 11, 16].into_iter().find(|&n| n > xp);
    let on: Vec<String> = [3, 6, 11, 16].into_iter().filter(|&n| n <= xp).map(|n| n.to_string()).collect();
    format!("{} {xp} XP. Level effects need that much XP: {}{}. Spending XP can turn them off again.",
        if yours { "You have" } else { "They have" },
        if on.is_empty() { "none on yet".to_string() } else { format!("Level {} on", on.join(", ")) },
        next.map(|n| format!(", Level {n} at {n} XP")).unwrap_or_default())
}
fn runes_row(p: &Painter, at: Pos2, runes: &[Rune], k: f32, max_w: f32) {
    let mut rs: Vec<&Rune> = runes.iter().collect();
    rs.sort_by_key(|r| (r.dom.name(), r.exhausted));
    let step = (21.0 * k).min((max_w - 20.0 * k) / (rs.len().max(1) as f32));
    for (i, r) in rs.iter().enumerate() { rune(p, at + vec2(i as f32 * step + 9.0, 0.0), 10.0 * k, r.dom, r.exhausted); }
}

// ============================================================================ interaction tests
#[cfg(test)]
mod tests {
    const H: usize = 0;
    const A: usize = 1;
    use super::*;

    /// The app's own turn loop (worker-thread AI, prompts, auto-pass) finishes whole games at every level.
    #[test]
    fn app_loop_finishes_games_at_every_level() {
        for (k, lv) in [ai::Level::Easy, ai::Level::Normal, ai::Level::Hard].into_iter().enumerate() {
            let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 11 + k as u64, None);
            let mut app = App::blank();
            app.level = lv;
            let me = ai::Policy::default();
            let mut now = 0.0;
            for _ in 0..200_000 {
                if g.winner.is_some() { break; }
                now += 1.0;
                // "you": answer prompts and act on your priority like a player would
                // a prompt decides whose move it is: one aimed at the other seat isn't ours to answer
            let mine = match g.pending_req() { Some(r) => r.player() == H, None => (g.phase == Phase::Mulligan && !g.mull[H]) || (g.priority == Some(H) && ((g.chain.is_empty() && g.showdown.is_none()) || app.should_stop(&g))) };
                if mine { ai::ai_step_with(&mut g, [&me, &me]); app.last_change = now; continue; }
                app.tick(&mut g, now);
                if app.thinking.is_some() { std::thread::sleep(std::time::Duration::from_millis(1)); }
                // a stuck state: nobody can act
                if g.winner.is_none() && g.pending_req().is_none() && g.priority.is_none() && g.phase != Phase::Mulligan { panic!("{lv:?}: no one has priority: phase {:?} step {:?} turn {} chain {} sd {:?} log {:?}", g.phase, g.step, g.turn_num, g.chain.len(), g.showdown.is_some(), g.log.iter().rev().take(4).map(|l| l.text.clone()).collect::<Vec<_>>()); }
            }
            assert!(g.winner.is_some(), "{lv:?}: game didn't finish (turn {})", g.turn_num);
        }
    }

    /// Drive the app's own game to the end: the AI plays your side, the app's AI the other.
    const RUNES_EXPORT: &str = include_str!("../../engine/tests/data/runes_export.txt");
    fn play_in_app(app: &mut App, stop_at_turn: u32) {
        let me = ai::Policy::default();
        let mut now = 0.0;
        for _ in 0..200_000 {
            let mut g = app.g.take().unwrap();
            if g.winner.is_some() || g.turn_num >= stop_at_turn { app.g = Some(g); break; }
            now += 1.0;
            let mine = g.pending_req().map_or(false, |r| r.player() == H) || (g.phase == Phase::Mulligan && !g.mull[H]) || (g.priority == Some(H) && ((g.chain.is_empty() && g.showdown.is_none()) || app.should_stop(&g)));
            if mine { ai::ai_step_with(&mut g, [&me, &me]); app.last_change = now; } else { app.tick(&mut g, now); }
            if app.thinking.is_some() { std::thread::sleep(std::time::Duration::from_millis(1)); }
            app.g = Some(g);
            app.poll_live(now);
        }
    }
    /// A daily puzzle: solving it counts (first try), Restart puts the position back and counts a
    /// try, giving up fails it, Show Solution plays the line to the win, Back returns to the page.
    /// Endless scores solves and a shown solution ends the run. The puzzle's opponent never plays a
    /// card in an Easy puzzle, and in a Medium one the app's best reply still loses to the line.
    #[test]
    fn puzzles_count_restart_fail_show_and_go_back() {
        use rb_engine::puzzle::{self as pz, Opp};
        use rb_engine::replay::Input;
        let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("rb_puzzles_{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        std::env::set_var("RB_PUZZLES_FILE", &file);
        let b = pz::bundle();
        assert!(!b.puzzles.is_empty(), "puzzles come with the app");
        let ctx = egui::Context::default();
        let size = vec2(1480.0, 920.0);
        let mut app = App::blank();
        let t = puzzle_ui::today();
        let p = b.puzzles.iter().find(|p| p.opp == Opp::Passive && p.turns == 1).expect("an Easy puzzle");
        app.start_puzzle(p, Some(t), None, 0.0);
        assert!(app.screen == Screen::Game && app.puzzle.is_some());
        ui_frame(&mut app, &ctx, size, 0.1, vec![]);
        assert_eq!(app.seat, p.me, "you sit where the winning side sat");
        assert!(app.g.as_ref().unwrap().players[1 - p.me].hand.is_empty(), "an Easy puzzle's opponent has no cards");
        // solve it
        { let g = app.g.as_mut().unwrap(); for i in &p.solution { assert!(pz::apply(g, i), "{}: the solution applies", p.id); } }
        ui_frame(&mut app, &ctx, size, 1.0, vec![]);
        assert_eq!(app.puzzle.as_ref().unwrap().state, puzzle_ui::Run::Solved);
        assert_eq!(app.pz.log.days.get(&t), Some(&puzzle_ui::Day::Solved(1)));
        assert_eq!(app.pz.log.streak(t), 1);
        // again: Restart is the position, a second try
        app.on_btn_for_test(Btn::PzRestart, 2.0);
        { let r = app.puzzle.as_ref().unwrap(); assert_eq!((r.state, r.tries), (puzzle_ui::Run::Playing, 2)); }
        assert!(app.g.as_ref().unwrap().winner.is_none() && app.g.as_ref().unwrap().turn_num == app.puzzle.as_ref().unwrap().start.turn_num);
        // give up: ending the turn fails it, and the day stays solved
        { let g = app.g.as_mut().unwrap(); g.dispatch(p.me, Action::EndTurn).unwrap(); }
        ui_frame(&mut app, &ctx, size, 3.0, vec![]);
        assert_eq!(app.puzzle.as_ref().unwrap().state, puzzle_ui::Run::Failed);
        assert_eq!(app.pz.log.days.get(&t), Some(&puzzle_ui::Day::Solved(1)), "a later miss doesn't undo a solve");
        // Show Solution plays the line to the win
        app.on_btn_for_test(Btn::PzShow, 4.0);
        let mut tt = 5.0;
        for _ in 0..(p.solution.len() + 5) { ui_frame(&mut app, &ctx, size, tt, vec![]); tt += 1.0; }
        assert_eq!(app.puzzle.as_ref().unwrap().state, puzzle_ui::Run::Shown);
        assert_eq!(app.g.as_ref().unwrap().winner, Some(p.me));
        // back to the page: the puzzle and its game are gone
        app.on_btn_for_test(Btn::PzBack, tt);
        ui_frame(&mut app, &ctx, size, tt + 0.1, vec![]);
        assert!(app.screen == Screen::Puzzles && app.puzzle.is_none() && app.g.is_none());
        // a day you saw the solution of first doesn't count
        let q = b.puzzles.iter().find(|q| q.id != p.id && q.turns == 1).unwrap();
        app.start_puzzle(q, Some(t - 1), None, tt);
        app.on_btn_for_test(Btn::PzShow, tt + 1.0);
        assert_eq!(app.pz.log.days.get(&(t - 1)), Some(&puzzle_ui::Day::Revealed));
        assert_eq!(app.pz.log.streak(t), 1, "a shown day breaks the streak behind today");
        // Endless: a solve scores; showing a solution ends the run
        app.on_btn_for_test(Btn::PzBack, tt + 2.0); ui_frame(&mut app, &ctx, size, tt + 2.1, vec![]);
        app.on_puzzle_btn(Btn::PzLevel(0), tt + 3.0);
        app.on_puzzle_btn(Btn::PzEndless, tt + 3.0);
        let e = app.puzzle.as_ref().map(|r| r.p).expect("Endless started");
        assert!(e.level == pz::Level::Easy && app.puzzle.as_ref().unwrap().day.is_none());
        { let g = app.g.as_mut().unwrap(); for i in &e.solution { pz::apply(g, i); } }
        ui_frame(&mut app, &ctx, size, tt + 4.0, vec![]);
        assert_eq!((app.pz.score, app.pz.log.best[0]), (1, 1));
        app.on_btn_for_test(Btn::PzNext, tt + 5.0);
        assert!(app.puzzle.as_ref().map_or(false, |r| r.p.id != e.id || b.puzzles.iter().filter(|p| p.level == pz::Level::Easy).count() == 1));
        app.on_btn_for_test(Btn::PzShow, tt + 6.0);
        assert_eq!(app.pz.score, 0, "a shown solution ends the run");
        assert_eq!(app.pz.log.best[0], 1);
        // the log is saved
        let saved: String = std::fs::read_to_string(&file).unwrap();
        assert!(saved.contains("Solved") && saved.contains("Revealed"));
        // a Medium puzzle: you play the line, the app answers with its best reply; the line still wins
        if let Some(m) = b.puzzles.iter().find(|p| p.opp == Opp::Best) {
            app.start_puzzle(m, None, Some(m.level), 0.0);
            let me = m.me;
            let mut mine: Vec<Input> = m.solution.iter().filter(|i| i.player() == me).cloned().collect();
            mine.reverse();
            let mut now = 1.0;
            for _ in 0..4000 {
                if app.puzzle.as_ref().map_or(true, |r| r.state != puzzle_ui::Run::Playing) { break; }
                let g = app.g.as_mut().unwrap();
                if pz::actor(g) == Some(me) {
                    let ok = mine.last().map_or(false, |i| { let mut c = g.clone(); pz::apply(&mut c, i) });
                    let i = if ok { mine.pop().unwrap() } else {
                        // their reply took another road: find the win from here
                        match pz::forced_win(g, me, app.puzzle.as_ref().unwrap().deadline, Opp::Best, 200_000, 8) { pz::Found::Win(l) => { mine = l.into_iter().filter(|i| i.player() == me).collect(); mine.reverse(); mine.pop().unwrap() } f => panic!("{}: no win after the app's reply: {f:?}", m.id) }
                    };
                    assert!(pz::apply(g, &i));
                    app.last_change = now;
                }
                ui_frame(&mut app, &ctx, size, now, vec![]);
                now += 0.7;
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            assert_eq!(app.puzzle.as_ref().unwrap().state, puzzle_ui::Run::Solved, "{}: solved against the best reply", m.id);
        }
        std::env::remove_var("RB_PUZZLES_FILE");
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn goldfish_plays_from_the_library_and_the_opponent_never_acts() {
        let ctx = egui::Context::default();
        let mut app = App::blank();
        app.on_menu_btn(Btn::Decks, &ctx, 0.0);
        app.deck_sel = 0;
        app.on_menu_btn(Btn::Goldfish(0), &ctx, 0.0);
        assert!(app.screen == Screen::Game && app.goldfish.is_some() && app.mtch.is_none());
        let seed = app.live.as_ref().unwrap().seed;
        assert!(app.live.as_ref().unwrap().label.starts_with("Goldfish · "));
        assert_eq!(app.g.as_ref().unwrap().first, 0);
        play_in_app(&mut app, 999);
        let g = app.g.as_ref().unwrap();
        assert_eq!(g.winner, Some(0), "{}", g.win_reason);
        assert!(g.players[1].base.is_empty() && g.players[1].gear.is_empty() && g.players[1].hand.len() >= 4, "the goldfish played something");
        assert!(App::your_turn(g, 0) >= 3);
        // the replay is kept, but it isn't a result
        let r = saved(seed).expect("goldfish replay saved");
        assert!(crate::stats::Rec::of(&r).is_none());
        // again, going second: the next battlefield pairing
        let k = app.goldfish.as_ref().unwrap().k;
        app.on_btn_for_test(Btn::Goldfish(1), 1.0);
        assert_eq!(app.g.as_ref().unwrap().first, 1);
        assert_eq!(app.goldfish.as_ref().map(|x| (x.k, x.first)), Some((k + 1, false)));
        // back to the deck
        app.on_btn_for_test(Btn::GoldfishDone, 2.0);
        assert!(app.screen == Screen::Decks && app.goldfish.is_none() && app.deck_sel == 0);
        // a real game afterwards isn't a goldfish game
        app.start_match(3.0); app.quick_launch(3.0);
        assert!(app.screen == Screen::Game && app.goldfish.is_none());
    }

    #[test]
    fn goldfish_with_every_library_deck_finishes_and_replays_the_same() {
        let ctx = egui::Context::default();
        let mut app = App::blank();
        app.on_menu_btn(Btn::Decks, &ctx, 0.0);
        let n = app.library.len();
        let mut played = 0;
        for i in 0..n {
            if app.library[i].playable.is_err() { continue; }
            for first in [true, false] {
                app.deck_sel = i;
                app.on_menu_btn(Btn::Goldfish(if first { 0 } else { 1 }), &ctx, i as f64);
                let seed = app.live.as_ref().unwrap().seed;
                play_in_app(&mut app, 999);
                let g = app.g.as_ref().unwrap();
                let name = &app.library[i].name;
                assert_eq!(g.winner, Some(0), "{name}: {}", g.win_reason);
                assert_eq!(g.first, if first { 0 } else { 1 });
                // the goldfish never plays a card by itself or takes an offer; a card of yours can still make
                // it play one (Promising Future plays a unit for each player, "ignoring its cost")
                // (a token your card hands every player, "Goldfish plays a Recruit token", is forced too)
                assert!(g.log.iter().filter(|l| l.text.starts_with("Goldfish plays")).all(|l| l.text.contains("ignoring its cost") || (l.text.starts_with("Goldfish plays a ") && l.text.ends_with(" token"))), "{name}: the goldfish played a card by itself: {:?}", g.log.iter().filter(|l| l.text.starts_with("Goldfish plays")).map(|l| l.text.clone()).collect::<Vec<_>>());
                assert!(!g.log.iter().any(|l| l.text.starts_with("Goldfish") && l.text.contains("Gold token")), "{name}: the goldfish took a Gold token");
                // the replay rebuilds to the same end
                let r = saved(seed).unwrap_or_else(|| panic!("{name}: no replay"));
                let (states, err) = r.states().unwrap();
                assert!(err.is_none(), "{name}: {err:?}");
                assert_eq!(states.last().unwrap().state_hash(), g.state_hash(), "{name}: replay ends elsewhere");
                assert!(crate::stats::Rec::of(&r).is_none());
                // tidy up, so 44 goldfish replays don't crowd out other tests' ones
                if let Some(s) = crate::replays::list().into_iter().find(|s| s.r.seed == seed) { let _ = std::fs::remove_file(&s.path); }
                played += 1;
                app.screen = Screen::Decks; app.goldfish = None;
            }
        }
        assert!(played >= 40, "{played}");
    }

    #[test]
    fn a_pasted_collection_shows_what_decks_miss_and_feeds_theorycraft() {
        let _l = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("rb-coll-app-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        std::env::set_var("RB_COLLECTION_FILE", &file);
        let ctx = egui::Context::default();
        let mut app = App::blank();
        assert!(app.coll.is_none() && app.short_of(0).is_none());
        // theorycraft can't go owned-only without a collection
        app.on_menu_btn(Btn::Theory, &ctx, 0.0);
        app.on_menu_btn(Btn::TOwned(1), &ctx, 0.0);
        assert!(!app.theory.as_ref().unwrap().owned_only);
        // paste: the Jinx starter, one Gust short (if it runs Gust), no runes
        app.screen = Screen::Decks; app.deck_sel = 0;
        let d = app.library[0].deck.clone();
        let mut text = String::from("All My Cards\n");
        let (c0, n0) = d.main[0];
        for (i, n) in rb_engine::collection::needs(&d, true) { let c = rb_engine::catalog::catalog().get(i); if c.is_rune() { continue; } let n = if i == c0 { n - 1 } else { n }; if n > 0 { text += &format!("{n} {}\n", c.full); } }
        app.on_menu_btn(Btn::Coll, &ctx, 0.0);
        { let b = app.coll_box.as_mut().unwrap(); b.text = text.clone(); b.parsed_for = text.clone(); b.result = Some(rb_engine::collection::parse(&text)); }
        assert!(matches!(app.coll_box.as_ref().unwrap().result, Some(Ok(ref p)) if p.unknown_n == 0 && !p.has_runes()));
        app.on_menu_btn(Btn::CollSave, &ctx, 0.0);
        assert!(app.coll_box.is_none() && app.coll.is_some());
        let s = app.short_of(0).unwrap();
        assert_eq!((s.all_n, s.all.len(), s.all[0].card, s.all[0].short()), (1, 1, c0, 1), "only the copy we left out; runes aren't charged");
        assert_eq!(n0 - 1, app.coll.as_ref().unwrap().owned.get(&c0).copied().unwrap_or(0));
        // it's on disk for next time
        assert_eq!(App::blank().coll.map(|c| c.owned), app.coll.as_ref().map(|c| c.owned.clone()));
        // owned-only theorycraft is allowed now
        app.on_menu_btn(Btn::TOwned(1), &ctx, 0.0);
        assert!(app.theory.as_ref().unwrap().owned_only);
        // clearing takes two clicks
        app.on_menu_btn(Btn::Coll, &ctx, 0.0);
        app.on_menu_btn(Btn::CollClear, &ctx, 0.0);
        assert!(app.coll.is_some());
        app.on_menu_btn(Btn::CollClear, &ctx, 0.0);
        assert!(app.coll.is_none() && !file.exists());
        std::env::remove_var("RB_COLLECTION_FILE");
    }

    #[test]
    fn top_decks_are_a_library_group_and_a_re_pull_is_approved_then_reverted() {
        let _l = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("rb-top-upd-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        std::env::set_var("RB_TOP_UPDATE_FILE", &file);
        let ctx = egui::Context::default();
        let mut app = App::blank();
        assert!(app.top_updated.is_none() && !rb_engine::top::is_updated());
        // one built-in deck per legend, all legal and named apart
        let tops: Vec<usize> = (0..app.library.len()).filter(|&i| app.library[i].top.is_some()).collect();
        assert_eq!(tops.len(), rb_engine::top::all_legends().len());
        assert!(tops.iter().all(|&i| app.library[i].builtin && app.library[i].meta.is_none() && app.library[i].errors() == 0));
        let mut names: Vec<&str> = tops.iter().map(|&i| app.library[i].name.as_str()).collect(); names.sort(); names.dedup();
        assert_eq!(names.len(), tops.len());
        // the AI plays the top Azir list
        let azir = |app: &App| app.library.iter().position(|d| d.top.map_or(false, |k| rb_engine::top::entries()[k].legend.starts_with("Azir"))).unwrap();
        let before = app.library[azir(&app)].deck.to_code().unwrap();
        app.slots[1] = azir(&app);
        app.screen = Screen::Decks;
        app.on_menu_btn(Btn::TopUpd, &ctx, 0.0);
        assert!(app.screen == Screen::TopUpdate && app.top_view.is_some());
        // the sites aren't reachable here: preview a made-up re-pull
        app.top_view = Some(top_ui::sample());
        let v = app.top_view.as_ref().unwrap();
        assert_eq!(v.picks.len(), tops.len());
        assert!(v.changed() >= 2, "Jinx gets a best-of, Azir a new list");
        assert!(!rb_engine::top::is_updated(), "nothing changes until approved");
        app.on_top_btn(Btn::TopApprove, 1.0);
        assert!(rb_engine::top::is_updated() && app.top_updated.is_some() && file.exists());
        assert_eq!(app.screen, Screen::Decks);
        assert_eq!(app.slots[1], azir(&app), "the AI keeps the Azir top deck");
        assert_ne!(app.library[app.slots[1]].deck.to_code().unwrap(), before, "with its new list");
        let jinx = rb_engine::top::entries().iter().find(|e| e.legend.starts_with("Jinx")).unwrap();
        assert!(jinx.best_of() && jinx.event == "RQ Demo City");
        // next start: loaded before the library
        rb_engine::top::uninstall();
        let again = App::blank();
        assert!(rb_engine::top::is_updated() && again.top_updated.is_some());
        // back to the bundled pull
        app.on_top_btn(Btn::TopRevert, 2.0);
        assert!(!rb_engine::top::is_updated() && !file.exists() && app.top_updated.is_none());
        assert_eq!(app.library[azir(&app)].deck.to_code().unwrap(), before);
        // a broken saved re-pull: the bundled decks, a warning, the file set aside
        std::fs::write(&file, "{ nope").unwrap();
        let bad = file.with_extension("bad.json");
        let _ = std::fs::remove_file(&bad);
        let c = App::blank();
        assert!(!rb_engine::top::is_updated() && c.top_updated.is_none() && !file.exists() && bad.exists());
        assert!(c.toasts.iter().any(|t| t.text.contains("top decks")));
        let _ = std::fs::remove_file(&bad);
        std::env::remove_var("RB_TOP_UPDATE_FILE");
    }

    #[test]
    fn a_meta_update_is_previewed_then_approved_and_reverted() {
        let _l = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("rb-meta-upd-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        std::env::set_var("RB_META_UPDATE_FILE", &file);
        let ctx = egui::Context::default();
        let mut app = App::blank();
        assert!(app.meta_updated.is_none() && !rb_engine::meta::is_updated());
        // you play Viktor, the AI the bundled #3
        let mine = app.library[1].name.clone();
        let theirs = app.library.iter().position(|d| d.meta == Some(2)).unwrap();
        app.slots = [1, theirs];
        app.on_menu_btn(Btn::MetaUpd, &ctx, 0.0);
        assert!(app.screen == Screen::MetaUpdate && app.meta_view.is_some());
        // riftdecks isn't reachable here: preview the made-up lists
        app.meta_view = Some(meta_ui::MetaView { pinned: true, ..meta_ui::MetaView::build(&meta_ui::sample_lists(), 1) });
        let picks: Vec<String> = app.meta_view.as_ref().unwrap().picks.iter().map(|p| p.entry.legend.clone()).collect();
        assert_eq!(picks.len(), 20);
        // nothing changes until approved
        assert!(!rb_engine::meta::is_updated());
        app.meta.cycle.round = 3;
        app.on_meta_btn(Btn::MetaApprove, 1.0);
        assert!(rb_engine::meta::is_updated() && app.meta_updated.is_some() && file.exists());
        assert_eq!(app.screen, Screen::Decks);
        let metas: Vec<String> = app.meta_decks().iter().map(|&i| rb_engine::meta::entries()[app.library[i].meta.unwrap()].legend.clone()).collect();
        assert_eq!(metas, picks, "the library's meta decks follow the update, in rank order");
        assert_eq!(app.library[app.slots[0]].name, mine);
        assert_eq!(rb_engine::meta::entries()[app.library[app.slots[1]].meta.unwrap()].legend, rb_engine::meta::bundled()[2].legend, "the AI keeps its legend at its new rank");
        assert_eq!(app.meta.cycle.round, 0, "a new meta starts a new cycle");
        // next start: it's loaded before the library
        rb_engine::meta::uninstall();
        let again = App::blank();
        assert!(rb_engine::meta::is_updated() && again.meta_updated.is_some());
        // back to the bundled meta
        app.on_menu_btn(Btn::MetaUpd, &ctx, 2.0);
        app.on_meta_btn(Btn::MetaRevert, 2.0);
        assert!(!rb_engine::meta::is_updated() && !file.exists() && app.meta_updated.is_none());
        assert_eq!(rb_engine::meta::entries()[app.library[app.meta_decks()[0]].meta.unwrap()].rank, 1);
        // a saved update that's broken: the bundled meta, a warning, and the file set aside (once)
        std::fs::write(&file, "{ not json").unwrap();
        let bad = file.with_extension("bad.json");
        let _ = std::fs::remove_file(&bad);
        let c = App::blank();
        assert!(!rb_engine::meta::is_updated() && c.meta_updated.is_none());
        assert!(c.toasts.iter().any(|t| t.text.contains("bundled meta is in use")), "warned");
        assert!(!file.exists() && bad.exists());
        assert!(!App::blank().toasts.iter().any(|t| t.text.contains("meta update")), "not again next start");
        let _ = std::fs::remove_file(&bad);
        std::env::remove_var("RB_META_UPDATE_FILE");
    }

    #[test]
    fn a_smaller_meta_keeps_your_decks_and_picks() {
        let _l = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
        let (df, mf) = (std::env::temp_dir().join(format!("rb-small-meta-decks-{}.json", std::process::id())), std::env::temp_dir().join(format!("rb-small-meta-{}.json", std::process::id())));
        let _ = std::fs::remove_file(&df); let _ = std::fs::remove_file(&mf);
        std::env::set_var("RB_DECKS_FILE", &df); std::env::set_var("RB_META_UPDATE_FILE", &mf);
        let mut app = App::blank();
        app.library.push(LibDeck::new("Mine".into(), rb_engine::decks::Deck::from_list(&DeckId::Jinx.list()), false));
        library::save(&app.library).unwrap();
        let mut app = App::blank();
        let mine = app.library.iter().position(|d| d.name == "Mine").unwrap();
        let kaisa = app.library.iter().position(|d| d.meta.map_or(false, |k| rb_engine::meta::entries()[k].legend == "Kai'Sa")).unwrap();
        app.slots = [mine, kaisa]; app.deck_sel = mine;
        // too few legends: refused
        let few: Vec<_> = meta_ui::sample_lists().into_iter().filter(|w| ["Azir", "Vex", "Kai'Sa"].iter().any(|l| w.title.starts_with(l))).collect();
        app.screen = Screen::MetaUpdate; app.meta_view = Some(meta_ui::MetaView { pinned: true, ..meta_ui::MetaView::build(&few, 1) });
        app.on_meta_btn(Btn::MetaApprove, 0.0);
        assert!(!rb_engine::meta::is_updated() && !mf.exists(), "3 legends isn't a meta");
        // ten legends (ranks 1-10 of the bundled meta, Kai'Sa among them)
        let ten: Vec<String> = rb_engine::meta::bundled().iter().take(10).map(|e| e.legend.clone()).collect();
        let lists: Vec<_> = meta_ui::sample_lists().into_iter().filter(|w| ten.iter().any(|l| w.title.starts_with(&format!("{l} · ")))).collect();
        app.meta_view = Some(meta_ui::MetaView { pinned: true, ..meta_ui::MetaView::build(&lists, 1) });
        assert_eq!(app.meta_view.as_ref().unwrap().picks.len(), 10);
        app.on_meta_btn(Btn::MetaApprove, 1.0);
        assert!(rb_engine::meta::is_updated());
        assert_eq!(app.meta_decks().len(), 10);
        assert_eq!(app.library[app.slots[0]].name, "Mine");
        assert_eq!(app.library[app.deck_sel].name, "Mine");
        assert_eq!(rb_engine::meta::entries()[app.library[app.slots[1]].meta.unwrap()].legend, "Kai'Sa");
        ui_ok(&app).unwrap();
        // and back
        app.on_meta_btn(Btn::MetaUpd, 2.0);
        app.on_meta_btn(Btn::MetaRevert, 2.0);
        assert_eq!(app.meta_decks().len(), 20);
        assert_eq!(app.library[app.slots[0]].name, "Mine");
        assert_eq!(rb_engine::meta::entries()[app.library[app.slots[1]].meta.unwrap()].legend, "Kai'Sa");
        ui_ok(&app).unwrap();
        rb_engine::meta::uninstall();
        std::env::remove_var("RB_DECKS_FILE"); std::env::remove_var("RB_META_UPDATE_FILE");
        let _ = std::fs::remove_file(&df); let _ = std::fs::remove_file(&mf);
    }

    #[test]
    fn scrolling_past_the_end_doesnt_store_up_dead_scroll() {
        let ctx = egui::Context::default();
        let mut app = App::blank();
        let size = vec2(1120.0, 740.0);
        let wheel = |at: Pos2, dy: f32| vec![egui::Event::PointerMoved(at), egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, dy), modifiers: Default::default(), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel }];
        // the deck library's list (22 decks don't fit at this size)
        app.screen = Screen::Decks;
        let mut t = 0.0;
        for _ in 0..3 { t += 0.1; ui_frame(&mut app, &ctx, size, t, vec![]); }
        let list = app.scroll_rects.unwrap().0.center();
        for _ in 0..40 { t += 0.1; ui_frame(&mut app, &ctx, size, t, wheel(list, -4000.0)); }
        for _ in 0..10 { t += 0.1; ui_frame(&mut app, &ctx, size, t, vec![]); }
        let max = app.lib_scroll_max.0;
        assert!(max > 0.0 && max < 1e6, "{max}");
        assert!(app.lib_scroll <= max + 0.5, "{} past {}", app.lib_scroll, max);
        // one notch back up moves it off the end straight away
        for _ in 0..6 { t += 0.1; ui_frame(&mut app, &ctx, size, t, wheel(list, 120.0)); }
        for _ in 0..10 { t += 0.1; ui_frame(&mut app, &ctx, size, t, vec![]); }
        assert!(app.lib_scroll < max - 1.0, "still stuck at the end: {} / {}", app.lib_scroll, max);
        // the meta update preview too
        app.screen = Screen::MetaUpdate; app.meta_view = Some(meta_ui::MetaView { pinned: true, ..meta_ui::MetaView::build(&meta_ui::sample_lists(), 1) });
        for _ in 0..3 { t += 0.1; ui_frame(&mut app, &ctx, size, t, vec![]); }
        let mid = pos2(300.0, 400.0);
        for _ in 0..40 { t += 0.1; ui_frame(&mut app, &ctx, size, t, wheel(mid, -4000.0)); }
        for _ in 0..10 { t += 0.1; ui_frame(&mut app, &ctx, size, t, vec![]); }
        let s = app.meta_view.as_ref().unwrap().scroll;
        assert!(s > 0.0 && s < 2000.0, "meta preview scroll {s}");
    }

    /// `cargo test --release -p riftbound -- --ignored frame_time --nocapture`: ms per frame on busy screens.
    #[test] #[ignore]
    fn frame_time() {
        let ctx = egui::Context::default();
        let mut app = App::blank();
        let time = |app: &mut App, what: &str| {
            for k in 0..5 { ui_frame(app, &ctx, vec2(1480.0, 920.0), k as f64, vec![]); }
            let t = std::time::Instant::now();
            for k in 0..60 { ui_frame(app, &ctx, vec2(1480.0, 920.0), 10.0 + k as f64 * 0.016, vec![]); }
            eprintln!("{what}: {:.2} ms a frame", t.elapsed().as_secs_f64() * 1000.0 / 60.0);
        };
        app.screen = Screen::Decks; app.deck_sel = 5;
        time(&mut app, "deck library");
        app.coll = Some(collection_ui::Coll { runes: false, owned: rb_engine::collection::parse(RUNES_EXPORT).unwrap().owned, when: 1 });
        time(&mut app, "deck library with a collection");
        app.open_collection(); app.coll_box.as_mut().unwrap().text = RUNES_EXPORT.into();
        time(&mut app, "collection box with an export pasted");
        app.coll_box = None; app.open_stats();
        time(&mut app, "stats");
        app.screen = Screen::MetaUpdate; app.meta_view = Some(meta_ui::MetaView { pinned: true, ..meta_ui::MetaView::build(&meta_ui::sample_lists(), 1) });
        time(&mut app, "meta update");
        app.on_menu_btn(Btn::Theory, &ctx, 0.0); app.theory.as_mut().unwrap().owned_only = true;
        time(&mut app, "theorycraft, owned only");
    }

    #[test]
    fn a_speed_test_from_the_library_is_kept_by_deck() {
        let _l = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("rb-speed-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        std::env::set_var("RB_SPEED_FILE", &file);
        let ctx = egui::Context::default();
        let mut app = App::blank();
        app.screen = Screen::Decks; app.deck_sel = 0;
        app.on_menu_btn(Btn::SpeedTest, &ctx, 0.0);
        assert!(app.speed_job.is_some());
        app.on_menu_btn(Btn::SpeedTest, &ctx, 0.0); // one at a time
        for _ in 0..3000 { if app.speed_job.is_none() { break; } std::thread::sleep(std::time::Duration::from_millis(20)); app.poll_speed(&ctx, 1.0); }
        assert!(app.speed_job.is_none(), "the speed test finished");
        let s = app.speed_of(0).expect("a result for the deck").clone();
        assert_eq!(s.games as usize, goldfish_ui::SPEED_GAMES);
        assert!(s.avg.map_or(false, |a| (3.0..12.0).contains(&a)), "{:?}", s.avg);
        assert!(app.speed_of(1).is_none());
        // it's on disk for next time
        let again = App::blank();
        assert_eq!(again.speed_of(0), Some(&s));
        // stopping early: too few games to keep, and nothing changes
        app.speed.clear();
        app.on_menu_btn(Btn::SpeedTest, &ctx, 0.0);
        app.on_menu_btn(Btn::SpeedStop, &ctx, 0.0);
        for _ in 0..3000 { if app.speed_job.is_none() { break; } std::thread::sleep(std::time::Duration::from_millis(5)); app.poll_speed(&ctx, 1.0); }
        assert!(app.speed_job.is_none() && app.speed_of(0).is_none());
        std::env::remove_var("RB_SPEED_FILE");
        let _ = std::fs::remove_file(&file);
    }

    fn saved(seed: u64) -> Option<rb_engine::replay::Replay> { crate::replays::list().into_iter().map(|s| s.r).find(|r| r.seed == seed) }

    /// iPhone: leaving the app mid-game saves the game so far, and the game still records to the end,
    /// so its result reaches the replay and Stats (a save used to end the recording there).
    #[test]
    fn a_snapshot_when_the_app_leaves_keeps_the_game_recording() {
        let mut app = App::blank();
        app.meta.on = false; app.level = ai::Level::Easy;
        app.start(0.0);
        let seed = app.live.as_ref().unwrap().seed;
        play_in_app(&mut app, 5);
        app.snapshot_live(app.g.as_ref().unwrap());
        let mid = saved(seed).expect("the game so far is saved");
        assert!(mid.winner.is_none() && !mid.inputs.is_empty());
        assert!(crate::stats::Rec::of(&mid).is_none(), "an unfinished game isn't a result");
        assert!(app.live.is_some(), "still recording");
        play_in_app(&mut app, 999);
        let g = app.g.as_ref().unwrap();
        assert!(g.winner.is_some());
        let end = saved(seed).expect("the finished game replaces it");
        assert_eq!(end.winner, g.winner);
        assert!(end.inputs.len() > mid.inputs.len());
        assert!(crate::stats::load().iter().any(|r| r.seed == seed), "the result is in Stats");
    }

    #[test]
    fn every_game_is_recorded_and_replays_the_same() {
        let mut app = App::blank();
        app.meta.on = false; app.level = ai::Level::Hard;
        app.start(0.0);
        let seed = app.live.as_ref().expect("recording").seed;
        assert!(app.g.as_ref().unwrap().rec.on());
        play_in_app(&mut app, 999);
        let g = app.g.as_ref().unwrap();
        assert!(g.winner.is_some());
        assert!(app.live.is_none(), "saved once the game ended");
        let r = saved(seed).expect("the replay is on disk");
        assert_eq!(r.winner, g.winner);
        assert!(r.label.starts_with("Hard · Single game"), "{}", r.label);
        let v = replay_ui::Viewer::open(r).unwrap();
        assert!(v.err.is_none());
        let end = v.states.last().unwrap();
        assert!(end.log.iter().map(|l| &l.text).eq(g.log.iter().map(|l| &l.text)), "the rebuilt game ends exactly like the real one");
        assert_eq!(v.game().turn_num, 0, "opens at the start");
        // stops are in order, start at the start and end at the end
        assert!(v.stops.windows(2).all(|w| w[0] < w[1]) && v.stops[0] == 0 && *v.stops.last().unwrap() == v.states.len() - 1);
        // turns: each starts where the turn number changes; alternating players
        assert!(v.turns.len() >= 2 && v.turns.windows(2).all(|w| w[0].2 < w[1].2));
        for t in &v.turns { let s = &v.states[v.stops[t.2]]; assert_eq!(s.active, t.1); assert_eq!(s.players[t.1].turns, t.0); }
    }

    #[test]
    fn replay_navigation_and_list_actions() {
        let mut app = App::blank();
        app.meta.on = false; app.level = ai::Level::Easy;
        app.start(0.0);
        let seed = app.live.as_ref().unwrap().seed;
        // leave mid-game: still saved, unfinished
        play_in_app(&mut app, 6);
        assert!(app.g.as_ref().unwrap().winner.is_none());
        app.screen = Screen::Menu;
        app.poll_live(1.0);
        let r = saved(seed).expect("an abandoned game is saved too");
        assert_eq!(r.winner, None);
        let live_log: Vec<String> = app.g.as_ref().unwrap().log.iter().map(|l| l.text.clone()).collect();
        let mut v = replay_ui::Viewer::open(r).unwrap();
        assert!(v.states.last().unwrap().log.iter().map(|l| &l.text).eq(live_log.iter()));
        // stepping stays in bounds
        v.step(-5); assert_eq!(v.at, 0);
        v.step(10_000); assert_eq!(v.at, v.last());
        // back a turn from the middle of one lands on its start; again goes to the turn before
        let t = (1..v.turns.len() - 1).rev().find(|&t| v.turns[t].2 + 1 < v.turns[t + 1].2).expect("a turn with more than one move");
        v.at = v.turns[t].2 + 1;
        v.turn(-1); assert_eq!(v.at, v.turns[t].2);
        v.turn(-1); assert_eq!(v.at, v.turns[t - 1].2);
        v.turn(1); assert_eq!(v.at, v.turns[t].2);
        v.at = 0; v.turn(1); assert_eq!(v.at, v.turns[0].2);
        // every move reads as a sentence
        for k in 1..=v.last() { v.at = k; let (_, d) = v.describe().unwrap(); assert!(!d.is_empty() && !d.contains("?"), "move {k}: {d}"); }
        // the list: star, then delete with two clicks
        let ctx = egui::Context::default();
        app.on_menu_btn(Btn::Replays, &ctx, 0.0);
        assert!(app.screen == Screen::Replays);
        let i = app.rlist.as_ref().unwrap().items.iter().position(|s| s.r.seed == seed).unwrap();
        app.on_replay_btn(Btn::RStar(i), 0.0);
        assert!(saved(seed).unwrap().starred && app.rlist.as_ref().unwrap().items[i].r.starred);
        app.on_replay_btn(Btn::RWatch(i), 0.0);
        assert!(app.screen == Screen::Replay && app.viewer.is_some());
        app.on_replay_btn(Btn::RStep(1), 0.0); app.on_replay_btn(Btn::RTurn(1), 0.0); app.on_replay_btn(Btn::RReveal, 0.0);
        assert!(app.viewer.as_ref().unwrap().reveal && app.viewer.as_ref().unwrap().at > 1);
        app.on_replay_btn(Btn::RBack, 0.0);
        assert!(app.screen == Screen::Replays && app.viewer.is_none());
        let i = app.rlist.as_ref().unwrap().items.iter().position(|s| s.r.seed == seed).unwrap();
        app.on_replay_btn(Btn::RDel(i), 0.0);
        assert!(saved(seed).is_some(), "the first click only asks");
        app.on_replay_btn(Btn::RDel(i), 0.0);
        assert!(saved(seed).is_none(), "the second deletes");
    }

    #[test]
    fn log_lines_find_their_card() {
        let mut app = App::blank();
        let g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 3, None);
        app.set_names(&g);
        let name = |t: &str| app.card_in(t).map(|c| def(c).name);
        assert_eq!(name("Jinx, Loose Cannon dies"), Some("Jinx, Loose Cannon"));
        let bf = def(g.bfs[0].id).name;
        assert_eq!(name(&format!("Opponent conquers {bf}")), Some(bf));
        assert_eq!(name("— You: turn 3 —"), None);
        // whole names only, and the earliest one in the line
        assert_eq!(name("Goldenrod blooms"), None);
        assert_eq!(name("Opponent plays Gold → Jinx, Loose Cannon"), Some("Gold"));
    }

    /// Tests that point RB_DECKS_FILE somewhere take this, so they don't swap files under each other.
    static DECKS_FILE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn theorycraft_builds_tests_saves_and_plays() {
        let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("rb_decks_theory_{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        std::env::set_var("RB_DECKS_FILE", &file);
        let ctx = egui::Context::default();
        let mut app = App::blank();
        let n0 = app.library.len();
        app.on_menu_btn(Btn::Theory, &ctx, 0.0);
        assert!(app.screen == Screen::Theory);
        // the app always tests on Hard; this test plays Normal so it finishes in seconds
        assert_eq!(theory_ui::LEVEL, ai::Level::Hard);
        { let t = app.theory.as_mut().unwrap(); assert_eq!(t.level, ai::Level::Normal); t.level = theory_ui::LEVEL; assert_eq!(t.settings().level, ai::Level::Hard); t.level = ai::Level::Normal; }
        assert_eq!((theory_ui::short_time(42.0), theory_ui::short_time(300.0), theory_ui::short_time(3900.0)), ("42 s".to_string(), "5 min".to_string(), "1 h 5 min".to_string()));
        let cat = rb_engine::catalog::catalog();
        let jinx = cat.by_name("Jinx, Loose Cannon").unwrap();
        let star = cat.by_name("Falling Star").unwrap();
        let off = cat.by_name("Stalwart Poro").unwrap(); // Calm: outside Fury/Chaos
        app.on_menu_btn(Btn::TRun, &ctx, 0.0);
        assert!(!app.theory.as_ref().unwrap().running(), "no legend, no run");
        app.on_menu_btn(Btn::TLegend(jinx), &ctx, 0.0);
        for _ in 0..4 { app.on_menu_btn(Btn::TAdd(star), &ctx, 0.0); }
        app.on_menu_btn(Btn::TAdd(off), &ctx, 0.0);
        assert_eq!(app.theory.as_ref().unwrap().core, vec![(star, 3)], "capped at 3; off-domain refused");
        app.on_menu_btn(Btn::TTune(0), &ctx, 0.0); // no tuning: just build and test
        app.on_menu_btn(Btn::TFinal(0), &ctx, 0.0);
        app.on_menu_btn(Btn::TRun, &ctx, 0.0);
        assert!(app.theory.as_ref().unwrap().running());
        for _ in 0..1200 { if app.theory.as_mut().unwrap().poll().is_some() { break; } std::thread::sleep(std::time::Duration::from_millis(100)); }
        let t = app.theory.as_ref().unwrap();
        assert!(t.error.is_none(), "{:?}", t.error);
        let r = t.report.as_ref().expect("a report");
        assert!(r.deck.is_legal() && r.matchups.iter().all(|m| m.games == 10));
        assert_eq!(r.level, ai::Level::Normal, "the report says which AI played");
        assert_eq!(r.deck.main_with_champion().iter().find(|x| x.0 == star).map(|x| x.1), Some(3), "core kept");
        app.on_menu_btn(Btn::TPlay(H as u8), &ctx, 0.0);
        assert_eq!(app.library.len(), n0 + 1, "saved once");
        assert_eq!(app.slots[H], n0, "and set as your deck");
        assert!(app.library[n0].playable.is_ok());
        app.on_menu_btn(Btn::TSave, &ctx, 0.0);
        assert_eq!(app.library.len(), n0 + 1, "saving again doesn't duplicate");
        // deleting that deck (or any before it) in the library doesn't leave Play/Edit pointing at the wrong place
        app.deck_sel = n0; app.on_menu_btn(Btn::Delete, &ctx, 0.0);
        assert_eq!(app.library.len(), n0);
        app.on_menu_btn(Btn::Theory, &ctx, 0.0);
        app.on_menu_btn(Btn::TPlay(H as u8), &ctx, 0.0);
        assert!(app.slots[H] < app.library.len(), "slot {} of {}", app.slots[H], app.library.len());
        assert!(deck_eq(&app.library[app.slots[H]].deck, &app.theory.as_ref().unwrap().report.as_ref().unwrap().deck), "saved again and picked");
        // the results now describe an earlier setup once the core changes
        app.on_menu_btn(Btn::Theory, &ctx, 0.0);
        assert!(!app.theory.as_ref().unwrap().stale());
        app.on_menu_btn(Btn::TDec(star), &ctx, 0.0);
        assert!(app.theory.as_ref().unwrap().stale());
        app.on_menu_btn(Btn::TAdd(star), &ctx, 0.0);
        assert!(!app.theory.as_ref().unwrap().stale(), "back to the same setup");
        // a cancelled run keeps the last results and says so
        let before = app.theory.as_ref().unwrap().report.as_ref().unwrap().overall;
        app.on_menu_btn(Btn::TTune(3), &ctx, 0.0);
        app.on_menu_btn(Btn::TRun, &ctx, 0.0);
        app.on_menu_btn(Btn::TCancel, &ctx, 0.0);
        let mut msg = None;
        for _ in 0..600 { if let Some(m) = app.theory.as_mut().unwrap().poll() { msg = Some(m); break; } std::thread::sleep(std::time::Duration::from_millis(50)); }
        assert!(msg.unwrap().0.contains("cancelled"));
        let t = app.theory.as_ref().unwrap();
        assert!(t.error.is_none() && t.report.as_ref().unwrap().overall == before);
        // switching legend drops core cards that don't fit it
        let viktor = cat.by_name("Viktor, Herald of the Arcane").unwrap();
        app.on_menu_btn(Btn::TLegend(viktor), &ctx, 0.0);
        assert!(app.theory.as_ref().unwrap().core.is_empty(), "Falling Star is Fury: not a Viktor card");
        let _ = std::fs::remove_file(&file);
    }

    /// Theorycraft from a library deck: picking one sets the legend and the starting list, the run
    /// starts from exactly that list, the setup counts toward "these results are old", and the
    /// longer tuning and games-per-swap choices reach the run's settings.
    #[test]
    fn theorycraft_starts_from_a_library_deck() {
        let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("rb_decks_theory_from_{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        std::env::set_var("RB_DECKS_FILE", &file);
        let ctx = egui::Context::default();
        let mut app = App::blank();
        app.on_menu_btn(Btn::Theory, &ctx, 0.0);
        // tuning up to overnight, games per swap
        assert_eq!(theory_ui::TUNE.iter().map(|x| x.0).collect::<Vec<_>>(), vec![0, 300, 900, 1800, 3600, 7200, 28800]);
        assert_eq!(theory_ui::PER_SWAP, [4, 8, 16]);
        assert_eq!((theory_ui::short_time(3600.0), theory_ui::short_time(28800.0), theory_ui::short_time(7290.0)), ("1 h".to_string(), "8 h".to_string(), "2 h 2 min".to_string()));
        let st = |app: &App| app.theory.as_ref().unwrap().settings();
        assert_eq!((st(&app).tune_secs, st(&app).tune_games), (300, 4), "defaults: 5 min, 4 games per swap");
        app.on_menu_btn(Btn::TTune(6), &ctx, 0.0);
        app.on_menu_btn(Btn::TPer(2), &ctx, 0.0);
        assert_eq!((st(&app).tune_secs, st(&app).tune_games), (28800, 16));
        app.on_menu_btn(Btn::TTune(200), &ctx, 0.0);
        app.on_menu_btn(Btn::TPer(200), &ctx, 0.0);
        assert_eq!((st(&app).tune_secs, st(&app).tune_games), (28800, 16), "out-of-range picks stay in range");
        // a core card for Jinx, then start from another legend's top deck: the legend follows the deck
        let cat = rb_engine::catalog::catalog();
        let jinx = cat.by_name("Jinx, Loose Cannon").unwrap();
        let star = cat.by_name("Falling Star").unwrap();
        app.on_menu_btn(Btn::TLegend(jinx), &ctx, 0.0);
        app.on_menu_btn(Btn::TAdd(star), &ctx, 0.0);
        let i = app.library.iter().position(|d| d.top.is_some() && d.playable.is_ok() && d.deck.is_legal() && d.deck.legend != Some(jinx) && d.deck.legend.map_or(false, |l| rb_engine::theory::fits(l, star).is_err())).expect("a top deck for another legend");
        let (name, deck) = (app.library[i].name.clone(), app.library[i].deck.clone());
        app.on_menu_btn(Btn::TFrom(i), &ctx, 0.0);
        {
            let t = app.theory.as_ref().unwrap();
            assert_eq!(t.legend, deck.legend);
            assert_eq!(t.start.as_ref().map(|s| (s.idx, s.name.clone())), Some((i, name.clone())));
            assert!(t.core.is_empty(), "Falling Star doesn't fit {name}");
        }
        assert!(app.toasts.last().unwrap().text.contains("removed"));
        // a deck with no legend, or one past the library, changes nothing
        let mut nol = deck.clone(); nol.legend = None;
        app.library.push(LibDeck::new("No legend".into(), nol, false));
        app.on_menu_btn(Btn::TFrom(app.library.len() - 1), &ctx, 0.0);
        app.on_menu_btn(Btn::TFrom(app.library.len() + 5), &ctx, 0.0);
        assert_eq!(app.theory.as_ref().unwrap().start.as_ref().map(|s| s.idx), Some(i));
        app.library.pop();
        // run it: no tuning, the shortest final test
        app.on_menu_btn(Btn::TTune(0), &ctx, 0.0);
        app.on_menu_btn(Btn::TFinal(0), &ctx, 0.0);
        app.on_menu_btn(Btn::TRun, &ctx, 0.0);
        for _ in 0..1200 { if app.theory.as_mut().unwrap().poll().is_some() { break; } std::thread::sleep(std::time::Duration::from_millis(100)); }
        let t = app.theory.as_ref().unwrap();
        assert!(t.error.is_none(), "{:?}", t.error);
        let r = t.report.as_ref().expect("a report");
        assert_eq!((r.template.as_str(), r.from.as_deref()), (name.as_str(), Some(name.as_str())));
        let srt = |d: &rb_engine::decks::Deck| { let mut v = d.main_with_champion(); v.sort(); v };
        assert_eq!(srt(&r.deck), srt(&deck), "started from exactly that list");
        assert_eq!((r.deck.champion, r.deck.bfs.clone()), (deck.champion, deck.bfs.clone()));
        assert!(!t.stale());
        // saved under the deck's name
        let n0 = app.library.len();
        app.on_menu_btn(Btn::TSave, &ctx, 0.0);
        assert!(app.library[n0].name.starts_with(&format!("{name} tested (")), "{}", app.library[n0].name);
        // going back to the automatic pick makes these results old; picking the deck again doesn't
        app.on_menu_btn(Btn::TFromAuto, &ctx, 0.0);
        assert!(app.theory.as_ref().unwrap().start.is_none() && app.theory.as_ref().unwrap().stale());
        app.on_menu_btn(Btn::TFrom(i), &ctx, 0.0);
        assert!(!app.theory.as_ref().unwrap().stale(), "back to the same setup");
        // choosing another legend lets the deck go
        app.on_menu_btn(Btn::TLegend(jinx), &ctx, 0.0);
        assert!(app.theory.as_ref().unwrap().start.is_none());
        assert!(app.toasts.last().unwrap().text.contains("another legend"));
        let _ = std::fs::remove_file(&file);
    }

    /// Drive a table game for a while: you (seat `you`) move like the AI would; the table's AI seats
    /// move through `tick` as they would on screen. Returns when `done` or after `secs` of game time.
    fn table_frames(app: &mut App, now: &mut f64, secs: f64, done: impl Fn(&App) -> bool) {
        let end = *now + secs;
        while *now < end && !done(app) {
            *now += 0.05;
            app.poll_mp(*now); app.poll_party(*now);
            if app.screen != Screen::Game { continue; }
            let Some(mut g) = app.g.take() else { continue };
            if g.winner.is_none() {
                let you = app.table_you();
                let busy = app.table.as_ref().and_then(|t| t.net.as_ref()).map_or(false, |n| n.awaiting);
                if !busy && !g.out[you] { if let Some(i) = mp_ui::auto_input(&g, you) { let before = g.rec.inputs().len(); if app.submit(&mut g, i).is_ok() && g.rec.inputs().len() > before { app.changed(&mut g, *now); } } }
                app.tick(&mut g, *now);
            }
            app.g = Some(g);
            std::thread::sleep(std::time::Duration::from_micros(20));
        }
    }

    /// Free-for-all and 2v2 against the AI: the table screen, its rules, a whole game, conceding.
    #[test]
    fn tables_against_the_ai() {
        let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = egui::Context::default();
        let mut app = App::blank();
        let mut now = 0.0;
        // the menu's third format opens the table
        app.on_menu_btn(Btn::Format(2), &ctx, now);
        app.on_menu_btn(Btn::Start, &ctx, now);
        assert_eq!(app.screen, Screen::Table);
        assert_eq!(app.table.as_ref().unwrap().seats.len(), 4, "War by default");
        app.on_menu_btn(Btn::TblMode(0), &ctx, now);
        { let t = app.table.as_ref().unwrap(); assert_eq!((t.mode, t.seats.len()), (rb_engine::game::Mode::Ffa3, 3)); assert!(t.issues(&app.library).is_empty(), "{:?}", t.issues(&app.library)); }
        for s in 1..3u8 { app.on_menu_btn(Btn::TblLevel(s, 0), &ctx, now); }
        assert!(app.table.as_ref().unwrap().seats[1..].iter().all(|s| s.level == ai::Level::Easy));
        // a seat's deck comes from the library
        app.on_menu_btn(Btn::TblDeck(2), &ctx, now);
        assert!(app.screen == Screen::Decks && app.deck_for == Some(12));
        let pick = app.library.iter().position(|d| d.meta.is_some() && d.playable.is_ok() && d.deck.legend != app.library[app.slots[0]].deck.legend && Some(d.deck.legend) != app.table.as_ref().unwrap().deck(1, &app.library).map(|x| x.legend)).unwrap();
        app.on_menu_btn(Btn::Lib(pick), &ctx, now);
        app.on_menu_btn(Btn::Use(0), &ctx, now);
        assert_eq!(app.screen, Screen::Table);
        assert_eq!(app.table.as_ref().unwrap().seats[2].lib, pick);
        // start: a three-player game, everyone named, you at seat 0
        app.on_menu_btn(Btn::TblStart, &ctx, now);
        assert!(app.table_game() && app.screen == Screen::Game);
        { let g = app.g.as_ref().unwrap(); assert_eq!(g.players.len(), 3); assert_eq!(g.players[0].name, "You"); assert!(g.players[0].human && !g.players[1].human); assert_eq!(g.bfs.len(), 3); }
        table_frames(&mut app, &mut now, 4000.0, |a| a.g.as_ref().map_or(false, |g| g.winner.is_some()));
        let g = app.g.as_ref().unwrap();
        assert!(g.winner.is_some(), "the game ends: turn {} inputs {}", g.turn_num, g.rec.inputs().len());
        assert!(g.rec.inputs().len() > 100, "a real game: {} moves", g.rec.inputs().len());
        eprintln!("table vs AI: {} moves, {} turns, winner {:?} ({})", g.rec.inputs().len(), g.turn_num, g.winner, g.win_reason);
        // it sounded like a game
        for s in [crate::sound::Sfx::PlayUnit, crate::sound::Sfx::YourTurn, crate::sound::Sfx::TheirTurn] { assert!(app.sound.played.contains(&s) || app.end_sounded, "{s:?}"); }
        assert!(app.end_sounded);
        // back to the table, then 2v2: conceding loses for the team
        app.on_btn_for_test(Btn::TblAgain, now);
        assert_eq!(app.screen, Screen::Table);
        app.on_menu_btn(Btn::TblMode(2), &ctx, now);
        assert!(app.table.as_ref().unwrap().issues(&app.library).is_empty());
        app.on_menu_btn(Btn::TblStart, &ctx, now);
        table_frames(&mut app, &mut now, 3.0, |a| a.g.as_ref().map_or(false, |g| g.phase == Phase::Main));
        app.on_btn_for_test(Btn::Concede, now);
        assert!(app.g.as_ref().unwrap().winner.is_none(), "conceding asks twice");
        app.on_btn_for_test(Btn::Concede, now);
        let g = app.g.as_ref().unwrap();
        assert!(g.winner.map_or(false, |w| w % 2 == 1), "your team lost: {:?}", g.winner);
        // a free-for-all goes on without you
        app.on_btn_for_test(Btn::TblAgain, now);
        app.on_menu_btn(Btn::TblMode(1), &ctx, now);
        app.on_menu_btn(Btn::TblStart, &ctx, now);
        table_frames(&mut app, &mut now, 3.0, |a| a.g.as_ref().map_or(false, |g| g.phase == Phase::Main));
        app.on_btn_for_test(Btn::Concede, now); app.on_btn_for_test(Btn::Concede, now);
        { let g = app.g.as_ref().unwrap(); assert!(g.out[0] && g.winner.is_none(), "you're out, the others play on"); }
        table_frames(&mut app, &mut now, 4000.0, |a| a.g.as_ref().map_or(false, |g| g.winner.is_some()));
        assert!(app.g.as_ref().unwrap().winner.map_or(false, |w| w != 0));
        // 2v2 teammates can't share a legend: the table says so and won't start
        app.on_btn_for_test(Btn::TblAgain, now);
        app.on_menu_btn(Btn::TblMode(2), &ctx, now);
        let mine = app.table.as_ref().unwrap().seats[0].lib;
        app.table.as_mut().unwrap().seats[2].lib = mine;
        let iss = app.table.as_ref().unwrap().issues(&app.library);
        assert!(iss.iter().any(|(s, w)| *s == 2 && w.contains("Teammates")), "{iss:?}");
        app.on_menu_btn(Btn::TblStart, &ctx, now);
        assert_eq!(app.screen, Screen::Table, "doesn't start");
        app.on_menu_btn(Btn::TblReroll, &ctx, now);
        assert!(app.table.as_ref().unwrap().issues(&app.library).is_empty(), "random decks fix it");
    }

    /// An online table: the host and two friends (in memory), seats, decks, ready, a whole game
    /// that stays the same on all three apps, and a friend whose copy goes wrong getting resynced.
    #[test]
    fn friends_at_an_online_table() {
        let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = egui::Context::default();
        let (pl, links) = crate::link::PartyLink::sim(&["Ann", "Bob"]);
        let mut host = App::blank();
        let mut now = 0.0;
        host.open_table(now);
        host.on_menu_btn(Btn::TblMode(1), &ctx, now);
        host.party_host_start(Some(pl));
        let mut guests: Vec<App> = links.into_iter().map(|l| { let mut a = App::blank(); a.mp_with(l, false); a }).collect();
        let step = |host: &mut App, guests: &mut Vec<App>, now: &mut f64| { *now += 0.05; host.poll_party(*now); for g in guests.iter_mut() { g.poll_mp(*now); g.poll_party(*now); } std::thread::sleep(std::time::Duration::from_millis(2)); };
        for _ in 0..40 { step(&mut host, &mut guests, &mut now); }
        // both friends sit at the table (seats 2 and 3), the AI keeps seat 4
        for (k, g) in guests.iter().enumerate() {
            assert_eq!(g.screen, Screen::Table, "friend {k} is at the table: mp {} table {} note {:?} host seats {:?}", g.mp.is_some(), g.table.is_some(), g.mp_note, host.table.as_ref().unwrap().seats.iter().map(|s| format!("{:?}", s.who)).collect::<Vec<_>>());
            assert_eq!(g.table_you(), k + 1);
            assert_eq!(g.table.as_ref().unwrap().seats.len(), 4);
        }
        assert!(matches!(&host.table.as_ref().unwrap().seats[1].who, table_ui::Who::Friend { name, .. } if name == "Ann"));
        assert_eq!(host.table.as_ref().unwrap().seats[3].who, table_ui::Who::Ai);
        // not ready yet: the host can't start
        assert!(!host.table.as_ref().unwrap().net.as_ref().unwrap().all_ready(host.table.as_ref().unwrap()));
        host.on_menu_btn(Btn::TblStart, &ctx, now);
        assert_eq!(host.screen, Screen::Table);
        // friends pick decks (different legends) and say they're ready
        let taken: Vec<Option<usize>> = (0..4).map(|i| host.table.as_ref().unwrap().deck(i, &host.library).and_then(|d| d.legend)).collect();
        let free: Vec<usize> = guests[0].library.iter().enumerate().filter(|(_, d)| d.meta.is_some() && d.playable.is_ok() && !taken.contains(&d.deck.legend)).map(|(i, _)| i).take(2).collect();
        for (k, g) in guests.iter_mut().enumerate() {
            g.on_menu_btn(Btn::TblDeck(k as u8 + 1), &ctx, now);
            assert_eq!(g.screen, Screen::Decks);
            g.on_menu_btn(Btn::Lib(free[k]), &ctx, now);
            g.on_menu_btn(Btn::Use(0), &ctx, now);
            g.on_menu_btn(Btn::TblReady, &ctx, now);
        }
        for _ in 0..40 { step(&mut host, &mut guests, &mut now); }
        { let t = host.table.as_ref().unwrap(); assert!(t.net.as_ref().unwrap().all_ready(t)); assert!(t.issues(&host.library).is_empty(), "{:?}", t.issues(&host.library)); }
        assert_eq!(host.table.as_ref().unwrap().deck(1, &host.library).unwrap().legend, guests[0].library[free[0]].deck.legend, "the host has Ann's deck");
        host.on_menu_btn(Btn::TblStart, &ctx, now);
        for _ in 0..40 { step(&mut host, &mut guests, &mut now); }
        assert!(host.table_game() && guests.iter().all(|g| g.table_game() && g.screen == Screen::Game));
        let h0 = host.g.as_ref().unwrap().state_hash();
        assert!(guests.iter().all(|g| g.g.as_ref().unwrap().state_hash() == h0), "everyone starts from the same position");
        { let g = guests[1].g.as_ref().unwrap(); assert!(g.players[0].human && g.players[1].human && g.players[2].human && !g.players[3].human); }
        // play: everyone moves for themselves; the host plays the AI seat
        let mut corrupted = false;
        let t0 = std::time::Instant::now();
        loop {
            now += 0.05;
            let mut apps: Vec<&mut App> = vec![&mut host]; apps.extend(guests.iter_mut());
            for a in apps {
                a.poll_mp(now); a.poll_party(now);
                if a.screen != Screen::Game { continue; }
                let Some(mut g) = a.g.take() else { continue };
                if g.winner.is_none() {
                    let you = a.table_you();
                    let busy = a.table.as_ref().and_then(|t| t.net.as_ref()).map_or(false, |n| n.awaiting);
                    if !busy && !g.out[you] { if let Some(i) = mp_ui::auto_input(&g, you) { if a.submit(&mut g, i).is_ok() { a.changed(&mut g, now); } } }
                    a.tick(&mut g, now);
                }
                a.g = Some(g);
            }
            // once, knock a friend's copy out of step: the next move's digest catches it
            if !corrupted && host.g.as_ref().map_or(0, |g| g.rec.inputs().len()) > 60 && host.g.as_ref().map_or(false, |g| g.winner.is_none()) { if let Some(g) = guests[0].g.as_mut() { g.turn_num += 1; corrupted = true; } }
            let done = host.g.as_ref().map_or(false, |g| g.winner.is_some()) && guests.iter().all(|x| x.g.as_ref().map_or(false, |g| g.winner.is_some() && g.rec.inputs().len() == host.g.as_ref().unwrap().rec.inputs().len()));
            if done { break; }
            assert!(t0.elapsed().as_secs() < 240, "the online game finishes: host inputs {}", host.g.as_ref().map_or(0, |g| g.rec.inputs().len()));
            std::thread::sleep(std::time::Duration::from_micros(20));
        }
        let hg = host.g.as_ref().unwrap();
        assert!(hg.rec.inputs().len() > 100 && hg.turn_num > 4, "a real game: {} moves, {} turns", hg.rec.inputs().len(), hg.turn_num);
        eprintln!("online table: {} moves, {} turns, winner {:?} ({})", hg.rec.inputs().len(), hg.turn_num, hg.winner, hg.win_reason);
        for g in &guests {
            let gg = g.g.as_ref().unwrap();
            assert_eq!(gg.state_hash(), hg.state_hash(), "the same final position");
            assert_eq!(gg.winner, hg.winner);
        }
        assert!(corrupted && guests[0].table.as_ref().unwrap().net.as_ref().unwrap().resyncs >= 1, "the friend noticed and asked to resync");
        // back to the table together
        host.on_btn_for_test(Btn::TblAgain, now);
        for _ in 0..20 { step(&mut host, &mut guests, &mut now); }
        assert!(guests.iter().all(|g| g.screen == Screen::Table && !g.table_game()));
    }

    #[test]
    fn a_sealed_league_runs_through_the_app() {
        let ctx = egui::Context::default();
        let mut app = App::blank();
        app.lg.nosave = true; app.lg.run = None;
        app.on_menu_btn(Btn::League, &ctx, 0.0);
        assert!(app.screen == Screen::League && app.lg.view == league_ui::View::Hub);
        app.on_menu_btn(Btn::LgNew, &ctx, 0.0);
        assert_eq!(app.lg.run.as_ref().unwrap().packs(), 10);
        assert_eq!((app.lg.view, app.lg.show.len()), (league_ui::View::Packs, 10));
        app.on_menu_btn(Btn::LgNext, &ctx, 0.0);
        assert_eq!(app.lg.at, 1);
        app.on_menu_btn(Btn::LgAll, &ctx, 0.0);
        assert_eq!(app.lg.view, league_ui::View::Build);
        // can't play before there's a deck
        app.on_menu_btn(Btn::LgDone, &ctx, 0.0);
        app.on_menu_btn(Btn::LgPlay, &ctx, 0.0);
        assert!(app.screen == Screen::League && app.mtch.is_none());
        app.on_menu_btn(Btn::LgBuild, &ctx, 0.0);
        app.on_menu_btn(Btn::LgAuto, &ctx, 0.0);
        assert!(!app.lg.issues.iter().any(|x| x.error), "{:?}", app.lg.issues);
        // take a card out and put it back; a battlefield can't go in the deck
        let some = app.lg.deck.main[0].0;
        app.on_menu_btn(Btn::LgRem(some), &ctx, 0.0);
        assert!(app.lg.issues.iter().any(|x| x.error));
        app.on_menu_btn(Btn::LgAdd(some), &ctx, 0.0);
        assert!(!app.lg.issues.iter().any(|x| x.error));
        if let Some(&b) = app.lg.pool().battlefields().first() { assert!(app.lg.add(b).is_err()); }
        // runes shift but stay 12
        let dm = app.lg.doms()[0];
        app.on_menu_btn(Btn::LgRune(Dom::ALL.iter().position(|x| *x == dm).unwrap() as u8, true), &ctx, 0.0);
        assert_eq!(app.lg.deck.rune_count(), 12);
        app.on_menu_btn(Btn::LgDone, &ctx, 0.0);
        assert!(app.lg.run.as_ref().unwrap().deck_ok());
        // match 1, game 1: the battlefield pick
        app.on_menu_btn(Btn::LgPlay, &ctx, 0.0);
        assert!(app.screen == Screen::Setup);
        let opts = app.mtch.as_ref().unwrap().options(H);
        assert_eq!(*opts.last().unwrap(), rb_engine::sealed::blank_bf(), "a blank is always there");
        app.on_menu_btn(Btn::BfPick(opts[0]), &ctx, 0.0);
        app.quick_launch(0.0);
        assert!(app.screen == Screen::Game && app.ai_level() == ai::Level::Normal);
        assert_eq!(app.g.as_ref().unwrap().bfs[H].id.idx(), opts[0]);
        assert!(app.live.as_ref().unwrap().label.starts_with("Sealed League"));
        // the AI wins game 1: next game straight away, and you choose who goes first
        app.g.as_mut().unwrap().winner = Some(A);
        app.poll_match(); app.poll_match();
        assert_eq!(app.lg.run.as_ref().unwrap().current.as_ref().unwrap().games, vec![false], "counted once");
        app.on_btn_for_test(Btn::NextGame, 1.0);
        let m = app.mtch.as_ref().unwrap();
        assert!(app.screen == Screen::Setup && m.game_no == 2 && m.wins == [0, 1] && m.first.is_none());
        let copies = app.lg.pool().battlefields().iter().filter(|&&b| b == opts[0]).count();
        assert_eq!(m.options(H).contains(&opts[0]), copies > 1 || opts[0] == rb_engine::sealed::blank_bf());
        let pick = m.options(H)[0];
        app.on_menu_btn(Btn::BfPick(pick), &ctx, 1.0);
        app.on_menu_btn(Btn::GoFirst(0), &ctx, 1.0);
        app.quick_launch(1.0);
        app.g.as_mut().unwrap().winner = Some(H);
        app.poll_match();
        // leave to rebuild between games, then come back to game 3 (the AI lost: it goes first)
        app.on_btn_for_test(Btn::MatchQuit, 2.0);
        assert!(app.screen == Screen::League && app.mtch.is_none());
        app.on_menu_btn(Btn::LgPlay, &ctx, 2.0);
        let m = app.mtch.as_ref().unwrap();
        assert_eq!((m.game_no, m.wins, m.first), (3, [1, 1], Some(A)));
        let pick = m.options(H)[0];
        app.on_menu_btn(Btn::BfPick(pick), &ctx, 2.0);
        app.quick_launch(2.0);
        app.g.as_mut().unwrap().winner = Some(H);
        app.poll_match();
        app.on_btn_for_test(Btn::NextGame, 3.0);
        let l = app.lg.run.as_ref().unwrap();
        assert!(app.screen == Screen::League && l.current.is_none());
        assert_eq!((l.wins, l.losses, l.prizes), (1, 0, 2), "a pack for playing, one for winning");
        // prize packs before the next match
        app.on_menu_btn(Btn::LgPlay, &ctx, 3.0);
        assert!(app.mtch.is_none());
        app.on_menu_btn(Btn::LgPrizes, &ctx, 3.0);
        app.on_menu_btn(Btn::LgSet(0), &ctx, 3.0);
        assert_eq!((app.lg.view, app.lg.then), (league_ui::View::Packs, league_ui::View::Prize));
        app.on_menu_btn(Btn::LgNext, &ctx, 3.0);
        app.on_menu_btn(Btn::LgSet(4), &ctx, 3.0);
        app.on_menu_btn(Btn::LgNext, &ctx, 3.0);
        assert_eq!(app.lg.view, league_ui::View::Build, "rebuild after the last prize pack");
        let l = app.lg.run.as_ref().unwrap();
        assert_eq!((l.packs(), l.prizes, l.opened[10].set.as_str(), l.opened[11].set.as_str()), (12, 0, "OGN", "RAD"));
        app.on_menu_btn(Btn::LgDone, &ctx, 3.0);
        // concede match 2: it takes two clicks, and counts as a loss with one pack
        app.on_menu_btn(Btn::LgPlay, &ctx, 4.0);
        app.on_menu_btn(Btn::MatchQuit, &ctx, 4.0);
        app.on_menu_btn(Btn::LgConcede, &ctx, 4.0);
        assert_eq!(app.lg.run.as_ref().unwrap().losses, 0);
        app.on_menu_btn(Btn::LgConcede, &ctx, 4.0);
        let l = app.lg.run.as_ref().unwrap();
        assert_eq!((l.wins, l.losses, l.prizes, l.history.len()), (1, 1, 1, 2));
        // a real game against a sealed deck plays out in the app
        while app.lg.run.as_ref().unwrap().prizes > 0 { app.on_menu_btn(Btn::LgPrizes, &ctx, 5.0); app.on_menu_btn(Btn::LgSet(2), &ctx, 5.0); app.on_menu_btn(Btn::LgNext, &ctx, 5.0); }
        app.on_menu_btn(Btn::LgDone, &ctx, 5.0);
        app.on_menu_btn(Btn::LgPlay, &ctx, 5.0);
        app.quick_launch(5.0);
        play_in_app(&mut app, 60);
        let g = app.g.as_ref().unwrap();
        assert!(g.winner.is_some() || g.turn_num >= 60);
        for size in [vec2(1480.0, 920.0), vec2(1024.0, 640.0)] { ui_frame(&mut app, &ctx, size, 9.0, vec![]); }
        // the run saves and loads
        app.lg.nosave = false;
        app.lg_save_for_test();
        assert_eq!(league_ui::load().as_ref(), app.lg.run.as_ref());
    }

    /// The section bar: on every menu screen, never in a game; a click goes to its section and closes
    /// the screen you leave the way its Back would; the bar's own clicks don't reach the page below.
    #[test]
    fn the_section_bar_goes_everywhere() {
        let ctx = egui::Context::default();
        let mut app = App::blank();
        app.lg.nosave = true; app.lg.run = None;
        let size = vec2(1280.0, 800.0);
        let mut t = 1.0;
        // click a tab by where it was drawn last frame
        let click_tab = |app: &mut App, k: u8, t: &mut f64| {
            ui_frame(app, &ctx, size, *t, vec![]);
            let r = app.last_hits.iter().find(|h| h.1 == Hit::Btn(Btn::Nav(k))).map(|h| h.0).unwrap_or_else(|| panic!("no tab {k} on {:?}", app.screen));
            assert!(r.max.y <= NAV_H + 0.5, "tab {k} sits in the bar");
            ui_frame(app, &ctx, size, *t + 0.01, click_events(r.center(), egui::PointerButton::Primary, true));
            ui_frame(app, &ctx, size, *t + 0.05, click_events(r.center(), egui::PointerButton::Primary, false));
            *t += 1.0;
        };
        let want = [Screen::Menu, Screen::Puzzles, Screen::Decks, Screen::League, Screen::Theory, Screen::Replays, Screen::Stats, Screen::Mp];
        for (k, s) in want.iter().enumerate() {
            click_tab(&mut app, k as u8, &mut t);
            assert_eq!(app.screen, *s, "tab {k}");
            assert_eq!(app.tab(), Some(Tab::ALL[k]));
        }
        // a sub-page: the builder is under Decks, and leaving it from the bar closes it
        app.on_menu_btn(Btn::Decks, &ctx, t);
        app.on_menu_btn(Btn::NewDeck, &ctx, t);
        assert_eq!(app.screen, Screen::Builder); assert_eq!(app.tab(), Some(Tab::Decks));
        click_tab(&mut app, 6, &mut t);
        assert!(app.builder.is_none() && app.screen == Screen::Stats);
        // choosing a deck for a side belongs to Play; the import box is closed on the way out
        app.on_menu_btn(Btn::Slot(0), &ctx, t);
        assert_eq!(app.tab(), Some(Tab::Play));
        app.on_menu_btn(Btn::Import, &ctx, t);
        ui_frame(&mut app, &ctx, size, t, vec![]);
        // (under the dialog the bar can't be clicked)
        let r = app.last_hits.iter().find(|h| h.1 == Hit::Btn(Btn::Nav(4))).map(|h| h.0).unwrap();
        ui_frame(&mut app, &ctx, size, t + 0.01, click_events(r.center(), egui::PointerButton::Primary, true));
        ui_frame(&mut app, &ctx, size, t + 0.05, click_events(r.center(), egui::PointerButton::Primary, false));
        assert_eq!(app.screen, Screen::Decks, "the dialog holds the bar back");
        app.nav_to(Tab::Replays, &ctx, t);
        assert!(app.import.is_none() && app.deck_for.is_none() && app.screen == Screen::Replays);
        // the league's builder keeps its deck when you leave from the bar
        app.on_menu_btn(Btn::League, &ctx, t);
        app.on_menu_btn(Btn::LgNew, &ctx, t);
        app.on_menu_btn(Btn::LgAll, &ctx, t);
        assert_eq!(app.lg.view, league_ui::View::Build);
        let unit = app.lg.pool().cards.iter().map(|c| c.0).find(|&i| rb_engine::catalog::catalog().get(i).is_unit()).unwrap();
        app.on_menu_btn(Btn::LgClear, &ctx, t);
        app.on_menu_btn(Btn::LgAdd(unit), &ctx, t);
        assert_eq!(app.lg.deck.main_count(), 1);
        app.nav_to(Tab::Stats, &ctx, t);
        app.nav_to(Tab::League, &ctx, t);
        assert_eq!(app.lg.view, league_ui::View::Hub);
        assert_eq!(app.lg.run.as_ref().unwrap().deck().0.main_count(), 1, "kept");
        // the sound buttons in the bar work on any page, once
        let muted = app.sound.settings.muted;
        click_tab_sound(&mut app, &ctx, size, &mut t);
        assert_ne!(app.sound.settings.muted, muted);
        // a game takes the whole window: no bar
        app.screen = Screen::Menu;
        app.start(t);
        ui_frame(&mut app, &ctx, size, t + 0.1, vec![]);
        assert_eq!(app.tab(), None);
        assert!(!app.last_hits.iter().any(|h| matches!(h.1, Hit::Btn(Btn::Nav(_)))));
        fn click_tab_sound(app: &mut App, ctx: &egui::Context, size: egui::Vec2, t: &mut f64) {
            ui_frame(app, ctx, size, *t, vec![]);
            let r = app.last_hits.iter().find(|h| h.1 == Hit::Btn(Btn::SoundMute)).map(|h| h.0).unwrap();
            ui_frame(app, ctx, size, *t + 0.01, click_events(r.center(), egui::PointerButton::Primary, true));
            ui_frame(app, ctx, size, *t + 0.05, click_events(r.center(), egui::PointerButton::Primary, false));
            *t += 1.0;
        }
    }

    #[test]
    fn button_labels_read_in_title_case() {
        for (a, b) in [("PLAY VS AI", "Play vs AI"), ("USE FOR AI", "Use for AI"), ("START BEST OF 3", "Start Best of 3"), ("FFA · 2V2", "FFA · 2v2"), ("COPY TTS", "Copy TTS"),
                       ("ART: ON", "Art: On"), ("CAN'T", "Can't"), ("LEAVE?", "Leave?"), ("BO3", "Bo3"), ("5M", "5m"), ("Kai'Sa", "Kai'Sa"), ("vs AI", "vs AI"), ("AUTO-BUILD", "Auto-build"), ("SET UP THE TABLE", "Set Up the Table")] {
            assert_eq!(btn_case(a), b);
        }
    }

    #[test]
    fn a_pack_tears_open_and_thumbs_through() {
        use crate::sound::Sfx;
        use pack_ui::{Rip, FLIP_SECS, TEAR_SECS};
        let ctx = egui::Context::default();
        let mut app = App::blank();
        app.sound.settings = crate::sound::Settings { volume: 1.0, muted: false };
        app.lg.nosave = true; app.lg.run = None;
        app.on_menu_btn(Btn::League, &ctx, 0.0);
        app.on_menu_btn(Btn::LgNew, &ctx, 0.0);
        assert_eq!(app.lg.pk.rip, Rip::Sealed);
        let n = app.pack_cards().len();
        assert_eq!(n, 13);
        // drawn at both sizes in every state without trouble
        let sizes = [vec2(1480.0, 920.0), vec2(1024.0, 640.0)];
        for s in sizes { ui_frame(&mut app, &ctx, s, 0.1, vec![]); }
        // the rip, then the stack is up after the opening
        app.on_menu_btn(Btn::LgTear, &ctx, 1.0);
        assert_eq!(app.lg.pk.rip, Rip::Tearing);
        assert!(app.sound.played.contains(&Sfx::PackTear));
        for s in sizes { ui_frame(&mut app, &ctx, s, 1.5, vec![]); }
        app.pack_tick(1.0 + TEAR_SECS * 0.5);
        assert_eq!(app.lg.pk.rip, Rip::Tearing, "still opening");
        app.pack_tick(1.0 + TEAR_SECS + 0.01);
        assert_eq!(app.lg.pk.rip, Rip::Open);
        // thumb through by hand: one card a click, nothing past the end
        let mut t = 3.0;
        for k in 0..n {
            app.on_menu_btn(Btn::LgFlip, &ctx, t);
            assert_eq!(app.lg.pk.shown, k + 1);
            for s in sizes { ui_frame(&mut app, &ctx, s, t + FLIP_SECS * 0.3, vec![]); }
            t += 1.0;
            app.pack_tick(t);
        }
        app.on_menu_btn(Btn::LgFlip, &ctx, t);
        assert_eq!(app.lg.pk.shown, n);
        assert!(app.sound.played.contains(&Sfx::CardFlip));
        assert!(app.lg.pk.sounds.is_empty(), "every chime went off");
        let cards = app.pack_cards();
        let rarest = |r: &str| cards.iter().any(|&i| rb_engine::catalog::catalog().get(i).rarity == r);
        if rarest("Rare") { assert!(app.sound.played.contains(&Sfx::RevealRare)); }
        if rarest("Epic") { assert!(app.sound.played.contains(&Sfx::RevealEpic)); }
        for s in sizes { ui_frame(&mut app, &ctx, s, t + 1.0, vec![]); }
        // Space goes on to the next pack, which starts sealed
        app.pack_key(t + 1.0);
        assert_eq!((app.lg.at, app.lg.pk.rip, app.lg.pk.shown), (1, Rip::Sealed, 0));
        // Reveal all tears it and flips the lot by itself
        app.on_menu_btn(Btn::LgRevealAll, &ctx, 20.0);
        assert!(app.lg.pk.auto && app.lg.pk.rip == Rip::Tearing);
        let mut t = 20.0;
        while app.lg.pk.shown < n && t < 60.0 { t += 0.1; app.pack_tick(t); }
        assert_eq!(app.lg.pk.shown, n);
        app.pack_tick(t + 0.1);
        assert!(!app.lg.pk.auto);
        // a click mid-opening skips the animation
        app.on_menu_btn(Btn::LgNext, &ctx, 70.0);
        app.on_menu_btn(Btn::LgFlip, &ctx, 70.0);
        assert_eq!(app.lg.pk.rip, Rip::Tearing);
        app.on_menu_btn(Btn::LgFlip, &ctx, 70.1);
        assert_eq!((app.lg.pk.rip, app.lg.pk.shown), (Rip::Open, 0));
        // Open all packs goes to the pool with everything opened
        app.on_menu_btn(Btn::LgAll, &ctx, 71.0);
        assert_eq!(app.lg.view, league_ui::View::Build);
        let all: usize = app.lg.run.as_ref().unwrap().opened.iter().map(|p| p.cards().len()).sum();
        assert_eq!(app.lg.pool().size() as usize, all);
        assert!(all >= 10 * 12);
    }

    #[test]
    fn best_of_three_follows_the_match_rules() {
        let ctx = egui::Context::default();
        let mut app = App::blank();
        app.meta.on = false;
        app.on_menu_btn(Btn::Format(1), &ctx, 0.0);
        app.on_menu_btn(Btn::First(1), &ctx, 0.0);
        app.on_menu_btn(Btn::Start, &ctx, 0.0);
        assert!(app.screen == Screen::Setup && app.g.is_none(), "battlefield pick comes first");
        let my_bfs = app.mtch.as_ref().unwrap().decks[H].bfs.clone();
        assert!(app.mtch.as_ref().unwrap().first == Some(H), "game 1: the menu's choice");
        app.on_menu_btn(Btn::SetupStart, &ctx, 0.0);
        assert!(app.g.is_none(), "can't start without a battlefield");
        app.on_menu_btn(Btn::BfPick(my_bfs[1]), &ctx, 0.0);
        app.quick_launch(0.0); // waits for the AI's pick
        let ids = |app: &App| app.g.as_ref().unwrap().bfs.iter().map(|b| b.id.idx()).collect::<Vec<_>>();
        let g1 = ids(&app);
        assert_eq!(g1[H], my_bfs[1], "your pick is in play");
        // the AI wins game 1
        app.g.as_mut().unwrap().winner = Some(A);
        app.poll_match(); app.poll_match();
        assert_eq!(app.mtch.as_ref().unwrap().wins, [0, 1], "counted once");
        app.on_btn_for_test(Btn::NextGame, 1.0);
        let m = app.mtch.as_ref().unwrap();
        assert_eq!(m.game_no, 2);
        assert!(m.first.is_none(), "you lost, so you choose who goes first (TR 407.4)");
        assert!(!m.options(H).contains(&g1[H]), "no battlefield twice in a match");
        app.on_menu_btn(Btn::BfPick(g1[H]), &ctx, 1.0);
        assert!(app.mtch.as_ref().unwrap().my_pick.is_none(), "a played battlefield can't be picked");
        app.on_menu_btn(Btn::GoFirst(1), &ctx, 1.0);
        assert_eq!(app.mtch.as_ref().unwrap().first, Some(A));
        app.quick_launch(1.0);
        let g2 = ids(&app);
        assert!(g2[H] != g1[H] && g2[A] != g1[A], "both sides play new battlefields");
        assert_eq!(app.g.as_ref().unwrap().first, A);
        // you win game 2: the AI lost, so it chooses (and goes first); game 3 uses the last battlefield
        app.g.as_mut().unwrap().winner = Some(H);
        app.poll_match();
        app.on_btn_for_test(Btn::NextGame, 2.0);
        let m = app.mtch.as_ref().unwrap();
        assert_eq!((m.wins, m.first), ([1, 1], Some(A)));
        let left = m.options(H);
        assert_eq!(left.len(), 1); assert_eq!(m.my_pick, Some(left[0]), "the only one left is picked for you");
        app.quick_launch(2.0);
        let g3 = ids(&app);
        let mut all = vec![g1[H], g2[H], g3[H]]; all.sort(); all.dedup();
        assert_eq!(all.len(), 3, "three games, three different battlefields");
        app.g.as_mut().unwrap().winner = Some(H);
        app.poll_match();
        assert!(app.mtch.as_ref().unwrap().decided());
        app.on_btn_for_test(Btn::NextGame, 3.0);
        assert_eq!(app.mtch.as_ref().unwrap().game_no, 1, "a decided match starts a new one");
    }

    #[test]
    fn sideboarding_is_one_for_one_and_legal() {
        let ctx = egui::Context::default();
        let mut app = App::blank();
        app.meta.on = false; app.format = 1;
        let i = app.library.iter().position(|d| d.meta.is_some() && !d.deck.side.is_empty()).unwrap();
        app.slots[H] = i;
        app.start(0.0);
        app.g.as_mut().unwrap().winner = Some(A);
        app.poll_match();
        app.on_btn_for_test(Btn::NextGame, 1.0);
        assert!(app.screen == Screen::Sideboard);
        let d0 = app.mtch.as_ref().unwrap().decks[H].clone();
        let (out, inn) = (d0.main[0].0, d0.side.iter().find(|x| x.0 != d0.main[0].0).unwrap().0);
        app.on_menu_btn(Btn::SideCard(0, out), &ctx, 1.0);
        app.on_menu_btn(Btn::SideCard(1, inn), &ctx, 1.0);
        let d1 = app.mtch.as_ref().unwrap().decks[H].clone();
        assert_eq!(d1.main_count(), 40); assert!(d1.is_legal());
        assert_eq!(app.mtch.as_ref().unwrap().swaps(H).len(), 2, "one card in, one out");
        assert_eq!(app.library[i].deck, d0, "the library deck stays as registered");
        app.on_menu_btn(Btn::SideReset, &ctx, 1.0);
        assert_eq!(app.mtch.as_ref().unwrap().decks[H], d0);
        app.on_menu_btn(Btn::SideDone, &ctx, 1.0);
        assert!(app.screen == Screen::Setup);
    }

    #[test]
    fn import_save_assign_and_play_an_imported_deck() {
        let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("rb_decks_test_{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        std::env::set_var("RB_DECKS_FILE", &file);
        let ctx = egui::Context::default();
        let mut app = App::blank();
        app.meta.on = false;
        let m = rb_engine::meta::entries().len() + rb_engine::top::entries().len();
        assert_eq!(app.library.len(), 2 + m);
        // a Viktor list exported as a deck code, imported as the AI's deck
        let code = rb_engine::decks::Deck::from_list(&DeckId::Viktor.list()).to_code().unwrap();
        app.on_menu_btn(Btn::Decks, &ctx, 0.0);
        app.on_menu_btn(Btn::Import, &ctx, 0.0);
        let ib = app.import.as_mut().unwrap();
        ib.text = code.clone();
        ib.result = Some(rb_engine::decks::import(&ib.text));
        ib.name = "My Viktor".into();
        app.on_menu_btn(Btn::ImportSave, &ctx, 0.0);
        assert!(app.import.is_none());
        assert_eq!(app.library.len(), 3 + m);
        assert_eq!(app.deck_sel, 2 + m);
        assert!(app.library[2 + m].playable.is_ok(), "{:?}", app.library[2 + m].playable);
        app.on_menu_btn(Btn::Use(1), &ctx, 0.0);
        assert_eq!(app.slots, [0, 2 + m]);
        // persisted and reloaded
        let (lib, warn) = library::load();
        assert!(warn.is_none());
        assert_eq!(lib.len(), 3 + m);
        assert_eq!(lib[2 + m].name, "My Viktor");
        app.start(0.0);
        let g = app.g.as_ref().unwrap();
        assert_eq!(g.players[A].deck_name, "My Viktor");
        assert_eq!(g.players[A].legend.id, Cid::named("Viktor, Herald of the Arcane"));
        // deleting moves the AI back to its starter
        app.screen = Screen::Decks; app.deck_sel = 2 + m;
        app.on_menu_btn(Btn::Delete, &ctx, 0.0);
        assert_eq!(app.library.len(), 2 + m);
        assert_eq!(app.slots, [0, 1]);
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn meta_cycle_stays_locked_until_every_deck_plays() {
        let file = std::env::temp_dir().join(format!("rb_meta_{}.json", std::process::id()));
        std::env::set_var("RB_META_FILE", &file);
        let ctx = egui::Context::default();
        let mut app = App::blank();
        let (ready, n, left) = app.meta_progress();
        assert_eq!(n, rb_engine::meta::entries().len());
        if ready < n {
            assert!(left > 0);
            app.on_menu_btn(Btn::Meta(1), &ctx, 0.0);
            assert!(!app.meta.on, "locked cycle must not turn on");
            app.meta.on = true; // e.g. a stale prefs file
            app.start(0.0);
            assert!(app.g.is_none(), "no game while the cycle is locked");
            assert!(app.meta_next(1).is_none());
        } else {
            app.on_menu_btn(Btn::Meta(1), &ctx, 0.0);
            assert!(app.meta.on);
            let mut last = None;
            for s in 0..(2 * n as u64) {
                let i = app.meta_next(s).unwrap();
                assert_ne!(Some(i), last);
                last = Some(i);
            }
            assert_eq!(library::load_meta().cycle, app.meta.cycle, "bag persisted");
        }
        let _ = std::fs::remove_file(&file);
    }

    fn setup(decks: [DeckId; 2]) -> (App, Game) {
        let mut g = Game::new(decks, ["You", "Opponent"], 11, Some(H));
        g.dispatch(H, Action::Mulligan(vec![])).unwrap(); g.dispatch(A, Action::Mulligan(vec![])).unwrap();
        (App::blank(), g)
    }
    fn give(g: &mut Game, id: Cid) -> u32 { let uid = g.uid(); g.players[H].hand.push(Card { uid, id }); uid }
    fn runes(g: &mut Game, d: Dom, n: usize) { for _ in 0..n { let uid = g.uid(); g.players[H].runes.push(Rune { uid, dom: d, exhausted: false }); } }
    fn unit(g: &mut Game, pi: usize, id: Cid, dest: Dest) -> u32 {
        let uid = g.uid(); let mut u = Unit::new(uid, id, pi); u.exhausted = false;
        match dest { Dest::Base => g.players[pi].base.push(u), Dest::Bf(i) => g.bfs[i].units.push(u) } uid
    }
    #[test] fn click_unit_card_then_base_plays_it() {
        let (mut app, mut g) = setup([DeckId::Jinx, DeckId::Viktor]); runes(&mut g, Dom::Fury, 6); g.bfs[0].ctrl = Some(H);
        let c = give(&mut g, Cid::named("Blazing Scorcher"));
        app.on_hit(&mut g, Hit::Hand(c), 0.0, false);
        assert!(matches!(app.sel, Sel::Card { mode: Mode::Loc, .. }), "two locations → choose");
        app.on_hit(&mut g, Hit::Base, 0.0, false);
        assert!(g.players[H].base.iter().any(|u| u.id == Cid::named("Blazing Scorcher")));
    }
    #[test] fn drag_card_onto_battlefield_plays_it_there() {
        let (mut app, mut g) = setup([DeckId::Jinx, DeckId::Viktor]); runes(&mut g, Dom::Fury, 6); g.bfs[1].ctrl = Some(H);
        let c = give(&mut g, Cid::named("Blazing Scorcher"));
        app.on_hit(&mut g, Hit::Hand(c), 0.0, false);
        app.on_hit(&mut g, Hit::Bf(1), 0.0, true);
        assert!(g.bfs[1].units.iter().any(|u| u.id == Cid::named("Blazing Scorcher")));
    }
    #[test] fn spell_target_click_puts_it_on_the_chain() {
        let (mut app, mut g) = setup([DeckId::Jinx, DeckId::Viktor]); runes(&mut g, Dom::Fury, 4); g.bfs[0].ctrl = Some(A);
        let e = unit(&mut g, A, Cid::named("Eager Apprentice"), Dest::Bf(0)); let c = give(&mut g, Cid::named("Void Seeker"));
        app.on_hit(&mut g, Hit::Hand(c), 0.0, false);
        assert!(matches!(app.sel, Sel::Card { mode: Mode::Tg, .. }));
        app.on_hit(&mut g, Hit::Unit(e), 0.0, false);
        assert_eq!(g.chain.len(), 1);
    }
    #[test] fn select_unit_then_battlefield_moves_and_drag_works() {
        let (mut app, mut g) = setup([DeckId::Jinx, DeckId::Viktor]);
        let u = unit(&mut g, H, Cid::named("Blazing Scorcher"), Dest::Base);
        app.on_hit(&mut g, Hit::Unit(u), 0.0, false);
        assert!(matches!(&app.sel, Sel::Units(v) if v == &vec![u]));
        app.on_hit(&mut g, Hit::Bf(0), 0.0, false);
        assert!(g.showdown.is_some() && g.loc_of(u) == Some(Loc::Bf(0)));
    }
    #[test] fn damage_assignment_modal_flow() {
        let (mut app, mut g) = setup([DeckId::Jinx, DeckId::Viktor]); g.bfs[0].ctrl = Some(A);
        let big = unit(&mut g, A, Cid::named("Blazing Scorcher"), Dest::Bf(0)); let small = unit(&mut g, A, Cid::named("Soaring Scout"), Dest::Bf(0));
        let a = unit(&mut g, H, Cid::named("Blazing Scorcher"), Dest::Base);
        g.dispatch(H, Action::Move { uids: vec![a], dest: Dest::Bf(0) }).unwrap();
        for _ in 0..10 { if g.pending.is_some() { break; } let p = g.priority.unwrap(); g.dispatch(p, Action::Pass).unwrap(); }
        assert!(matches!(g.pending_req(), Some(Req::Assign { p: H, .. })));
        app.on_hit(&mut g, Hit::Pick(big), 0.0, false); // lethal 5 on the big one uses everything
        app.on_hit(&mut g, Hit::Btn(Btn::ADone), 0.0, false);
        assert!(matches!(g.pending_req(), Some(Req::Assign { p: A, .. })), "now the defender assigns");
        let r = g.pending_req().cloned().unwrap(); let ans = ai::ai_choose(&g, &r); g.answer(A, ans).unwrap();
        assert!(g.unit(big).is_none() && g.unit(small).is_some());
        let n = g.log.iter().filter(|l| l.text.starts_with("Combat at")).count();
        assert_eq!(n, 1, "combat summary logged once: {:?}", g.log.iter().rev().take(8).map(|l| l.text.clone()).collect::<Vec<_>>());
    }
    #[test] fn discard_prompt_and_mulligan() {
        let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 3, Some(H));
        let mut app = App::blank();
        let first = g.players[H].hand[0].uid;
        app.on_hit(&mut g, Hit::Pick(first), 0.0, false);
        app.on_hit(&mut g, Hit::Btn(Btn::MullConfirm), 0.0, false);
        assert!(g.mull[H] && !g.players[H].hand.iter().any(|c| c.uid == first));
        g.dispatch(A, Action::Mulligan(vec![])).unwrap();
        runes(&mut g, Dom::Fury, 4);
        let c = give(&mut g, Cid::named("Chemtech Enforcer"));
        app.on_hit(&mut g, Hit::Hand(c), 0.0, false);
        app.on_hit(&mut g, Hit::Btn(Btn::Play), 0.0, false);
        // Chemtech's "discard 1" trigger: pass priority until the prompt shows
        for _ in 0..6 { if g.pending.is_some() { break; } let p = g.priority.unwrap(); g.dispatch(p, Action::Pass).unwrap(); }
        assert!(matches!(g.pending_req(), Some(Req::Discard { .. })));
        let pick = g.players[H].hand[0].uid;
        app.on_hit(&mut g, Hit::Pick(pick), 0.0, false);
        app.on_hit(&mut g, Hit::Btn(Btn::PDone), 0.0, false);
        assert!(g.players[H].trash.iter().any(|x| x.uid == pick));
    }

    // ------------------------------------------------------------------ random-input crash hunt
    /// One real frame of the app (its own `ui()`), headless, with these input events.
    fn ui_frame(app: &mut App, ctx: &egui::Context, size: egui::Vec2, t: f64, events: Vec<egui::Event>) {
        let mut frame = eframe::Frame::_new_kittest();
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(t), events, ..Default::default() };
        let _ = ctx.run_ui(input, |ui| eframe::App::ui(app, ui, &mut frame));
    }
    /// A random point to aim at: usually inside something clickable from the last frame.
    fn aim(app: &App, size: egui::Vec2, r: &mut QRng) -> Pos2 {
        let hits: Vec<&(Rect, Hit, bool)> = { let modal = app.last_hits.iter().any(|h| h.2); app.last_hits.iter().filter(|h| (!modal || h.2) && h.0.is_positive() && h.0.width().is_finite()).collect() };
        if !hits.is_empty() && r.f() < 0.85 { let h = hits[r.below(hits.len())].0; return pos2(h.left() + h.width() * r.f() as f32, h.top() + h.height() * r.f() as f32); }
        pos2(size.x * r.f() as f32, size.y * r.f() as f32)
    }
    fn click_events(p: Pos2, button: egui::PointerButton, pressed: bool) -> Vec<egui::Event> {
        vec![egui::Event::PointerMoved(p), egui::Event::PointerButton { pos: p, button, pressed, modifiers: Default::default() }]
    }
    fn key(k: Key) -> Vec<egui::Event> {
        vec![egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }, egui::Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]
    }
    /// Screen-level invariants that would show as a blank or broken screen.
    fn ui_ok(app: &App) -> Result<(), String> {
        if app.screen == Screen::Game && app.g.is_none() { return Err("game screen without a game".into()); }
        if app.puzzle.is_some() && app.screen != Screen::Game { return Err("a puzzle off the game screen".into()); }
        if app.screen == Screen::Replay && app.viewer.is_none() { return Err("replay screen without a replay".into()); }
        if app.screen == Screen::MetaUpdate && app.meta_view.is_none() { return Err("meta update screen without a proposal".into()); }
        if app.library.iter().any(|d| d.meta.map_or(false, |k| k >= rb_engine::meta::entries().len())) { return Err("a meta deck past the meta".into()); }
        if app.screen == Screen::TopUpdate && app.top_view.is_none() { return Err("top decks screen without a proposal".into()); }
        if app.library.iter().any(|d| d.top.map_or(false, |k| k >= rb_engine::top::entries().len())) { return Err("a top deck past the top decks".into()); }
        if matches!(app.screen, Screen::Setup | Screen::Sideboard) && app.mtch.is_none() { return Err("match screen without a match".into()); }
        if app.screen == Screen::League && app.lg.view != league_ui::View::Hub && app.lg.run.is_none() { return Err("a league screen without a run".into()); }
        if app.mtch.as_ref().map_or(false, |m| m.league.is_some()) && app.lg.run.as_ref().map_or(true, |l| l.current.is_none()) && matches!(app.screen, Screen::Setup) { return Err("a league match with no match in the run".into()); }
        if app.overlay == Some(Btn::Chat) && app.mp.is_none() { return Err("chat open without a friend".into()); }
        if app.slots.iter().any(|&s| s >= app.library.len()) || app.deck_sel >= app.library.len() { return Err(format!("deck slot past the library: slots {:?} sel {} of {}", app.slots, app.deck_sel, app.library.len())); }
        if let Some(m) = &app.mp { if m.my_deck >= app.library.len() { return Err("friend lobby deck past the library".into()); } }
        if app.goldfish.is_some() && (app.mtch.is_some() || app.mp.is_some()) { return Err("a goldfish game inside a match".into()); }
        if let (Some(_), Some(g), Screen::Game) = (&app.goldfish, &app.g, &app.screen) { if g.players[1].name != "Goldfish" { return Err("goldfish flag on a real game".into()); } }
        if app.mp.is_some() && !matches!(app.screen, Screen::Mp | Screen::Setup | Screen::Sideboard | Screen::Game) { return Err(format!("with a friend on {:?}", app.screen)); }
        // (an online table, hosted or joined, names every seat after its player)
        let online_table = app.table.as_ref().map_or(false, |t| t.net.is_some());
        if let (Some(g), Screen::Game) = (&app.g, &app.screen) { if app.mp.is_none() && !online_table && g.players[app.seat].name != "You" { return Err("your seat isn't you".into()); } }
        Ok(())
    }
    /// Random play through the whole app: clicks (mostly on things that are clickable), drags,
    /// right clicks, scrolling, keys, typing and pasting junk, at three window sizes, while the AI
    /// plays its turns. Any panic, or a screen with nothing behind it, fails. QA_UI_STEPS widens it.
    #[test]
    fn random_input_never_breaks_the_app() {
        let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("rb_decks_fuzz_{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        std::env::set_var("RB_DECKS_FILE", &file);
        let steps: usize = std::env::var("QA_UI_STEPS").ok().and_then(|v| v.parse().ok()).unwrap_or(2500);
        let seeds: u64 = std::env::var("QA_UI_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(2);
        let start: u64 = std::env::var("QA_UI_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        let junk = ["", " ", "RB1-", "RB1-!!!!", "3 Gust\n2 Jinx, Loose Cannon", "\u{0}\u{7}\u{1b}[31m", "ﾟ･✿ヾ╲(｡◕‿◕｡)╱✿･ﾟ", "Jinx", "x".repeat(5000).leak(), "OGN-001\nOGN-002", "{\"a\":1}"];
        for seed in start..start + seeds {
            let mut r = QRng(seed * 31337 + 5);
            let ctx = egui::Context::default();
            let mut app = App::blank();
            // odd seeds: a full collection (a real Runes export) and a speed result for every deck
            if seed % 2 == 1 {
                let p = rb_engine::collection::parse(RUNES_EXPORT).unwrap();
                app.coll = Some(collection_ui::Coll { runes: false, owned: p.owned, when: 1 });
                let sp = goldfish_ui::Speed::of(&rb_engine::goldfish::speed_test(&DeckId::Jinx.list(), 6, seed, ai::Level::Easy, 1, &std::sync::atomic::AtomicBool::new(false), &std::sync::atomic::AtomicU32::new(0)));
                for d in &app.library { if let Ok(l) = &d.playable { app.speed.insert(goldfish_ui::key(l), sp.clone()); } }
            }
            let sizes = [vec2(1480.0, 920.0), vec2(1280.0, 720.0), vec2(1024.0, 640.0)];
            let mut size = sizes[0];
            let mut t = 0.0;
            let mut log: Vec<String> = vec![];
            let mut seen: std::collections::BTreeMap<String, u32> = Default::default();
            for step in 0..steps {
                t += 0.25 + r.f() * 0.5;
                if r.f() < 0.01 { size = sizes[r.below(3)]; }
                // every so often, jump somewhere random clicking rarely reaches
                if step % 300 == 150 {
                    if let Some(g) = app.g.take() { app.save_live(&g, t); }
                    // (a jump skips the screens' own ways out: a friend session left hosting would follow it)
                    if app.mp.is_some() { app.mp_leave(); }
                    app.screen = Screen::Menu; ui_frame(&mut app, &ctx, size, t, vec![]);
                    let which = r.below(20);
                    log.push(format!("{step} jump to scene {which}"));
                    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match which {
                        0 => { app.meta.on = false; app.format = 0; app.start(t) }
                        1 => { app.meta.on = false; app.format = 1; app.start(t) }
                        2 => app.scene_assign(),
                        3 => app.scene_baron(true),
                        4 => app.scene_neeko(),
                        5 => { app.meta.on = false; app.scene_match("sideboard") }
                        6 => { app.meta.on = false; app.scene_match("setup_bo3") }
                        7 => { let i = r.below(app.library.len()); app.start_goldfish(i, r.f() < 0.5, t) }
                        9 => { app.screen = Screen::Decks; app.open_collection(); if let Some(b) = app.coll_box.as_mut() { b.text = RUNES_EXPORT.to_string(); } }
                        8 => { app.screen = Screen::MetaUpdate; app.meta_view = Some(meta_ui::MetaView { pinned: true, ..meta_ui::MetaView::build(&meta_ui::sample_lists(), 1) }); }
                        10 => { app.screen = Screen::TopUpdate; app.top_view = Some(top_ui::sample()); }
                        12 => { app.open_table(t); if let Some(tb) = app.table.as_mut() { let m = rb_engine::game::Mode::MULTI[r.below(3)]; let y = tb.seats[0].lib; tb.set_mode(m, &app.library, y, r.below(1000) as u64); } }
                        13 => app.scene_table("table_ffa3"),
                        14 => app.scene_table("table_2v2"),
                        15 => app.scene_league(["league_new", "league_packs", "league_build", "league_hub", "league_prize", "league_over"][r.below(6)]),
                        16 => app.scene_league("league_setup"),
                        17 => app.open_puzzles(),
                        18 => { let d = puzzle_ui::today() - r.below(6) as i64; if let Some(p) = rb_engine::puzzle::daily(d) { app.start_puzzle(p, Some(d), None, t) } }
                        19 => { app.on_puzzle_btn(Btn::PzLevel(r.below(3) as u8), t); app.on_puzzle_btn(Btn::PzEndless, t) }
                        _ => app.scene_theory("theory_results"),
                    }));
                    if let Err(e) = res { let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default(); panic!("seed {seed} step {step}: scene {which} panicked: {msg}"); }
                    app.last_change = 0.0;
                }
                let roll = r.f();
                let p = aim(&app, size, &mut r);
                let what = if roll < 0.62 { "click" } else if roll < 0.70 { "drag" } else if roll < 0.74 { "right" } else if roll < 0.80 { "scroll" } else if roll < 0.88 { "key" } else if roll < 0.93 { "type" } else if roll < 0.96 { "paste" } else { "wait" };
                log.push(format!("{step} {:?} {what} at {:.0},{:.0} hover {:?}", app.screen, p.x, p.y, app.cur_hover));
                if log.len() > 25 { log.remove(0); }
                let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    match what {
                        "click" => { ui_frame(&mut app, &ctx, size, t, click_events(p, egui::PointerButton::Primary, true)); ui_frame(&mut app, &ctx, size, t + 0.05, click_events(p, egui::PointerButton::Primary, false)); }
                        "drag" => { let q = aim(&app, size, &mut r); ui_frame(&mut app, &ctx, size, t, click_events(p, egui::PointerButton::Primary, true)); ui_frame(&mut app, &ctx, size, t + 0.1, vec![egui::Event::PointerMoved(pos2((p.x + q.x) / 2.0, (p.y + q.y) / 2.0))]); ui_frame(&mut app, &ctx, size, t + 0.2, vec![egui::Event::PointerMoved(q)]); ui_frame(&mut app, &ctx, size, t + 0.3, click_events(q, egui::PointerButton::Primary, false)); }
                        "right" => { ui_frame(&mut app, &ctx, size, t, click_events(p, egui::PointerButton::Secondary, true)); ui_frame(&mut app, &ctx, size, t + 0.05, click_events(p, egui::PointerButton::Secondary, false)); }
                        "scroll" => ui_frame(&mut app, &ctx, size, t, vec![egui::Event::PointerMoved(p), egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, (r.f() as f32 - 0.5) * 2000.0), modifiers: Default::default(), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel }]),
                        "key" => { let k = [Key::Escape, Key::Space, Key::Enter, Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown, Key::Home, Key::End, Key::PageUp, Key::PageDown, Key::Backspace, Key::Tab][r.below(13)]; ui_frame(&mut app, &ctx, size, t, key(k)); }
                        "type" => ui_frame(&mut app, &ctx, size, t, vec![egui::Event::Text(junk[r.below(junk.len())].chars().take(300).collect())]),
                        "paste" => ui_frame(&mut app, &ctx, size, t, vec![egui::Event::Paste(junk[r.below(junk.len())].to_string())]),
                        _ => { for k in 0..4 { ui_frame(&mut app, &ctx, size, t + k as f64 * 0.3, vec![]); } t += 1.2; }
                    }
                }));
                if let Err(e) = res {
                    let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                    panic!("seed {seed} step {step}: panic: {msg}\nlast actions:\n{}", log.join("\n"));
                }
                if let Err(e) = ui_ok(&app) { panic!("seed {seed} step {step}: {e} (mtch {} mp {} screen {:?})\nlast actions:\n{}", app.mtch.is_some(), app.mp.is_some(), app.screen, log.join("\n")); }
                let k = format!("{:?}{}{}{}", app.screen, match (app.overlay, app.import.is_some()) { (Some(o), _) => format!("+{o:?}"), (_, true) => "+import".into(), _ => String::new() },
                    if app.coll_box.is_some() { "+collection" } else { "" }, if app.goldfish.is_some() && app.screen == Screen::Game { "(goldfish)" } else if app.speed_job.is_some() { "(speed test)" } else { "" });
                *seen.entry(k).or_insert(0) += 1;
                // keep it moving: a stuck background job or a finished game shouldn't park the run
                if app.thinking.is_some() { std::thread::sleep(std::time::Duration::from_millis(2)); }
            }
            if let Some(sh) = app.theory.as_ref().and_then(|t| t.job.as_ref()) { sh.stop.store(true, std::sync::atomic::Ordering::Relaxed); }
            if let Some(j) = &app.speed_job { j.stop.store(true, std::sync::atomic::Ordering::Relaxed); }
            // an approved meta update is global: put the bundled one back for the other tests
            rb_engine::meta::uninstall(); let _ = std::fs::remove_file(meta_ui::path());
            rb_engine::top::uninstall(); let _ = std::fs::remove_file(top_ui::path());
            eprintln!("seed {seed}: {steps} steps, ended on {:?}; visited {:?}", app.screen, seen);
        }
    }

    /// Every screen at every size, checked for tap targets that overlap, are too small for a finger,
    /// or sit outside the screen. `cargo test --release -p riftbound --lib -- --ignored layout_audit --nocapture`
    /// prints what it finds (AUDIT_ALL=1 lists every screen, not just the ones with findings).
    #[test] #[ignore]
    fn layout_audit() {
        let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("rb_decks_audit_{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        std::env::set_var("RB_DECKS_FILE", &file);
        // (name, size, insets l r t b, phone)
        let sizes: [(&str, egui::Vec2, [f32; 4], bool); 10] = [
            ("1480x920", vec2(1480.0, 920.0), [0.0; 4], false), ("1280x720", vec2(1280.0, 720.0), [0.0; 4], false), ("1120x740", vec2(1120.0, 740.0), [0.0; 4], false), ("1024x640", vec2(1024.0, 640.0), [0.0; 4], false),
            ("393x852", vec2(393.0, 852.0), [0.0, 0.0, 59.0, 34.0], true), ("852x393", vec2(852.0, 393.0), [59.0, 59.0, 0.0, 21.0], true),
            ("375x667", vec2(375.0, 667.0), [0.0, 0.0, 20.0, 0.0], true), ("667x375", vec2(667.0, 375.0), [0.0; 4], true),
            ("440x956", vec2(440.0, 956.0), [0.0, 0.0, 62.0, 34.0], true), ("956x440", vec2(956.0, 440.0), [62.0, 62.0, 0.0, 21.0], true),
        ];
        type Scene = fn(&mut App);
        let scenes: Vec<(&str, Scene)> = vec![
            ("menu", |a| { a.screen = Screen::Menu; }),
            ("puzzles", |a| a.open_puzzles()),
            ("puzzle", |a| { let t = puzzle_ui::today(); if let Some(p) = rb_engine::puzzle::daily(t) { a.start_puzzle(p, Some(t), None, 0.0); } }),
            ("puzzle_solved", |a| { let t = puzzle_ui::today(); if let Some(p) = rb_engine::puzzle::daily(t) { a.start_puzzle(p, Some(t), None, 0.0); let sol = p.solution.clone(); if let Some(g) = a.g.as_mut() { for i in &sol { let _ = rb_engine::puzzle::apply(g, i); } } } }),
            ("decks", |a| { a.screen = Screen::Decks; }),
            ("deck_open", |a| { a.screen = Screen::Decks; a.ph.deck_open = true; }),
            ("import", |a| { a.screen = Screen::Decks; a.import = Some(ImportBox { text: "3 Gust\n2 Jinx, Loose Cannon".into(), name: String::new(), parsed_for: String::new(), result: None }); }),
            ("collection", |a| { a.screen = Screen::Decks; a.open_collection(); if let Some(b) = a.coll_box.as_mut() { b.text = RUNES_EXPORT.to_string(); } }),
            ("builder", |a| { let i = a.library.iter().position(|d| d.meta.is_some()).unwrap_or(0); a.open_builder(Some(i)); }),
            ("builder_tab1", |a| { let i = a.library.iter().position(|d| d.meta.is_some()).unwrap_or(0); a.open_builder(Some(i)); a.ph.sub = 1; }),
            ("builder_tab2", |a| { let i = a.library.iter().position(|d| d.meta.is_some()).unwrap_or(0); a.open_builder(Some(i)); a.ph.sub = 2; }),
            ("league_new", |a| a.scene_league("league_new")),
            ("league_hub", |a| a.scene_league("league_hub")),
            ("league_build", |a| a.scene_league("league_build")),
            ("league_prize", |a| a.scene_league("league_prize")),
            ("league_over", |a| a.scene_league("league_over")),
            ("league_pack", |a| a.scene_league("league_pack")),
            ("league_pack_done", |a| a.scene_league("league_pack_done")),
            ("league_setup", |a| a.scene_league("league_setup")),
            ("theory_legends", |a| a.scene_theory("theory_legends")),
            ("theory_cards", |a| a.scene_theory("theory_cards")),
            ("theory_start", |a| a.scene_theory("theory_start")),
            ("replays", |a| a.open_replays()),
            ("stats", |a| a.open_stats()),
            ("friend", |a| a.open_mp()),
            ("table", |a| a.scene_table("table")),
            ("table_duo", |a| a.scene_table("table_duo")),
            ("table_ffa3", |a| a.scene_table("table_ffa3")),
            ("table_2v2", |a| a.scene_table("table_2v2")),
            ("setup", |a| { a.meta.on = false; a.scene_match("setup"); }),
            ("setup_bo3", |a| { a.meta.on = false; a.scene_match("setup_bo3"); }),
            ("sideboard", |a| { a.meta.on = false; a.scene_match("sideboard"); }),
            ("meta_update", |a| { a.screen = Screen::MetaUpdate; a.meta_view = Some(meta_ui::MetaView { pinned: true, ..meta_ui::MetaView::build(&meta_ui::sample_lists(), 1) }); }),
            ("top_update", |a| { a.screen = Screen::TopUpdate; a.top_view = Some(top_ui::sample()); }),
            ("game", |a| { a.meta.on = false; a.format = 0; a.start(0.0); }),
            ("assign", |a| a.scene_assign()),
            ("baron", |a| a.scene_baron(false)),
            ("pick", |a| a.scene_baron(true)),
            ("neeko", |a| a.scene_neeko()),
            ("prompt_board", |a| a.scene_prompt("prompt_board")),
            ("prompt_mulligan", |a| a.scene_prompt("prompt_mulligan")),
            ("prompt_unit", |a| a.scene_prompt("prompt_unit")),
            ("log", |a| { a.scene_assign(); if let Some(g) = a.g.as_mut() { g.pending = None; } a.overlay = Some(Btn::Log); }),
            ("rules", |a| { a.scene_assign(); if let Some(g) = a.g.as_mut() { g.pending = None; } a.overlay = Some(Btn::Help); }),
            ("over", |a| { a.scene_assign(); if let Some(g) = a.g.as_mut() { g.pending = None; g.winner = Some(0); g.win_reason = "Reached 8 points".into(); } }),
            ("drawer", |a| { a.scene_assign(); if let Some(g) = a.g.as_mut() { g.pending = None; } a.ph.drawer = true; }),
            ("goldfish", |a| a.start_goldfish(0, true, 0.0)),
            ("more_sheet", |a| { a.screen = Screen::Menu; a.ph.more = true; }),
            ("home_sheet", |a| { a.screen = Screen::Menu; a.ph.sheet = 4; }),
            ("board", |a| a.scene_board()),
        ];
        let all = std::env::var("AUDIT_ALL").is_ok();
        let only = std::env::var("AUDIT_ONLY").ok();
        let mut found = 0;
        for (sname, scene) in &scenes {
            if only.as_deref().map_or(false, |o| !sname.contains(o)) { continue; }
            for (zname, size, m, phone_size) in &sizes {
                let ctx = egui::Context::default();
                let mut app = App::blank();
                phone::set_touch(*phone_size);
                let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| scene(&mut app)));
                if res.is_err() { println!("{sname} @ {zname}: the scene panicked"); found += 1; continue; }
                let frame = |app: &mut App, t: f64| {
                    let mut f = eframe::Frame::_new_kittest();
                    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, *size)), time: Some(t), safe_area_insets: Some(egui::SafeAreaInsets(egui::epaint::MarginF32 { left: m[0], right: m[1], top: m[2], bottom: m[3] })), ..Default::default() };
                    let _ = ctx.run_ui(input, |ui| eframe::App::ui(app, ui, &mut f));
                };
                for k in 0..4 { frame(&mut app, 0.5 + k as f64 * 0.4); }
                let win = Rect::from_min_size(Pos2::ZERO, *size);
                let safe = Rect::from_min_max(pos2(m[0], m[2]), pos2(size.x - m[1], size.y - m[3]));
                let modal = app.last_hits.iter().any(|h| h.2);
                let hits: Vec<(Rect, Hit)> = app.last_hits.iter().filter(|h| (!modal || h.2) && h.0.is_positive() && h.0.width().is_finite()).map(|h| (h.0, h.1)).collect();
                let mut notes: Vec<String> = vec![];
                for (i, (r, h)) in hits.iter().enumerate() {
                    let Hit::Btn(b) = h else { continue };
                    if *phone_size && (r.height() < 30.0 || r.width() < 30.0) { notes.push(format!("small {:?} {:.0}x{:.0} at {:.0},{:.0}", b, r.width(), r.height(), r.min.x, r.min.y)); }
                    let bound = if *phone_size { safe } else { win };
                    if !bound.expand(2.0).contains_rect(*r) { notes.push(format!("outside {:?} at {:?}", b, r)); }
                    for (r2, h2) in hits.iter().skip(i + 1) {
                        let Hit::Btn(b2) = h2 else { continue };
                        if b == b2 { continue; }
                        let x = r.intersect(*r2);
                        if x.is_positive() && x.area() > 0.2 * r.area().min(r2.area()) { notes.push(format!("overlap {:?} {:?} / {:?} {:?}", b, r, b2, r2)); }
                    }
                }
                let _ = &app.screen;
                notes.sort(); notes.dedup();
                if !notes.is_empty() || all { println!("{sname} @ {zname} ({:?}, {} hits){}", app.screen, hits.len(), if notes.is_empty() { " ok" } else { ":" }); }
                for n in notes.iter().take(12) { println!("    {n}"); found += 1; }
                if notes.len() > 12 { println!("    ... {} more", notes.len() - 12); found += notes.len() - 12; }
                if let Some(sh) = app.theory.as_ref().and_then(|t| t.job.as_ref()) { sh.stop.store(true, std::sync::atomic::Ordering::Relaxed); }
            }
        }
        rb_engine::meta::uninstall(); let _ = std::fs::remove_file(meta_ui::path());
        rb_engine::top::uninstall(); let _ = std::fs::remove_file(top_ui::path());
        println!("layout audit: {found} findings");
    }

    /// A section's page on a phone (no dialog open) holds back none of its own taps or the tab bar's:
    /// nothing on it may register as a dialog control.
    #[test]
    fn phone_pages_never_block_the_tab_bar() {
        let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("rb_decks_pages_{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        std::env::set_var("RB_DECKS_FILE", &file);
        type Scene = fn(&mut App);
        let pages: Vec<(&str, Scene)> = vec![
            ("menu", |a| { a.screen = Screen::Menu; }), ("puzzles", |a| a.open_puzzles()), ("decks", |a| { a.screen = Screen::Decks; }),
            ("league", |a| a.scene_league("league_new")), ("theory", |a| a.scene_theory("theory_legends")), ("replays", |a| a.open_replays()),
            ("stats", |a| a.open_stats()), ("friend", |a| a.open_mp()),
        ];
        for (size, m) in [(vec2(393.0, 852.0), [0.0, 0.0, 59.0, 34.0]), (vec2(852.0, 393.0), [59.0, 59.0, 0.0, 21.0])] {
            for (name, scene) in &pages {
                let ctx = egui::Context::default();
                let mut app = App::blank();
                phone::set_touch(true);
                scene(&mut app);
                for k in 0..3 {
                    let mut f = eframe::Frame::_new_kittest();
                    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(0.5 + k as f64 * 0.4), safe_area_insets: Some(egui::SafeAreaInsets(egui::epaint::MarginF32 { left: m[0], right: m[1], top: m[2], bottom: m[3] })), ..Default::default() };
                    let _ = ctx.run_ui(input, |ui| eframe::App::ui(&mut app, ui, &mut f));
                }
                let modal: Vec<_> = app.last_hits.iter().filter(|h| h.2).map(|h| h.1).collect();
                assert!(modal.is_empty(), "{name} at {size:?}: {modal:?} would hold back the page's taps");
                assert!(app.last_hits.iter().any(|h| matches!(h.1, Hit::Btn(Btn::Nav(_)))), "{name} at {size:?}: no tab bar");
            }
        }
        phone::set_touch(false);
        let _ = std::fs::remove_file(&file);
    }

    /// The phone layouts under fingers: taps, holds, swipes and turning the phone, at iPhone sizes
    /// upright and sideways with the notch and home bar insets, on every screen the jumps reach.
    #[test]
    fn random_touch_on_a_phone_never_breaks() {
        let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("rb_decks_fuzz_ph_{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        std::env::set_var("RB_DECKS_FILE", &file);
        let steps: usize = std::env::var("QA_UI_STEPS").ok().and_then(|v| v.parse().ok()).unwrap_or(2500);
        let seeds: u64 = std::env::var("QA_UI_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(2);
        let start: u64 = std::env::var("QA_UI_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        // (size, insets: left, right, top, bottom)
        let sizes = [(vec2(393.0, 852.0), [0.0, 0.0, 59.0, 34.0]), (vec2(852.0, 393.0), [59.0, 59.0, 0.0, 21.0]), (vec2(375.0, 667.0), [0.0, 0.0, 20.0, 0.0]), (vec2(667.0, 375.0), [0.0, 0.0, 0.0, 0.0]), (vec2(440.0, 956.0), [0.0, 0.0, 62.0, 34.0]), (vec2(956.0, 440.0), [62.0, 62.0, 0.0, 21.0])];
        let frame = |app: &mut App, ctx: &egui::Context, k: usize, t: f64, events: Vec<egui::Event>| {
            let (size, m) = sizes[k];
            let mut f = eframe::Frame::_new_kittest();
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(t), events, safe_area_insets: Some(egui::SafeAreaInsets(egui::epaint::MarginF32 { left: m[0], right: m[1], top: m[2], bottom: m[3] })), ..Default::default() };
            let _ = ctx.run_ui(input, |ui| eframe::App::ui(app, ui, &mut f));
        };
        let touch = |p: Pos2, phase: egui::TouchPhase| -> Vec<egui::Event> {
            let mut v = vec![egui::Event::Touch { device_id: egui::TouchDeviceId(0), id: egui::TouchId(0), phase, pos: p, force: None }];
            match phase {
                egui::TouchPhase::Start => { v.push(egui::Event::PointerMoved(p)); v.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }); }
                egui::TouchPhase::Move => v.push(egui::Event::PointerMoved(p)),
                _ => { v.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }); v.push(egui::Event::PointerGone); }
            }
            v
        };
        let junk = ["", "RB1-", "3 Gust\n2 Jinx, Loose Cannon", "ﾟ･✿ヾ╲(｡◕‿◕｡)╱✿･ﾟ", "x".repeat(3000).leak(), "OGN-001\nOGN-002"];
        for seed in start..start + seeds {
            let mut r = QRng(seed * 7919 + 3);
            let ctx = egui::Context::default();
            let mut app = App::blank();
            phone::set_touch(true);
            let mut k = r.below(sizes.len());
            let mut t = 0.0;
            let mut log: Vec<String> = vec![];
            let mut on_mp = 0;
            let mut seen: std::collections::BTreeMap<String, u32> = Default::default();
            for step in 0..steps {
                t += 0.25 + r.f() * 0.5;
                // a friend session waiting for someone who never comes: leave after a while
                on_mp = if app.screen == Screen::Mp { on_mp + 1 } else { 0 };
                if on_mp > 40 { app.mp_leave(); app.screen = Screen::Menu; on_mp = 0; }
                if step % 150 == 75 {
                    if let Some(g) = app.g.take() { app.save_live(&g, t); }
                    if app.mp.is_some() { app.mp_leave(); }
                    app.screen = Screen::Menu; frame(&mut app, &ctx, k, t, vec![]);
                    let which = r.below(18);
                    log.push(format!("{step} jump to scene {which}"));
                    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match which {
                        0 => { app.meta.on = false; app.format = 0; app.start(t) }
                        1 => app.scene_assign(),
                        2 => { app.meta.on = false; app.scene_match("sideboard") }
                        3 => { app.meta.on = false; app.scene_match("setup_bo3") }
                        4 => { let i = r.below(app.library.len()); app.start_goldfish(i, r.f() < 0.5, t) }
                        5 => { app.screen = Screen::Decks; app.open_collection(); if let Some(b) = app.coll_box.as_mut() { b.text = RUNES_EXPORT.to_string(); } }
                        6 => { app.screen = Screen::MetaUpdate; app.meta_view = Some(meta_ui::MetaView { pinned: true, ..meta_ui::MetaView::build(&meta_ui::sample_lists(), 1) }); }
                        7 => { app.screen = Screen::TopUpdate; app.top_view = Some(top_ui::sample()); }
                        8 => app.scene_table(["table_ffa3", "table_2v2", "table_ffa4"][r.below(3)]),
                        9 => app.scene_league(["league_new", "league_packs", "league_build", "league_hub", "league_prize", "league_over"][r.below(6)]),
                        10 => { let i = r.below(app.library.len()); app.open_builder(Some(i)); }
                        11 => { app.screen = Screen::Decks; app.import = Some(ImportBox { text: junk[r.below(junk.len())].to_string(), name: String::new(), parsed_for: String::new(), result: None }); }
                        12 => app.scene_theory(["theory_legends", "theory_cards", "theory_start"][r.below(3)]),
                        13 => { app.open_mp(); }
                        15 => app.open_puzzles(),
                        16 => { let d = puzzle_ui::today() - r.below(6) as i64; if let Some(p) = rb_engine::puzzle::daily(d) { app.start_puzzle(p, Some(d), None, t) } }
                        17 => { app.on_puzzle_btn(Btn::PzLevel(r.below(3) as u8), t); app.on_puzzle_btn(Btn::PzEndless, t) }
                        _ => app.scene_theory("theory_results"),
                    }));
                    if let Err(e) = res { let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default(); panic!("seed {seed} step {step}: scene {which} panicked: {msg}"); }
                    app.last_change = 0.0;
                }
                let roll = r.f();
                let size = sizes[k].0;
                let p = aim(&app, size, &mut r);
                let what = if roll < 0.60 { "tap" } else if roll < 0.70 { "hold" } else if roll < 0.82 { "swipe" } else if roll < 0.85 { "turn" } else if roll < 0.88 { "type" } else if roll < 0.92 { "paste" } else { "wait" };
                log.push(format!("{step} {:?} {:?} {what} at {:.0},{:.0} hover {:?}", app.screen, app.form, p.x, p.y, app.cur_hover));
                if log.len() > 25 { log.remove(0); }
                let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    match what {
                        "tap" => { frame(&mut app, &ctx, k, t, touch(p, egui::TouchPhase::Start)); frame(&mut app, &ctx, k, t + 0.08, touch(p, egui::TouchPhase::End)); }
                        "hold" => { frame(&mut app, &ctx, k, t, touch(p, egui::TouchPhase::Start)); for j in 1..4 { frame(&mut app, &ctx, k, t + j as f64 * 0.25, vec![]); } frame(&mut app, &ctx, k, t + 1.0, touch(p, egui::TouchPhase::End)); }
                        "swipe" => {
                            let d = vec2((r.f() as f32 - 0.5) * 300.0, (r.f() as f32 - 0.5) * 900.0);
                            frame(&mut app, &ctx, k, t, touch(p, egui::TouchPhase::Start));
                            for j in 1..=5 { frame(&mut app, &ctx, k, t + j as f64 * 0.03, touch(p + d * (j as f32 / 5.0), egui::TouchPhase::Move)); }
                            frame(&mut app, &ctx, k, t + 0.2, touch(p + d, egui::TouchPhase::End));
                            for j in 0..3 { frame(&mut app, &ctx, k, t + 0.25 + j as f64 * 0.05, vec![]); }
                        }
                        "turn" => { k = (k + 1 + r.below(sizes.len() - 1)) % sizes.len(); frame(&mut app, &ctx, k, t, vec![]); }
                        "type" => frame(&mut app, &ctx, k, t, vec![egui::Event::Text(junk[r.below(junk.len())].chars().take(300).collect())]),
                        "paste" => { std::env::set_var("RB_FAKE_CLIPBOARD", junk[r.below(junk.len())]); frame(&mut app, &ctx, k, t, vec![]); }
                        _ => { for j in 0..4 { frame(&mut app, &ctx, k, t + j as f64 * 0.3, vec![]); } t += 1.2; }
                    }
                }));
                if let Err(e) = res {
                    let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                    panic!("seed {seed} step {step}: panic: {msg}\nlast actions:\n{}", log.join("\n"));
                }
                if let Err(e) = ui_ok(&app) { panic!("seed {seed} step {step}: {e} (screen {:?})\nlast actions:\n{}", app.screen, log.join("\n")); }
                if !app.form.phone() { panic!("seed {seed} step {step}: a phone-sized window drew the desktop layout"); }
                // every tap target on a phone screen stays inside the window
                let win = Rect::from_min_size(Pos2::ZERO, sizes[k].0);
                if let Some(h) = app.last_hits.iter().find(|h| h.0.is_positive() && h.0.width().is_finite() && !h.0.intersects(win)) { panic!("seed {seed} step {step}: {:?} on {:?} is off screen at {:?}", h.1, app.screen, h.0); }
                let key = format!("{:?}/{:?}{}", app.screen, app.form, match app.overlay { Some(o) => format!("+{o:?}"), None => String::new() });
                *seen.entry(key).or_insert(0) += 1;
                if app.thinking.is_some() { std::thread::sleep(std::time::Duration::from_millis(2)); }
            }
            if let Some(sh) = app.theory.as_ref().and_then(|t| t.job.as_ref()) { sh.stop.store(true, std::sync::atomic::Ordering::Relaxed); }
            if let Some(j) = &app.speed_job { j.stop.store(true, std::sync::atomic::Ordering::Relaxed); }
            rb_engine::meta::uninstall(); let _ = std::fs::remove_file(meta_ui::path());
            rb_engine::top::uninstall(); let _ = std::fs::remove_file(top_ui::path());
            eprintln!("seed {seed}: {steps} steps, ended on {:?}; visited {:?}", app.screen, seen);
        }
        std::env::remove_var("RB_FAKE_CLIPBOARD");
    }

    /// The same random input on two apps playing each other over the simulated network (drops
    /// included), mixed with real moves so games get somewhere: Concede, Leave, chat, sideboarding,
    /// Back to lobby and the rest get hit at every stage. If someone leaves, a new pair starts.
    #[test]
    fn random_input_with_a_friend_never_breaks() {
        let _lock = DECKS_FILE.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("rb_decks_fuzz2_{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        std::env::set_var("RB_DECKS_FILE", &file);
        let steps: usize = std::env::var("QA_UI_STEPS").ok().and_then(|v| v.parse().ok()).unwrap_or(2500);
        let seeds: u64 = std::env::var("QA_UI_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(2);
        let start: u64 = std::env::var("QA_UI_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        let size = vec2(1480.0, 920.0);
        for seed in start..start + seeds {
            let mut r = QRng(seed * 7717 + 3);
            mp_ui::TEST_SEEDS.with(|c| c.set(seed * 31 + 7));
            let fresh = || { let (la, lb, net) = crate::link::Link::sim(["Host", "Guest"]); let (mut a, mut b) = (App::blank(), App::blank()); a.mp_with(la, true); b.mp_with(lb, false); a.open_mp(); b.open_mp(); (a, b, net) };
            let (mut a, mut b, mut net) = fresh();
            let (ca, cb) = (egui::Context::default(), egui::Context::default());
            let (mut t, mut tick) = (0.0, 0u64);
            let mut log: Vec<String> = vec![];
            let mut seen: std::collections::BTreeMap<String, u32> = Default::default();
            let mut gone = 0;
            for step in 0..steps {
                t += 0.3; tick += 1;
                net.step(tick, || r.next() % 3);
                if net.up && r.f() < 0.004 { net.cut(); } else if !net.up && r.f() < 0.05 { net.restore(); }
                let side = r.below(2);
                let roll = r.f();
                let xr = if side == 0 { &a } else { &b };
                let p = aim(xr, size, &mut r);
                let what = if roll < 0.35 { "move" } else if roll < 0.85 { "click" } else if roll < 0.9 { "key" } else if roll < 0.95 { "type" } else { "wait" };
                log.push(format!("{step} seat {side} {:?} {what} hover {:?}", xr.screen, xr.cur_hover));
                let (k1, k2) = (r.below(4), r.below(4));
                if log.len() > 25 { log.remove(0); }
                let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let ((x, ctx), (y, cy)) = if side == 0 { ((&mut a, &ca), (&mut b, &cb)) } else { ((&mut b, &cb), (&mut a, &ca)) };
                    match what {
                        "move" => { friend_frame(x, t); ui_frame(x, ctx, size, t, vec![]); }
                        "click" => { ui_frame(x, ctx, size, t, click_events(p, egui::PointerButton::Primary, true)); ui_frame(x, ctx, size, t + 0.05, click_events(p, egui::PointerButton::Primary, false)); }
                        "key" => { let k = [Key::Escape, Key::Space, Key::Enter, Key::Backspace][k1]; ui_frame(x, ctx, size, t, key(k)); }
                        "type" => ui_frame(x, ctx, size, t, vec![egui::Event::Text(["gg", "", "\u{7}", "x".repeat(400).as_str()][k2].to_string())]),
                        _ => ui_frame(x, ctx, size, t, vec![]),
                    }
                    // the other app keeps drawing and hearing the network too
                    ui_frame(y, cy, size, t + 0.1, vec![]);
                }));
                if let Err(e) = res {
                    let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                    panic!("seed {seed} step {step}: panic: {msg}\nlast actions:\n{}", log.join("\n"));
                }
                for (k, x) in [&a, &b].into_iter().enumerate() {
                    if let Err(e) = ui_ok(x) { panic!("seed {seed} step {step}: seat {k}: {e}\nlast actions:\n{}", log.join("\n")); }
                    *seen.entry(format!("{k}:{:?}{}", x.screen, if x.overlay == Some(Btn::Chat) { "+chat" } else { "" })).or_insert(0) += 1;
                }
                // someone left: start a new pair after a while
                if a.mp.is_none() || b.mp.is_none() { gone += 1; if gone > 40 { let n = fresh(); a = n.0; b = n.1; net = n.2; gone = 0; } }
            }
            eprintln!("seed {seed}: {steps} steps; visited {seen:?}");
        }
    }

    // ------------------------------------------------------------------ playing a friend
    /// One frame of one player: the network, the match, and in a game the AI picking this seat's move.
    fn friend_frame(app: &mut App, now: f64) {
        app.poll_mp(now);
        app.poll_match();
        app.poll_live(now);
        if app.screen != Screen::Game { return; }
        let Some(mut g) = app.g.take() else { return };
        let (you, _) = app.seats();
        // a player who left the friend can be in a goldfish game: nothing to drive here
        let Some(mp) = app.mp.as_ref() else { app.g = Some(g); return };
        if g.winner.is_none() && mp.connected && !mp.awaiting {
            if let Some(i) = mp_ui::auto_input(&g, you) { if app.submit(&mut g, i).is_ok() { app.changed(&mut g, now); } }
        }
        app.g = Some(g);
    }
    fn run_until(a: &mut App, b: &mut App, now: &mut f64, what: &str, done: impl Fn(&App, &App) -> bool) {
        let t0 = std::time::Instant::now();
        while !done(a, b) {
            *now += 0.05;
            friend_frame(a, *now); friend_frame(b, *now);
            std::thread::sleep(std::time::Duration::from_micros(30));
            if t0.elapsed().as_secs() > 25 {
                let st = |x: &App| format!("{:?} turn {:?} inputs {:?} winner {:?}", x.screen, x.g.as_ref().map(|g| g.turn_num), x.g.as_ref().map(|g| g.rec.inputs().len()), x.g.as_ref().and_then(|g| g.winner));
                panic!("timed out waiting for {what}: host {} · guest {}", st(a), st(b));
            }
        }
    }
    fn in_game(x: &App) -> bool { x.screen == Screen::Game && x.g.is_some() }
    fn over(x: &App) -> bool { in_game(x) && x.g.as_ref().unwrap().winner.is_some() }
    fn moves(x: &App) -> usize { x.g.as_ref().map_or(0, |g| g.rec.inputs().len()) }
    /// Both copies of the finished game agree move for move and on the position.
    fn same_game(a: &App, b: &App) {
        let (ga, gb) = (a.g.as_ref().unwrap(), b.g.as_ref().unwrap());
        assert_eq!(ga.winner, gb.winner);
        assert_eq!(ga.rec.inputs().len(), gb.rec.inputs().len());
        assert!(ga.rec.inputs().iter().zip(gb.rec.inputs()).all(|(x, y)| format!("{x:?}") == format!("{y:?}")), "the same moves in the same order");
        assert_eq!(ga.state_hash(), gb.state_hash(), "the same position");
    }
    fn pick_and_ready(x: &mut App, ctx: &egui::Context, now: f64) {
        x.on_menu_btn(Btn::BfRandom, ctx, now);
        x.on_menu_btn(Btn::SetupStart, ctx, now);
    }
    fn deck_eq(x: &rb_engine::decks::Deck, y: &rb_engine::decks::Deck) -> bool {
        let s = |v: &Vec<(usize, u32)>| { let mut v = v.clone(); v.sort(); v };
        s(&x.main) == s(&y.main) && s(&x.side) == s(&y.side) && x.legend == y.legend && x.champion == y.champion && x.bfs == y.bfs && s(&x.runes) == s(&y.runes)
    }

    struct QRng(u64);
    impl QRng {
        fn next(&mut self) -> u64 { self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15); let mut z = self.0; z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9); z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB); z ^ (z >> 31) }
        fn f(&mut self) -> f64 { (self.next() >> 11) as f64 / (1u64 << 53) as f64 }
        fn below(&mut self, n: usize) -> usize { (self.next() % n.max(1) as u64) as usize }
    }
    /// One player on the lobby and match screens, clicking at a random pace. Returns true when it
    /// just went back to the lobby after a finished match.
    fn chaos_ui(x: &mut App, ctx: &egui::Context, now: f64, r: &mut QRng) -> bool {
        let Some(mp) = x.mp.as_ref() else { return false };
        if !mp.connected || r.f() > 0.12 { return false; }
        let (host, ready, sent) = (mp.host, mp.my_ready, mp.sent_for);
        let (you, foe) = x.seats();
        match x.screen {
            Screen::Mp if x.mtch.is_none() && !ready => {
                if r.f() < 0.3 { let ok: Vec<usize> = (0..x.library.len()).filter(|&i| x.library[i].playable.is_ok()).collect(); x.mp.as_mut().unwrap().my_deck = ok[r.below(ok.len())]; x.on_mp_btn(Btn::MpDeck(0), now); }
                if host { x.on_mp_btn(Btn::MpFormat(r.below(2) as u8), now); }
                x.on_mp_btn(Btn::MpReady, now);
            }
            Screen::Setup => {
                let m = x.mtch.as_ref().unwrap();
                if sent == Some(m.game_no) { return false; }
                if m.bo3 && m.results.last().map_or(false, |l| l.0 == foe) { x.on_menu_btn(Btn::GoFirst(r.below(2) as u8), ctx, now); }
                x.on_menu_btn(Btn::BfRandom, ctx, now);
                x.on_menu_btn(Btn::SetupStart, ctx, now);
            }
            Screen::Sideboard => {
                let d = x.mtch.as_ref().unwrap().decks[you].clone();
                for _ in 0..r.below(3) {
                    let (o, i) = (d.main[r.below(d.main.len())].0, d.side[r.below(d.side.len())].0);
                    x.on_menu_btn(Btn::SideCard(0, o), ctx, now); x.on_menu_btn(Btn::SideCard(1, i), ctx, now);
                }
                x.on_menu_btn(Btn::SideDone, ctx, now);
            }
            Screen::Game if over(x) => {
                let m = x.mtch.as_ref().unwrap();
                if m.bo3 && !m.decided() { x.on_btn_for_test(Btn::NextGame, now); }
                else { x.on_btn_for_test(Btn::MpLobby, now); return true; }
            }
            _ => {}
        }
        false
    }
    fn mp_state(x: &App) -> String {
        let mp = x.mp.as_ref().unwrap();
        format!("{:?} game {:?} moves {} winner {:?} wins {:?} | conn {} await {} ready {}/{} sent {:?} side {:?} their_pick {:?} their_first {:?} their_side {:?} resyncs {} pending {:?}",
            x.screen, x.mtch.as_ref().map(|m| m.game_no), moves(x), x.g.as_ref().and_then(|g| g.winner), x.mtch.as_ref().map(|m| m.wins),
            mp.connected, mp.awaiting, mp.my_ready, mp.their_ready, mp.sent_for, mp.side_sent_for, mp.their_pick.as_ref().map(|p| p.0), mp.their_first, mp.their_side.as_ref().map(|p| p.0), mp.resyncs,
            x.g.as_ref().and_then(|g| g.pending_req().map(|r| (r.player(), format!("{:?}", std::mem::discriminant(r))))))
    }
    /// Friend matches over a simulated network that delays messages and drops the connection at
    /// random moments, with random decks, formats, sideboarding, picks and concessions. Checks that
    /// both copies agree whenever they're caught up, nothing gets stuck, and results match.
    /// QA_MP_SEEDS=n (default 3) and QA_MP_SEED=start widen it.
    #[test]
    fn friend_matches_survive_a_bad_network() {
        let seeds: u64 = std::env::var("QA_MP_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
        let start: u64 = std::env::var("QA_MP_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        let drop_rate: f64 = std::env::var("QA_MP_DROP").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0015);
        let ctx = egui::Context::default();
        for seed in start..start + seeds {
            let mut r = QRng(seed * 7919);
            mp_ui::TEST_SEEDS.with(|c| c.set(seed * 104729 + 17));
            let mut game_seeds: Vec<u64> = vec![];
            let (la, lb, mut net) = crate::link::Link::sim(["Host", "Guest"]);
            let (mut a, mut b) = (App::blank(), App::blank());
            a.mp_with(la, true); b.mp_with(lb, false);
            a.open_mp(); b.open_mp();
            let mut now = 0.0; let mut tick = 0u64;
            let mut restore_at: Option<u64> = None;
            let mut done = [0u32; 2];
            let mut last_progress = (String::new(), 0u64);
            let mut concede: Option<(u64, usize, usize)> = None; // (game seed, seat, at move)
            let mut games = 0; let mut cuts = 0; let mut checks = 0; let mut rejoins = 0;
            let mut quiet = (0u64, 0u64);
            let rejoin_rate: f64 = std::env::var("QA_MP_REJOIN").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0003);
            while !(done[0] >= 2 && a.screen == Screen::Mp && b.screen == Screen::Mp && a.mtch.is_none() && b.mtch.is_none()) {
                tick += 1; now += 0.05;
                let slow = r.f() < 0.02;
                net.step(tick, || if slow { 40 } else { r.next() % 4 });
                friend_frame(&mut a, now); friend_frame(&mut b, now);
                if chaos_ui(&mut a, &ctx, now, &mut r) { done[0] += 1; }
                if chaos_ui(&mut b, &ctx, now, &mut r) { done[1] += 1; }
                // the connection drops now and then, anywhere, and comes back
                if net.up && r.f() < drop_rate { net.cut(); cuts += 1; restore_at = Some(tick + 10 + r.below(250) as u64); }
                if restore_at.map_or(false, |t| tick >= t) { net.restore(); restore_at = None; }
                // the guest's app closes and a fresh one rejoins with the code
                if net.up && r.f() < rejoin_rate { b = App::blank(); b.mp_with(net.new_guest(), false); b.open_mp(); rejoins += 1; }
                // a concession now and then
                if let Some(live) = a.live.as_ref().map(|l| l.seed) {
                    if concede.map_or(true, |c| c.0 != live) { games += 1; game_seeds.push(live); concede = Some((live, r.below(2), if r.f() < 0.2 { 1 + r.below(120) } else { usize::MAX })); }
                    let (_, who, at) = concede.unwrap();
                    let x = if who == 0 { &mut a } else { &mut b };
                    if in_game(x) && moves(x) >= at && x.g.as_ref().unwrap().winner.is_none() && x.mp.as_ref().unwrap().connected { x.on_btn_for_test(Btn::Concede, now); x.on_btn_for_test(Btn::Concede, now); }
                }
                // caught up: the same position
                if net.flight.is_empty() && net.up && in_game(&a) && in_game(&b) && a.live.as_ref().map(|l| l.seed) == b.live.as_ref().map(|l| l.seed) && moves(&a) == moves(&b)
                    && !b.mp.as_ref().unwrap().awaiting && a.mp.as_ref().unwrap().connected && b.mp.as_ref().unwrap().connected {
                    let (ga, gb) = (a.g.as_ref().unwrap(), b.g.as_ref().unwrap());
                    if ga.winner.is_some() == gb.winner.is_some() {
                        checks += 1;
                        assert_eq!(ga.state_hash(), gb.state_hash(), "seed {seed} tick {tick}: out of sync at move {}\nhost {}\nguest {}", moves(&a), mp_state(&a), mp_state(&b));
                        if ga.winner.is_some() { assert_eq!(ga.winner, gb.winner, "seed {seed}: different winners"); }
                    }
                }
                // results agree once both have counted a game and the network has been quiet a while
                // (a correction may still be on its way before that)
                if net.sent != quiet.0 || !net.flight.is_empty() || !net.up { quiet = (net.sent, tick); }
                if tick - quiet.1 > 30 { if let (Some(ma), Some(mb)) = (a.mtch.as_ref(), b.mtch.as_ref()) {
                    if ma.recorded && mb.recorded && ma.game_no == mb.game_no { assert_eq!(ma.wins, mb.wins, "seed {seed} tick {tick}: different match scores\nhost  {}\nguest {}", mp_state(&a), mp_state(&b)); }
                    // one match, one id: also after the friend reopened the app
                    if a.mp.as_ref().map(|m| m.matches) == b.mp.as_ref().map(|m| m.matches) { assert_eq!(ma.id, mb.id, "seed {seed} tick {tick}: the match has two ids"); }
                } }
                // nothing stuck
                let key = format!("{} || {}", mp_state(&a), mp_state(&b)).replace("conn true", "").replace("conn false", "");
                if key != last_progress.0 { last_progress = (key, tick); }
                else if tick - last_progress.1 > 4000 { panic!("seed {seed} tick {tick}: stuck\nhost  {}\nguest {}\nnet up {} flight {}", mp_state(&a), mp_state(&b), net.up, net.flight.len()); }
                if tick > 400_000 { panic!("seed {seed}: too long\nhost  {}\nguest {}\nnet up {} flight {}", mp_state(&a), mp_state(&b), net.up, net.flight.len()); }
            }
            // replays: at most one per seat per game (a resync keeps the same file), each rebuilding cleanly
            let all: Vec<_> = crate::replays::list().into_iter().map(|s| s.r).filter(|r| game_seeds.contains(&r.seed)).collect();
            for gs in &game_seeds {
                let mine: Vec<_> = all.iter().filter(|r| r.seed == *gs).collect();
                for k in 0..2 { assert!(mine.iter().filter(|r| r.seat == k).count() <= 1 + (k == 1 && rejoins > 0) as usize, "seed {seed}: game {gs:x} has two replays for seat {k}"); }
                for r in mine { let v = replay_ui::Viewer::open((*r).clone()).unwrap(); assert!(v.err.is_none(), "seed {seed}: replay of {gs:x} seat {} stops early: {:?}", r.seat, v.err); }
            }
            eprintln!("seed {seed}: {games} games, {cuts} drops, {rejoins} rejoins, {checks} sync checks, {} resyncs, {} messages, {tick} ticks", b.mp.as_ref().unwrap().resyncs, net.sent);
        }
    }

    /// A code that isn't one puts you back on Host / Join with the reason and your code kept.
    #[test]
    fn a_bad_code_goes_back_to_join_with_the_reason() {
        let ctx = egui::Context::default();
        let mut a = App::blank();
        a.on_menu_btn(Btn::Mp, &ctx, 0.0);
        a.mp_code = "hello there".into();
        a.on_menu_btn(Btn::MpJoin, &ctx, 0.0);
        assert!(a.mp.is_some());
        let t = std::time::Instant::now();
        while a.mp.is_some() && t.elapsed().as_secs() < 20 { a.poll_mp(0.1); std::thread::sleep(std::time::Duration::from_millis(20)); }
        assert!(a.mp.is_none() && a.screen == Screen::Mp);
        assert!(a.mp_note.as_deref().map_or(false, |n| n.contains("isn't a game code")), "{:?}", a.mp_note);
        assert_eq!(a.mp_code, "hello there");
    }

    /// Two apps joined in memory play a whole Best of 3: lobby, battlefield picks, sideboarding,
    /// the loser choosing who goes first, a forced desync (the guest rebuilds from the host), a
    /// dropped connection coming back, chat, replays saved for both seats, then a conceded single game.
    #[test]
    fn two_friends_play_a_best_of_three() {
        let ctx = egui::Context::default();
        let (la, lb, wire) = crate::link::Link::pair(["Host", "Guest"]);
        let (mut a, mut b) = (App::blank(), App::blank());
        a.mp_with(la, true); b.mp_with(lb, false);
        let side: Vec<usize> = a.library.iter().enumerate().filter(|(_, d)| d.playable.is_ok() && !d.deck.side.is_empty()).map(|(i, _)| i).collect();
        assert!(side.len() >= 2, "two decks with sideboards");
        a.mp.as_mut().unwrap().my_deck = side[0]; b.mp.as_mut().unwrap().my_deck = side[1];
        let mut now = 0.0;
        run_until(&mut a, &mut b, &mut now, "connected", |a, b| a.mp.as_ref().unwrap().connected && b.mp.as_ref().unwrap().connected);
        assert_eq!((a.seat, b.seat), (0, 1));
        assert_eq!(a.foe_name(), "Guest"); assert_eq!(b.foe_name(), "Host");
        // ---- lobby: the host picks Best of 3, the guest can't
        b.on_mp_btn(Btn::MpFormat(1), now);
        assert!(!b.mp.as_ref().unwrap().bo3, "only the host picks the format");
        a.on_mp_btn(Btn::MpFormat(1), now);
        a.on_mp_btn(Btn::MpReady, now);
        run_until(&mut a, &mut b, &mut now, "lobby", |_, b| b.mp.as_ref().unwrap().bo3 && b.mp.as_ref().unwrap().their_ready && b.mp.as_ref().unwrap().their_deck.is_some());
        assert!(a.mtch.is_none(), "nothing starts until both are ready");
        b.on_mp_btn(Btn::MpReady, now);
        run_until(&mut a, &mut b, &mut now, "the match", |a, b| a.screen == Screen::Setup && b.screen == Screen::Setup);
        for k in 0..2 { assert!(deck_eq(&a.mtch.as_ref().unwrap().decks[k], &b.mtch.as_ref().unwrap().decks[k]), "both apps hold both decks"); }
        assert!(deck_eq(&b.mtch.as_ref().unwrap().decks[1], &b.library[side[1]].deck));
        assert!(a.mtch.as_ref().unwrap().bo3 && b.mtch.as_ref().unwrap().bo3);
        // chat
        a.mp_chat("Good luck, have fun!", now);
        run_until(&mut a, &mut b, &mut now, "chat", |_, b| !b.mp.as_ref().unwrap().chat.is_empty());
        assert_eq!(b.mp.as_ref().unwrap().chat[0], (0, "Good luck, have fun!".to_string()));
        assert_eq!(b.mp.as_ref().unwrap().unread, 1);

        let mut seeds = vec![];
        for game in 1..=3u32 {
            // ---- set up the game: sideboard (game 2+), the loser chooses who goes first, pick, ready
            let last = a.mtch.as_ref().unwrap().results.last().map(|r| r.0);
            if game > 1 {
                a.on_btn_for_test(Btn::NextGame, now); b.on_btn_for_test(Btn::NextGame, now);
                assert!(a.screen == Screen::Sideboard && b.screen == Screen::Sideboard);
                // the guest swaps a card in
                let d0 = b.mtch.as_ref().unwrap().decks[1].clone();
                if let Some(inn) = d0.side.iter().map(|x| x.0).find(|c| !d0.main.iter().any(|m| m.0 == *c)) {
                    b.on_menu_btn(Btn::SideCard(0, d0.main[0].0), &ctx, now);
                    b.on_menu_btn(Btn::SideCard(1, inn), &ctx, now);
                }
                a.on_menu_btn(Btn::SideDone, &ctx, now); b.on_menu_btn(Btn::SideDone, &ctx, now);
                let loser = 1 - last.unwrap();
                let (l, w) = if loser == 0 { (&mut a, &mut b) } else { (&mut b, &mut a) };
                l.on_menu_btn(Btn::SetupStart, &ctx, now);
                assert!(l.mp.as_ref().unwrap().sent_for != Some(game) || l.mtch.as_ref().unwrap().my_pick.is_some(), "not ready without a pick");
                l.on_menu_btn(Btn::GoFirst(0), &ctx, now);
                pick_and_ready(l, &ctx, now); pick_and_ready(w, &ctx, now);
            } else {
                pick_and_ready(&mut a, &ctx, now); pick_and_ready(&mut b, &ctx, now);
            }
            run_until(&mut a, &mut b, &mut now, "the game to start", |a, b| in_game(a) && in_game(b) && moves(a) == moves(b));
            let (ga, gb) = (a.g.as_ref().unwrap(), b.g.as_ref().unwrap());
            assert_eq!(ga.state_hash(), gb.state_hash(), "game {game} starts the same on both (after {} moves)", moves(&a));
            assert!(ga.players.iter().all(|p| p.human) && gb.players.iter().all(|p| p.human));
            assert_eq!((ga.players[0].name.as_str(), gb.players[1].name.as_str()), ("You", "You"));
            assert_eq!((ga.players[1].name.as_str(), gb.players[0].name.as_str()), ("Guest", "Host"));
            if let Some(w) = last { assert_eq!(ga.first, 1 - w, "the loser chose to go first"); }
            if game > 1 { assert!(deck_eq(&a.mtch.as_ref().unwrap().decks[1], &b.mtch.as_ref().unwrap().decks[1]), "the host has the guest's sideboarded deck"); }
            let m = a.mtch.as_ref().unwrap();
            for k in 0..2 { assert!(!m.results.iter().any(|r| (if k == 0 { r.1 } else { r.2 }) == ga.bfs[k].id.idx()), "no battlefield twice"); }
            seeds.push(a.live.as_ref().expect("recording").seed);
            assert_eq!(b.live.as_ref().expect("recording").seed, *seeds.last().unwrap());
            if game == 2 {
                // a desync: the guest's copy goes wrong; the next move's digest catches it and the host resends the game
                // (between prompts: answering one re-runs the effect from a snapshot, which would undo the damage)
                run_until(&mut a, &mut b, &mut now, "some moves", |a, b| moves(a) > 30 && moves(a) == moves(b) && b.g.as_ref().unwrap().pending.is_none());
                b.g.as_mut().unwrap().seed ^= 0x5eed;
                run_until(&mut a, &mut b, &mut now, "the resync", |a, b| b.mp.as_ref().unwrap().resyncs >= 1 && moves(b) >= moves(a) && moves(a) > 40);
                // a dropped connection: no one can move until it's back, then the host resends the game
                wire.cut();
                run_until(&mut a, &mut b, &mut now, "the drop", |a, b| !a.mp.as_ref().unwrap().connected && !b.mp.as_ref().unwrap().connected);
                // (a move already on its way when the line dropped can still land)
                for _ in 0..20 { now += 0.05; friend_frame(&mut a, now); friend_frame(&mut b, now); std::thread::sleep(std::time::Duration::from_millis(1)); }
                let stuck = moves(&a);
                for _ in 0..50 { now += 0.05; friend_frame(&mut a, now); friend_frame(&mut b, now); }
                assert_eq!(moves(&a), stuck, "no moves while disconnected");
                wire.restore();
                run_until(&mut a, &mut b, &mut now, "the reconnect", |a, b| a.mp.as_ref().unwrap().connected && b.mp.as_ref().unwrap().connected && b.mp.as_ref().unwrap().resyncs >= 2);
            }
            run_until(&mut a, &mut b, &mut now, "the game to end", |a, b| over(a) && over(b) && moves(a) == moves(b));
            same_game(&a, &b);
            eprintln!("game {game}: {} moves, turn {}, {}", moves(&a), a.g.as_ref().unwrap().turn_num, a.g.as_ref().unwrap().win_reason);
            friend_frame(&mut a, now); friend_frame(&mut b, now);
            let (ma, mb) = (a.mtch.as_ref().unwrap(), b.mtch.as_ref().unwrap());
            assert_eq!(ma.wins, mb.wins, "both count the same result");
            assert_eq!(ma.wins.iter().sum::<u32>(), game);
            // replays: one per seat, each rebuilding the same game
            let mine: Vec<_> = crate::replays::list().into_iter().map(|s| s.r).filter(|r| r.seed == *seeds.last().unwrap()).collect();
            assert_eq!(mine.len(), 2, "a replay for each player");
            for r in &mine {
                assert_eq!(r.humans, Some(vec![true, true]));
                assert!(r.label.starts_with(if r.seat == 0 { "vs Guest · Best of 3, game" } else { "vs Host · Best of 3, game" }), "{}", r.label);
                let v = replay_ui::Viewer::open(r.clone()).unwrap();
                assert!(v.err.is_none(), "{:?}", v.err);
                assert_eq!(v.states.last().unwrap().state_hash(), a.g.as_ref().unwrap().state_hash(), "seat {}'s replay ends where the game did", r.seat);
            }
            assert_eq!(mine.iter().map(|r| r.seat).sum::<usize>(), 1);
            // watching the guest's copy puts you in the guest's seat
            if game == 1 {
                let ctx = egui::Context::default();
                let mut w = App::blank();
                w.on_menu_btn(Btn::Replays, &ctx, now);
                let i = w.rlist.as_ref().unwrap().items.iter().position(|s| s.r.seed == *seeds.last().unwrap() && s.r.seat == 1).unwrap();
                w.on_replay_btn(Btn::RWatch(i), now);
                assert_eq!((w.screen == Screen::Replay, w.seat), (true, 1));
                assert_eq!(w.viewer.as_ref().unwrap().game().players[1].name, "You");
                w.on_replay_btn(Btn::RBack, now); w.on_replay_btn(Btn::RBack, now);
                assert_eq!(w.seat, 0, "back to your usual seat");
                // and straight out through the viewer's Menu button too
                w.on_menu_btn(Btn::Replays, &ctx, now); w.on_replay_btn(Btn::RWatch(i), now);
                assert_eq!(w.seat, 1);
                w.on_replay_btn(Btn::Menu, now);
                assert_eq!((w.screen == Screen::Menu, w.seat), (true, 0), "leaving by Menu resets the seat");
            }
            if ma.decided() { break; }
        }
        assert!(a.mtch.as_ref().unwrap().decided());
        // stats: each side logged every game of the match from its own seat, and one match won or lost
        assert_eq!(a.mtch.as_ref().unwrap().id, b.mtch.as_ref().unwrap().id, "one match id on both sides");
        let recs = crate::stats::load();
        for (seat, app, them) in [(0usize, &a, "Guest"), (1, &b, "Host")] {
            let m = app.mtch.as_ref().unwrap();
            let mine: Vec<&crate::stats::Rec> = recs.iter().filter(|r| r.seat == seat && r.match_id == m.id).collect();
            assert_eq!(mine.len() as u32, m.wins.iter().sum::<u32>(), "seat {seat}: one record per game");
            assert!(mine.iter().all(|r| !r.vs_ai() && r.bo3 && r.friend == them), "seat {seat}: {mine:?}");
            let t = crate::stats::matches(&mine);
            assert_eq!((t.n(), t.w == 1), (1, m.wins[seat] >= 2), "seat {seat}: the match counts once, the right way");
        }
        // ---- back to the lobby, a single game, and a concession
        a.on_btn_for_test(Btn::MpLobby, now); b.on_btn_for_test(Btn::MpLobby, now);
        assert!(a.screen == Screen::Mp && a.mtch.is_none() && !a.mp.as_ref().unwrap().my_ready);
        a.on_mp_btn(Btn::MpFormat(0), now);
        a.on_mp_btn(Btn::MpReady, now);
        run_until(&mut a, &mut b, &mut now, "the host ready", |_, b| b.mp.as_ref().unwrap().their_ready && !b.mp.as_ref().unwrap().bo3);
        b.on_mp_btn(Btn::MpReady, now);
        run_until(&mut a, &mut b, &mut now, "a single game", |a, b| a.screen == Screen::Setup && b.screen == Screen::Setup);
        assert!(!b.mtch.as_ref().unwrap().bo3);
        pick_and_ready(&mut a, &ctx, now); pick_and_ready(&mut b, &ctx, now);
        run_until(&mut a, &mut b, &mut now, "the game to start", |a, b| in_game(a) && in_game(b));
        run_until(&mut a, &mut b, &mut now, "a few moves", |a, b| moves(a) > 10 && moves(a) == moves(b));
        b.on_btn_for_test(Btn::Concede, now);
        assert!(b.g.as_ref().unwrap().winner.is_none(), "conceding asks twice");
        b.on_btn_for_test(Btn::Concede, now);
        run_until(&mut a, &mut b, &mut now, "the concession", |a, b| over(a) && over(b));
        assert_eq!((a.g.as_ref().unwrap().winner, b.g.as_ref().unwrap().winner), (Some(0), Some(0)));
        assert_eq!(a.g.as_ref().unwrap().win_reason, "Guest conceded");
        assert_eq!(b.g.as_ref().unwrap().win_reason, "You conceded");
        // leaving: the other side hears it
        b.on_btn_for_test(Btn::MpLeave, now); b.on_btn_for_test(Btn::MpLeave, now);
        assert!(b.mp.is_none() && b.screen == Screen::Menu && b.seat == 0);
        run_until(&mut a, &mut b, &mut now, "the leave", |a, _| !a.mp.as_ref().unwrap().connected);
    }
}

/// Card text without parenthesized reminder text ("(Abilities that add resources can't be reacted to.)").
fn strip_reminder(t: &str) -> String {
    let mut out = String::new(); let mut depth = 0;
    for ch in t.chars() { match ch { '(' => depth += 1, ')' if depth > 0 => depth -= 1, _ if depth == 0 => out.push(ch), _ => {} } }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty() { t.to_string() } else { out }
}
