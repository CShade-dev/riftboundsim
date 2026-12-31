//! The desktop app: screens, board layout, input (click + drag-and-drop), prompts, AI pacing and effects.

use crate::draw::{self, *};
use crate::library::{self, LibDeck};
use crate::motion;
use egui::{pos2, vec2, Align2, Color32, Key, Painter, Pos2, Rect, Sense, Stroke, Vec2};
use rb_engine::ai::{self, sim_combat};
use rb_engine::*;
use std::collections::HashMap;

mod board;
mod builder_ui;
mod cine;
mod collection_ui;
mod decks_ui;
mod goldfish_ui;
mod league_ui;
mod match_ui;
mod meta_ui;
mod momentum_ui;
mod mp_ui;
mod pack_ui;
mod party_ui;
mod phone;
mod phone_board;
mod phone_menus;
mod prompt_ui;
mod puzzle_ui;
mod replay_ui;
mod review_ui;
mod shell;
mod stats_ui;
mod table_ui;
mod theory_ui;
mod top_ui;
mod touch;
mod train_ui;
mod updates_ui;
mod upgrade_ui;
use board::*;
use decks_ui::clip_text;
use phone::Form;
use shell::{Tab, NAV_H};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Btn {
    Main,
    Play,
    Hide,
    Cancel,
    Accel,
    Disc,
    Ab(usize),
    Log,
    Help,
    Menu,
    FullCtl,
    /// Rules › Effects: full or light
    FxLight,
    CloseOverlay,
    MullConfirm,
    PDone,
    PYes,
    PNo,
    PSkip,
    PConfirm,
    PMode(u8),
    AReset,
    AAuto,
    ADone,
    Start,
    Again,
    ToMenu,
    First(u8),
    // menu + deck library
    Decks,
    Back,
    Slot(u8),
    Lib(usize),
    Import,
    ImportSave,
    ImportCancel,
    Delete,
    Use(u8),
    Copy(u8),
    ArtAll,
    ArtToggle,
    Level(u8),
    Meta(u8),
    // deck builder
    // matches: format, battlefield pick, Best of 3, sideboarding
    Format(u8),
    BfPick(usize),
    BfRandom,
    GoFirst(u8),
    SetupStart,
    MatchQuit,
    NextGame,
    SideCard(u8, usize),
    SideReset,
    SideDone,
    // theorycraft
    Theory,
    TBack,
    TTab(u8),
    TLegend(usize),
    TAdd(usize),
    TDec(usize),
    TRem(usize),
    TTune(u8),
    TFinal(u8),
    TRun,
    TStop,
    TCancel,
    TSave,
    TCopy,
    TEdit,
    TPlay(u8),
    // theorycraft: start from a library deck (index) or the best match, games per swap
    TFrom(usize),
    TFromAuto,
    TPer(u8),
    // sound: mute on/off, volume step (1-5)
    SoundMute,
    SoundVol(u8),
    // free-for-all and 2v2 tables: mode, who goes first, a seat's AI level or deck, random AI decks, start, back;
    // online: host, ready, copy the code, let the AI play a friend's seat
    TblMode(u8),
    TblFirst(u8),
    TblLevel(u8, u8),
    TblDeck(u8),
    TblReroll,
    TblStart,
    TblBack,
    TblHost,
    TblReady,
    TblCopyCode,
    TblToAi(u8),
    TblAgain,
    // replays: the list, the viewer; trash / banished browser (player, 0 trash 1 banished)
    Replays,
    RBack,
    RWatch(usize),
    RStar(usize),
    RDel(usize),
    RStep(i8),
    RTurn(i8),
    RHome,
    REnd,
    RPlay,
    RReveal,
    RJump(usize),
    // the recap of a finished game (an overlay): open it, watch one of its moments, watch the replay
    Recap,
    RMoment(u8),
    RecapWatch,
    // its tabs (0 moves, 1 swings), one of its key moves, the next key move of the replay
    RecapTab(u8),
    RvMove(u8),
    RvNext,
    // the upgrade advisor: open it on the selected deck, back, this deck or all cards, new cards at most,
    // search time, search, finish now, cancel, copy the list, save the upgraded deck
    UpOpen,
    // training the Hard AI: 0 open, 1 back, 2 start, 3 stop, 4 forget it (asks first), 5 yes forget,
    // 6 copy where the file is, 10.. how long, 20.. cores
    Tr(u8),
    UpBack,
    UpMode(u8),
    UpLimit(u8),
    UpTime(u8),
    UpRun,
    UpStop,
    UpCancel,
    UpCopy,
    UpSave,
    Pile(u8, u8),
    // playing a friend: lobby, chat
    Mp,
    MpHost,
    MpJoin,
    MpCopy,
    MpDeck(i8),
    MpFormat(u8),
    MpReady,
    MpLeave,
    MpLobby,
    Chat,
    ChatQuick(u8),
    ChatSend,
    Concede,
    // stats
    Stats,
    StatsVs(u8),
    StatsDays(u8),
    StatsDeck(u16),
    // goldfish: play it (0 going first, 1 second), the speed test, back to the deck after a goldfish game
    Goldfish(u8),
    SpeedTest,
    SpeedStop,
    GoldfishDone,
    // your collection: open the paste box, save, cancel, clear, copy a deck's shopping list; theorycraft: only cards you own
    Coll,
    CollSave,
    CollCancel,
    CollClear,
    CollCopy,
    TOwned(u8),
    // meta updates: open, back, read riftdecks again, approve, go back to the bundled meta
    MetaUpd,
    MetaBack,
    MetaRefresh,
    MetaApprove,
    MetaRevert,
    // top decks: open the re-pull, back, read the articles again, approve, go back to the bundled pull
    TopUpd,
    TopBack,
    TopRefresh,
    TopApprove,
    TopRevert,
    // Sealed League: open, back, new run, build, play, concede, prize packs (and a set), packs on show, the builder
    League,
    LgBack,
    LgNew,
    LgBuild,
    LgPlay,
    LgConcede,
    LgPrizes,
    LgSet(u8),
    LgNext,
    LgAll,
    LgAdd(usize),
    LgRem(usize),
    LgChamp(usize),
    LgType(u8),
    LgDom(u8),
    LgCost(u8),
    LgRune(u8, bool),
    LgRuneAuto,
    LgAuto,
    LgClear,
    LgDone,
    LgTear,
    LgFlip,
    LgRevealAll,
    // the section bar
    Nav(u8),
    // phone: the More sheet, the board's drawer, a screen's sub-tab, a deck opened from the list, a Paste button
    PhMore,
    PhDrawer,
    PhSub(u8),
    PhDeck(bool),
    PhPaste(u8),
    PhSheet(u8),
    /// Updates: 0 close, 1 check now, 2 paste the address, 3 the built-in address, 4 back to the built-in content, 5 open
    Upd(u8),
    // puzzles: pick a day on the calendar, play a day's, change month, Endless's level and start;
    // in a puzzle: restart, show the solution, Endless's next, back to the page, their hand (phone)
    PzDay(i32),
    PzPlay(i32),
    PzMonth(i8),
    PzLevel(u8),
    PzEndless,
    PzRestart,
    PzShow,
    PzNext,
    PzBack,
    PzHand,
    NewDeck,
    EditDeck,
    BType(u8),
    BDom(u8),
    BFits,
    BCost(u8),
    BSide,
    BAdd(usize),
    BRem(usize, u8),
    BInc(usize, u8),
    BClear,
    BSave,
    BClose,
    BRefresh,
    BProbe,
    BProbeCopy,
    BWebImport(usize),
    BWebCopy(usize),
    BWebLoad(usize),
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Unit(u32),
    Gear(u32),
    Bf(usize),
    Base,
    Hand(u32),
    Fd(usize),
    Legend(usize),
    Btn(Btn),
    Pick(u32),
    PickLoc(Dest),
    Chain(usize),
    Cat(usize),
    Peek(Cid),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    None,
    Discard,
    Sac,
    Tg,
    Loc,
    HideBf,
    Ready,
}
#[derive(Clone, Debug, Default)]
struct Params {
    targets: Vec<u32>,
    accelerate: bool,
    discount: bool,
    discard: Option<u32>,
    sac: Option<u32>,
    loc: Option<Dest>,
}
#[derive(Clone, Debug)]
enum Sel {
    None,
    Card {
        card: Card,
        from_hidden: Option<usize>,
        info: PlayInfo,
        hide: Result<Vec<usize>, String>,
        p: Params,
        mode: Mode,
        touched: bool,
    },
    Units(Vec<u32>),
    Ability {
        entry: AbEntry,
        tg: TgInfo,
    },
    Inspect(Cid, Option<u32>),
}

struct Toast {
    text: String,
    color: Color32,
    t0: f64,
    card: Option<Cid>,
}
struct Float {
    uid: u32,
    text: String,
    t0: f64,
    color: Color32,
}
struct Ghost {
    rect: Rect,
    id: Cid,
    t0: f64,
    mine: bool,
    seed: u32,
}
#[derive(Default)]
struct Frame {
    /// the collection paste box
    cedit: Option<Rect>,
    hits: Vec<(Rect, Hit, bool)>,
    rects: HashMap<u32, Rect>,
    ids: HashMap<u32, Cid>,
    abil: Vec<AbEntry>,
    /// text boxes the import dialog wants this frame: (deck text, name)
    edits: Option<(Rect, Rect)>,
    /// scrollable regions on the deck screen: (list, card grid)
    scroll: Option<(Rect, Rect)>,
    /// how far the deck library's list and card grid can scroll
    scroll_max: (f32, f32),
    /// deck builder: text boxes (search, name), the search box, scrollable regions (rect, which)
    bedits: Option<(Rect, Rect)>,
    bsearch: Option<Rect>,
    bscroll: Vec<(Rect, usize, f32)>,
    /// theorycraft: the card search box
    tsearch: Option<Rect>,
    /// playing a friend: the join-code or chat text box
    mp_box: Option<Rect>,
    /// hover help: (area, text); the last one under the pointer shows
    tips: Vec<(Rect, String)>,
    /// phone pages that scroll: (area, page id, how far it can scroll)
    pages: Vec<(Rect, u16, f32)>,
    /// the game's hand: a card pulled up out of it is picked up, and dropped back in it is put away
    hand_area: Option<Rect>,
    /// the game board's area (where effects play)
    board: Option<Rect>,
    /// the replay's momentum graph (drag along it to scrub)
    mom: Option<Rect>,
}
impl Frame {
    /// A layer drawn over everything so far (the log, the rules, a pile, the phone's drawer): what's
    /// under it can't be clicked through it, even a prompt's buttons.
    fn cover(&mut self) {
        for h in &mut self.hits {
            h.0 = Rect::NOTHING;
        }
    }

    /// Hover help for an area (shown after the pointer rests on it).
    fn tip(&mut self, r: Rect, s: impl Into<String>) {
        let s = s.into();
        if !s.is_empty() {
            self.tips.push((r, s));
        }
    }
}

#[derive(PartialEq, Debug, Clone, Copy)]
enum Screen {
    Menu,
    Decks,
    Builder,
    Game,
    Theory,
    Setup,
    Sideboard,
    Replays,
    Replay,
    Mp,
    Stats,
    MetaUpdate,
    TopUpdate,
    Table,
    League,
    Puzzles,
    Upgrade,
    Train,
}

/// The deck-import dialog.
struct ImportBox {
    text: String,
    name: String,
    parsed_for: String,
    result: Option<Result<decks::Imported, String>>,
}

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
    /// units just hit (shaken and flashed): uid -> when
    jolts: HashMap<u32, f64>,
    /// points flying from a battlefield to a score: (battlefield, player, when)
    sparks: Vec<(usize, usize, f64)>,
    ghosts: Vec<Ghost>,
    rects: HashMap<u32, Rect>,
    last_hits: Vec<(Rect, Hit, bool)>,
    last_abil: Vec<AbEntry>,
    spot: Option<(Cid, f64)>,
    banner: Option<(String, Color32, f64)>,
    score_pulse: Vec<f64>,
    drag: Option<Hit>,
    /// a finger on the game board (touch): what it went down on and what it has become
    grip: Option<touch::Grip>,
    /// the board's choreography: a spell's card, a champion's entrance, what the AI waits for
    cine: cine::Cine,
    /// screenshots: something happening on the board scene (RB_FX)
    scene_fx: Option<cine::SceneFx>,
    /// screenshots: where the pointer pretends to be (RB_HOVER, or the piece RB_FINGER aims at)
    fake_at: Option<Pos2>,
    scene_finger: Option<Hit>,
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
    /// momentum worked out (or under way) for replays; the game that ended last; a replay opened from its end screen
    moms: Vec<momentum_ui::Mom>,
    last_rep: Option<rb_engine::replay::Replay>,
    replay_from_game: bool,
    /// the recap's tab: 0 moves, 1 swings
    recap_tab: u8,
    upgrade: Option<upgrade_ui::UpView>,
    train: train_ui::TrainPage,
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
    /// the game whose opening shuffle has played (by seed)
    shuffled: Option<u64>,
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
    #[allow(clippy::new_without_default)] // new() loads the library, settings and caches from disk
    pub fn new() -> Self {
        let (you, _) = (0usize, 1usize);
        let mut a = Self::blank();
        phone::set_touch(crate::platform::PHONE || std::env::var_os("RB_TOUCH").is_some());
        let friend = std::env::var("RB_MP_HOST").is_ok() || std::env::var("RB_MP_JOIN").is_ok();
        if !friend && (std::env::var("RB_AUTOPLAY").is_ok() || std::env::var("RB_START").is_ok()) {
            a.start(0.0);
        }
        if std::env::var("RB_SCENE").as_deref() == Ok("assign") {
            a.scene_assign();
        }
        if std::env::var("RB_SCENE").as_deref() == Ok("baron") {
            a.scene_baron(false);
        }
        if std::env::var("RB_SCENE").as_deref() == Ok("pick") {
            a.scene_baron(true);
        }
        if std::env::var("RB_SCENE").as_deref() == Ok("neeko") {
            a.scene_neeko();
        }
        // debug overlays: log / rules over the assign board, game-over with a finished win
        if std::env::var("RB_SCENE").as_deref() == Ok("log") {
            a.scene_assign();
            if let Some(g) = a.g.as_mut() {
                g.pending = None;
            }
            a.overlay = Some(Btn::Log);
        }
        if let Ok(s) = std::env::var("RB_SCENE") {
            if s.starts_with("prompt_") {
                a.scene_prompt(&s);
            }
        }
        if let Ok(s) = std::env::var("RB_SCENE") {
            if s.starts_with("league") {
                a.scene_league(&s);
            }
        }
        if std::env::var("RB_SCENE").as_deref() == Ok("board") {
            a.scene_board();
            // a finger on it: a card pulled up (card), aimed (aim), read (read), abilities (ability)
            if let Ok(k) = std::env::var("RB_FINGER") {
                a.scene_finger(&k);
            }
            a.scene_fx_from_env();
        }
        if std::env::var("RB_SCENE").as_deref() == Ok("xp") {
            a.scene_board();
            a.scene_xp();
        }
        if std::env::var("RB_SCENE").as_deref() == Ok("rules") {
            a.scene_assign();
            if let Some(g) = a.g.as_mut() {
                g.pending = None;
            }
            a.overlay = Some(Btn::Help);
        }
        if std::env::var("RB_SCENE").as_deref() == Ok("over") {
            a.scene_assign();
            if let Some(g) = a.g.as_mut() {
                g.pending = None;
                g.winner = Some(you);
                g.win_reason = "Reached 8 points".into();
            }
        }
        if std::env::var("RB_WEB_DEMO").is_ok() {
            crate::webdecks::demo_probe();
        }
        if std::env::var("RB_SCENE").as_deref() == Ok("builder") {
            let i = a.library.iter().position(|d| d.meta.is_some()).unwrap_or(0);
            a.open_builder(Some(i));
        }
        // debug: open the deck library (optionally with the import box pre-filled from a file)
        if let Ok(s) = std::env::var("RB_SCENE") {
            if s.starts_with("theory") {
                a.scene_theory(&s);
            }
            if s == "setup" || s == "setup_bo3" || s == "sideboard" {
                a.scene_match(&s);
            }
        }
        if std::env::var("RB_SCENE").as_deref() == Ok("decks") {
            a.screen = Screen::Decks;
            a.deck_sel = a.library.len() - 1;
        }
        // replays: the list; one opened at a move (RB_AT, default the middle), optionally with a pile or the log open
        if let Ok(s) = std::env::var("RB_SCENE") {
            if s.starts_with("replay") {
                a.scene_replay(&s);
            }
        }
        if let Ok(s) = std::env::var("RB_SCENE") {
            if s.starts_with("table") {
                a.scene_table(&s);
            }
        }
        a.mp_env_start();
        if std::env::var("RB_SCENE").as_deref() == Ok("stats") {
            a.open_stats();
        }
        if let Ok(s) = std::env::var("RB_SCENE") {
            if s.starts_with("upgrade") {
                a.scene_upgrade(&s);
            }
            if s.starts_with("train") {
                a.scene_train(&s);
            }
        }
        // debug: open a section as its tab would (RB_TAB=friends, theory, replays, ...)
        if let Ok(t) = std::env::var("RB_TAB") {
            if let Some(t) = shell::Tab::ALL.iter().find(|x| format!("{x:?}").eq_ignore_ascii_case(&t)) {
                a.nav_to(*t, &egui::Context::default(), 0.0);
            }
        }
        // the deck library on deck RB_DECK (an index or part of a name); RB_SPEED=1 starts its speed test
        if let Ok(want) = std::env::var("RB_DECK") {
            let lw = want.to_lowercase();
            if let Some(i) = want
                .parse::<usize>()
                .ok()
                .filter(|&i| i < a.library.len())
                .or_else(|| a.library.iter().position(|d| d.name.to_lowercase().contains(&lw)))
            {
                a.deck_sel = i;
            }
            a.screen = Screen::Decks;
            a.ph.deck_open = true;
            if let Some(y) = std::env::var("RB_LIB_SCROLL").ok().and_then(|v| v.parse().ok()) {
                a.lib_scroll = y;
            }
            if std::env::var("RB_SPEED").is_ok() {
                a.start_speed(a.deck_sel, 0.0);
            }
        }
        // the collection box with RB_COLL_TEXT's file pasted in; RB_COLL_SAVE=1 saves it
        if let Ok(f) = std::env::var("RB_COLL_TEXT") {
            a.screen = Screen::Decks;
            a.open_collection();
            if let (Some(b), Ok(t)) = (a.coll_box.as_mut(), std::fs::read_to_string(f)) {
                b.parsed_for = t.clone();
                b.result = Some(rb_engine::collection::parse(&t));
                b.text = t;
            }
            if std::env::var("RB_COLL_SAVE").is_ok() {
                a.on_coll_btn(Btn::CollSave, &egui::Context::default(), 0.0);
            }
        }
        if std::env::var("RB_SCENE").as_deref() == Ok("top_update") {
            a.screen = Screen::TopUpdate;
            a.top_view = Some(top_ui::sample());
        }
        if std::env::var("RB_SCENE").as_deref() == Ok("top_demo") {
            crate::topdecks::demo();
            a.screen = Screen::Decks;
            a.open_top_update();
            if let Some(v) = a.top_view.as_mut() {
                v.pinned = true;
            }
        }
        if std::env::var("RB_SCENE").as_deref() == Ok("meta_update") {
            a.screen = Screen::MetaUpdate;
            a.meta_view =
                Some(meta_ui::MetaView { pinned: true, ..meta_ui::MetaView::build(&meta_ui::sample_lists(), 1) });
        }
        if std::env::var("RB_SCENE").as_deref() == Ok("theory_owned") {
            a.scene_theory("theory_cards");
            if let Some(t) = a.theory.as_mut() {
                t.owned_only = a.coll.is_some();
            }
        }
        if std::env::var("RB_SCENE").as_deref() == Ok("goldfish") {
            a.start_goldfish(a.deck_sel, std::env::var("RB_SECOND").is_err(), 0.0);
            if std::env::var("RB_SCENE_OVER").is_ok() {
                a.goldfish_autoplay();
            }
        }
        // debug: inspect a card by name in the game's reader (RB_INSPECT="Teemo, Strategist")
        if let Ok(n) = std::env::var("RB_INSPECT") {
            let cat = rb_engine::catalog::catalog();
            if let Some(id) = cat.by_name(&n).and_then(|i| cat.cid(i)) {
                a.sel = Sel::Inspect(id, None);
            }
        }
        // puzzles: the page (RB_TODAY=YYYY-MM-DD for another day), today's puzzle, or one by id (RB_PZ=E001)
        if std::env::var("RB_SCENE").as_deref() == Ok("puzzles") {
            a.open_puzzles();
        }
        if std::env::var("RB_SCENE").as_deref() == Ok("puzzle") {
            let t = puzzle_ui::today();
            if let Some(p) = rb_engine::puzzle::daily(t) {
                a.start_puzzle(p, Some(t), None, 0.0);
            }
        }
        if let Ok(id) = std::env::var("RB_PZ") {
            if let Some(p) = rb_engine::puzzle::by_id(&id) {
                a.start_puzzle(p, None, Some(p.level), 0.0);
            }
        }
        // ...solved (RB_PZ_END=win) or given up (RB_PZ_END=lose: you end the turn)
        if let (Ok(end), Some(run)) = (std::env::var("RB_PZ_END"), a.puzzle.as_ref()) {
            let (sol, me) = (run.p.solution.clone(), run.p.me);
            if let Some(g) = a.g.as_mut() {
                if end == "win" {
                    for i in &sol {
                        let _ = rb_engine::puzzle::apply(g, i);
                    }
                } else {
                    let _ = g.dispatch(me, Action::EndTurn);
                }
                a.last_log_n = g.log_n;
                a.last_fx = g.fx_n;
            }
        }
        if std::env::var("RB_PH_DRAWER").is_ok() {
            a.ph.drawer = true;
        }
        if let Some(k) = std::env::var("RB_PH_SHEET").ok().and_then(|v| v.parse().ok()) {
            a.ph.sheet = k;
        }
        if std::env::var("RB_PH_MORE").is_ok() {
            a.ph.more = true;
        }
        if std::env::var("RB_SCENE").as_deref() == Ok("updates") {
            a.upd = true;
        }
        a.content.start_if_due(crate::replays::now_secs());
        if let Some(k) = std::env::var("RB_PH_SUB").ok().and_then(|v| v.parse().ok()) {
            a.ph.sub = k;
        }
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
        let mut a = App {
            screen: Screen::Menu,
            library,
            slots: [0, 1],
            deck_sel: 0,
            deck_for: None,
            import: None,
            builder: None,
            theory: None,
            mtch: None,
            format: 0,
            thinking: None,
            lib_scroll: 0.0,
            grid_scroll: 0.0,
            scroll_rects: None,
            lib_scroll_max: (f32::MAX, f32::MAX),
            first_pref: 0,
            level: ai::Level::Normal,
            meta: library::load_meta(),
            g: None,
            sel: Sel::None,
            full_control: false,
            last_change: 0.0,
            last_log_n: 0,
            last_fx: 0,
            toasts: vec![],
            floats: vec![],
            pops: HashMap::new(),
            jolts: HashMap::new(),
            sparks: vec![],
            ghosts: vec![],
            rects: HashMap::new(),
            last_hits: vec![],
            last_abil: vec![],
            spot: None,
            banner: None,
            score_pulse: vec![-10.0; 4],
            drag: None,
            grip: None,
            cine: cine::Cine { patient: !cfg!(test), ..Default::default() },
            scene_fx: None,
            fake_at: None,
            scene_finger: None,
            pick: vec![],
            amap: vec![],
            pick_loc: None,
            prompt_key: None,
            overlay: None,
            log_scroll: 0.0,
            cur_hover: None,
            rect_ids: HashMap::new(),
            live: None,
            rlist: None,
            viewer: None,
            moms: vec![],
            last_rep: None,
            replay_from_game: false,
            recap_tab: 0,
            upgrade: None,
            train: train_ui::TrainPage::load(),
            names: vec![],
            scroll_max: Default::default(),
            seat: 0,
            mp: None,
            mp_code: String::new(),
            mp_note: None,
            stats: None,
            goldfish: None,
            speed: goldfish_ui::load_cache(),
            speed_job: None,
            coll: collection_ui::load(),
            coll_box: None,
            meta_view: None,
            meta_updated: upd.clone().ok().flatten(),
            top_view: None,
            top_updated: tupd.clone().ok().flatten(),
            sound: crate::sound::Sound::new(),
            end_sounded: false,
            shuffled: None,
            table: None,
            lg: league_ui::LeagueUi { run: league_ui::load(), loaded: true, ..Default::default() },
            form: Form::Desktop,
            ph: Default::default(),
            was_focused: true,
            puzzle: None,
            pz: Default::default(),
            drop_g: false,
            content: crate::content::Live::new(content_in_use),
            upd: false,
        };
        if let Some(e) = content_err {
            a.toast(e, WARN, 0.0);
        }
        if let Err(e) = upd {
            a.toast(e, WARN, 0.0);
        }
        if let Err(e) = tupd {
            a.toast(e, WARN, 0.0);
        }
        if a.coll.is_some() {
            crate::prices::ensure();
        }
        if let Some(w) = warn {
            a.toast(w, OPP, 0.0);
        }
        a
    }
    /// Library indices of the 20 meta decks, in rank order.
    fn meta_decks(&self) -> Vec<usize> {
        (0..self.library.len()).filter(|&i| self.library[i].meta.is_some()).collect()
    }
    /// (playable meta decks, total, distinct cards still to script across them)
    fn meta_progress(&self) -> (usize, usize, usize) {
        let ids = self.meta_decks();
        let ready = ids.iter().filter(|&&i| self.library[i].playable.is_ok()).count();
        let mut cards: Vec<usize> = ids.iter().flat_map(|&i| self.library[i].deck.unscripted()).collect();
        cards.sort();
        cards.dedup();
        (ready, ids.len(), cards.len())
    }
    /// The cycle unlocks only once every meta deck plays.
    fn meta_ready(&self) -> bool {
        let (r, n, _) = self.meta_progress();
        n > 0 && r == n
    }
    /// Draw the opponent's next deck from the shuffle bag (persisted) and put it in slot 1.
    fn meta_next(&mut self, seed: u64) -> Option<usize> {
        let (_, foe) = self.seats();
        if !self.meta_ready() {
            return None;
        }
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
        g.dispatch(you, Action::Mulligan(vec![])).unwrap();
        g.dispatch(foe, Action::Mulligan(vec![])).unwrap();
        let mk = |g: &mut Game, pi: usize, id: Cid, d: Dest| {
            let uid = g.uid();
            let mut u = Unit::new(uid, id, pi);
            u.exhausted = false;
            match d {
                Dest::Base => g.players[pi].base.push(u),
                Dest::Bf(i) => g.bfs[i].units.push(u),
            }
            uid
        };
        g.bfs[0].ctrl = Some(foe);
        mk(&mut g, foe, Cid::named("Jeweled Colossus"), Dest::Bf(0));
        mk(&mut g, foe, Cid::named("Soaring Scout"), Dest::Bf(0));
        mk(&mut g, foe, Cid::named("Recruit"), Dest::Bf(0));
        let a = mk(&mut g, you, Cid::named("Blazing Scorcher"), Dest::Base);
        let b = mk(&mut g, you, Cid::named("Chemtech Enforcer"), Dest::Base);
        g.dispatch(you, Action::Move { uids: vec![a, b], dest: Dest::Bf(0) }).unwrap();
        for _ in 0..10 {
            if g.pending.is_some() {
                break;
            }
            let p = g.priority.unwrap();
            let _ = g.dispatch(p, Action::Pass);
        }
        self.last_log_n = g.log_n;
        self.last_fx = g.fx_n;
        self.g = Some(g);
        self.thinking = None;
        self.screen = Screen::Game;
    }
    /// Debug scene for screenshots: a game in the middle, your main phase, units at both bases and
    /// on both battlefields, a few runes each, a hand to play from.
    fn scene_board(&mut self) {
        self.goldfish = None;
        let (you, foe) = self.seats();
        let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 5, Some(you));
        g.dispatch(you, Action::Mulligan(vec![])).unwrap();
        g.dispatch(foe, Action::Mulligan(vec![])).unwrap();
        let mk = |g: &mut Game, pi: usize, id: Cid, d: Dest| {
            let uid = g.uid();
            let mut u = Unit::new(uid, id, pi);
            u.exhausted = false;
            match d {
                Dest::Base => g.players[pi].base.push(u),
                Dest::Bf(i) => g.bfs[i].units.push(u),
            }
            uid
        };
        for (pi, doms) in [(you, [Dom::Fury, Dom::Chaos]), (foe, [Dom::Mind, Dom::Order])] {
            g.players[pi].runes.clear();
            for (k, d) in doms.iter().cycle().take(5).enumerate() {
                let uid = g.uid();
                g.players[pi].runes.push(Rune { uid, dom: *d, exhausted: pi == foe && k < 2 });
            }
        }
        mk(&mut g, you, Cid::named("Blazing Scorcher"), Dest::Base);
        mk(&mut g, you, Cid::named("Chemtech Enforcer"), Dest::Bf(0));
        mk(&mut g, you, Cid::named("Recruit"), Dest::Bf(0));
        mk(&mut g, foe, Cid::named("Jeweled Colossus"), Dest::Bf(1));
        mk(&mut g, foe, Cid::named("Soaring Scout"), Dest::Base);
        g.bfs[0].ctrl = Some(you);
        g.bfs[1].ctrl = Some(foe);
        g.players[you].points = 3;
        g.players[foe].points = 5;
        self.last_log_n = g.log_n;
        self.last_fx = g.fx_n;
        self.g = Some(g);
        self.thinking = None;
        self.screen = Screen::Game;
    }
    /// Debug scene for screenshots: the board with XP in play on both sides (Master Yi, Wuju Master
    /// at 7 XP against Kha'Zix, Voidreaver at 2), a Spend-XP unit selected.
    fn scene_xp(&mut self) {
        let (you, foe) = self.seats();
        let Some(g) = self.g.as_mut() else { return };
        g.players[you].legend.id = Cid::named("Master Yi, Wuju Master");
        g.players[you].xp = 7;
        g.players[foe].legend.id = Cid::named("Kha'Zix, Voidreaver");
        g.players[foe].xp = 2;
        let uid = g.uid();
        let mut u = Unit::new(uid, Cid::named("Crowd Favorite"), you);
        u.exhausted = false;
        g.players[you].base.push(u);
        let c = g.uid();
        g.players[you].hand.push(Card { uid: c, id: Cid::named("Concentrate") });
        self.sel = Sel::Units(vec![uid]);
    }
    /// Debug scene for screenshots: a third battlefield (Baron Pit) on the board; with `pick`, the
    /// card picker open on Lightning Rush.
    fn scene_baron(&mut self, pick: bool) {
        self.goldfish = None;
        let (you, foe) = self.seats();
        let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 5, Some(you));
        g.dispatch(you, Action::Mulligan(vec![])).unwrap();
        g.dispatch(foe, Action::Mulligan(vec![])).unwrap();
        let mk = |g: &mut Game, pi: usize, id: Cid, d: Dest| {
            let uid = g.uid();
            let mut u = Unit::new(uid, id, pi);
            u.exhausted = false;
            match d {
                Dest::Base => g.players[pi].base.push(u),
                Dest::Bf(i) => g.bfs[i].units.push(u),
            }
            uid
        };
        let uid = g.uid();
        g.bfs.push(Battlefield {
            uid,
            id: Cid::named("Baron Pit"),
            ctrl: Some(you),
            contested: None,
            units: vec![],
            facedown: None,
            facedown2: None,
        });
        mk(&mut g, you, Cid::named("Baron Nashor"), Dest::Bf(2));
        mk(&mut g, you, Cid::named("Blazing Scorcher"), Dest::Bf(0));
        mk(&mut g, foe, Cid::named("Jeweled Colossus"), Dest::Bf(1));
        mk(&mut g, foe, Cid::named("Recruit"), Dest::Bf(1));
        g.bfs[0].ctrl = Some(you);
        g.bfs[1].ctrl = Some(foe);
        if pick {
            for d in [Dom::Order, Dom::Chaos] {
                for _ in 0..2 {
                    let uid = g.uid();
                    g.players[you].runes.push(Rune { uid, dom: d, exhausted: false });
                }
            }
            let uid = g.uid();
            g.players[you].hand.push(Card { uid, id: Cid::named("Lightning Rush") });
            let _ = g.dispatch(you, Action::play(uid));
            for _ in 0..10 {
                if g.pending.is_some() {
                    break;
                }
                let p = g.priority.unwrap();
                let _ = g.dispatch(p, Action::Pass);
            }
        }
        self.last_log_n = g.log_n;
        self.last_fx = g.fx_n;
        self.g = Some(g);
        self.thinking = None;
        self.screen = Screen::Game;
    }
    fn scene_neeko(&mut self) {
        self.goldfish = None;
        let (you, foe) = self.seats();
        let mut g = Game::new([DeckId::Jinx, DeckId::Viktor], ["You", "Opponent"], 5, Some(you));
        g.dispatch(you, Action::Mulligan(vec![])).unwrap();
        g.dispatch(foe, Action::Mulligan(vec![])).unwrap();
        for d in Dom::ALL {
            for _ in 0..2 {
                let uid = g.uid();
                g.players[you].runes.push(Rune { uid, dom: d, exhausted: false });
            }
        }
        let uid = g.uid();
        g.players[you].hand.push(Card { uid, id: Cid::named("Neeko, Blending In") });
        let _ = g.dispatch(you, Action::play(uid));
        for _ in 0..10 {
            if g.pending.is_some() {
                break;
            }
            let p = g.priority.unwrap();
            let _ = g.dispatch(p, Action::Pass);
        }
        self.last_log_n = g.log_n;
        self.last_fx = g.fx_n;
        self.g = Some(g);
        self.thinking = None;
        self.screen = Screen::Game;
    }
    /// (the player at this screen, the other one)
    /// (you, the other player) in 1v1; at a table, the "other" is just another seat.
    fn seats(&self) -> (usize, usize) {
        (self.seat, if self.seat == 0 { 1 } else { 0 })
    }
    fn toast(&mut self, text: String, color: Color32, now: f64) {
        self.toast_card(text, color, now, None)
    }
    fn toast_card(&mut self, text: String, color: Color32, now: f64, card: Option<Cid>) {
        let text = clean(&text);
        self.toasts.push(Toast { text, color, t0: now, card });
        if self.toasts.len() > 6 {
            self.toasts.remove(0);
        }
    }
    /// Remember the names of every card in this game (both decks, battlefields, tokens), longest first.
    fn set_names(&mut self, g: &Game) {
        let mut ids: Vec<Cid> = g.bfs.iter().map(|b| b.id).collect();
        for pl in &g.players {
            ids.push(pl.legend.id);
            ids.push(pl.champion_id);
            ids.extend(pl.deck.iter().chain(pl.hand.iter()).chain(pl.champion.iter()).map(|c| c.id));
            ids.extend(pl.base.iter().map(|u| u.id));
            ids.extend(pl.gear.iter().map(|x| x.id));
        }
        ids.extend(defs().iter().filter(|d| d.token && d.scripted).map(|d| d.id));
        ids.sort();
        ids.dedup();
        let mut v: Vec<(&'static str, Cid)> = ids.into_iter().map(|c| (def(c).name, c)).collect();
        v.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.0.cmp(b.0)));
        self.names = v;
    }
    /// The card a log line is about: the first card name in it (the longest at that spot).
    fn card_in(&self, text: &str) -> Option<Cid> {
        let mut best: Option<(usize, Cid)> = None;
        for (n, c) in &self.names {
            // whole names only: "Gold" isn't in "Golden"
            let whole = |i: usize| {
                !text[..i].chars().next_back().is_some_and(|ch| ch.is_alphanumeric())
                    && !text[i + n.len()..].chars().next().is_some_and(|ch| ch.is_alphanumeric())
            };
            if let Some((i, _)) = text.match_indices(n).find(|(i, _)| whole(*i)) {
                if best.is_none_or(|b| i < b.0) {
                    best = Some((i, *c));
                }
            }
        }
        best.map(|b| b.1)
    }

    // ------------------------------------------------------------------ engine bridging
    fn human_has_options(&self, g: &Game) -> bool {
        let (you, _) = self.seats();
        if !ai::playables(g, you).is_empty() {
            return true;
        }
        let mut srcs = vec![g.players[you].legend.uid];
        srcs.extend(g.players[you].gear.iter().map(|x| x.uid));
        srcs.extend(g.units().iter().filter(|u| u.ctrl == you).map(|u| u.uid));
        srcs.into_iter().any(|s| g.abilities_of(s).iter().any(|e| g.ability_info(you, e).is_ok()))
    }
    fn skip_stop(&self, g: &Game) -> bool {
        let (you, _) = self.seats();
        if self.full_control {
            return false;
        }
        if let Some(top) = g.chain.last() {
            return top.pi == you || top.is_trigger();
        }
        matches!(&g.showdown, Some(sd) if !sd.combat && sd.att == you && sd.plays == 0)
    }
    fn should_stop(&self, g: &Game) -> bool {
        self.human_has_options(g) && !self.skip_stop(g)
    }
    fn act(&mut self, g: &mut Game, a: Action, now: f64) {
        let (you, _) = self.seats();
        if let Err(e) = self.submit(g, rb_engine::replay::Input::Act { p: you, a }) {
            self.sound.play(crate::sound::Sfx::Error);
            self.toast(e, OPP, now);
        }
        self.changed(g, now);
    }
    fn changed(&mut self, g: &mut Game, now: f64) {
        let (you, foe) = self.seats();
        self.last_change = now;
        if !matches!(self.sel, Sel::Inspect(..)) {
            self.sel = Sel::None;
        }
        // effects
        let fxs: Vec<Fx> = g.fx.iter().filter(|f| f.seq >= self.last_fx).cloned().collect();
        self.last_fx = g.fx_n;
        use crate::sound::Sfx;
        let conquered = fxs.iter().any(|f| matches!(f.kind, FxKind::Conquer { .. }));
        for f in &fxs {
            match f.kind {
                FxKind::Play { id, .. } => self.sound.play(match def(id).ctype {
                    CType::Spell => Sfx::PlaySpell,
                    CType::Gear => Sfx::PlayGear,
                    _ => Sfx::PlayUnit,
                }),
                FxKind::Dmg(..) => self.sound.play(Sfx::Hit),
                FxKind::Die { .. } => self.sound.play(Sfx::Die),
                FxKind::Conquer { .. } => self.sound.play(Sfx::Conquer),
                FxKind::Score { .. } if !conquered => self.sound.play(Sfx::Score),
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
            Some(w) if !self.end_sounded => {
                self.end_sounded = true;
                self.sound.play(if w == you || g.same_team(w, you) { Sfx::Win } else { Sfx::Lose });
            }
            None => self.end_sounded = false,
            _ => {}
        }
        // the board's sequence for this batch; a spell's damage, jolts and deaths wait for it to land
        let wait = self.cine_fx(g, &fxs, now);
        let at = |seq: u64| now + wait.get(&seq).copied().unwrap_or(0.0);
        for f in fxs {
            match f.kind {
                FxKind::Enter(uid) => {
                    if !self.cine.hidden.contains_key(&uid) {
                        self.pops.insert(uid, now);
                    }
                }
                FxKind::Dmg(uid, n) => {
                    let t0 = at(f.seq);
                    self.jolts.insert(uid, t0);
                    self.floats.push(Float { uid, text: format!("-{n}"), t0, color: Color32::from_rgb(255, 90, 90) })
                }
                FxKind::Die { uid, name: _, pi } => {
                    if let Some(r) = motion::last(motion::uid(uid)).or_else(|| self.rects.get(&uid).copied()) {
                        let id = self.rect_ids.get(&uid).copied().unwrap_or(Cid::named("Recruit"));
                        self.ghosts.push(Ghost { rect: r, id, t0: at(f.seq), mine: pi == you, seed: uid });
                    }
                }
                FxKind::Play { pi, id } if pi != you => self.spot = Some((id, now)),
                FxKind::Score { pi, bf } => {
                    // the point flies from the battlefield it came from
                    if let Some(i) = bf {
                        self.sparks.push((i, pi, now));
                        if let Some(r) = motion::anchor_at(motion::spot(motion::SCORE, pi)) {
                            let col = if pi == you { ME } else { table_ui::seat_col(g, you, pi) };
                            crate::vfx::burst_later(0.6, crate::vfx::Style::Radiance, r.center(), GOLD2, col, 0.8);
                        }
                    }
                    let land = if bf.is_some() { now + 0.6 } else { now };
                    if self.score_pulse.len() < g.players.len() {
                        self.score_pulse.resize(g.players.len(), -10.0);
                    }
                    for p in 0..g.players.len() {
                        if g.same_team(p, pi) {
                            self.score_pulse[p] = land;
                        }
                    }
                }
                FxKind::Turn(pi) => {
                    self.banner = Some(if pi == you {
                        ("YOUR TURN".into(), ME, now)
                    } else if g.players.len() > 2 {
                        (format!("{}'S TURN", g.players[pi].name.to_uppercase()), table_ui::seat_col(g, you, pi), now)
                    } else {
                        ("OPPONENT'S TURN".into(), OPP, now)
                    })
                }
                _ => {}
            }
        }
        let fresh: Vec<LogEntry> = g.log.iter().filter(|l| l.n >= self.last_log_n).cloned().collect();
        self.last_log_n = g.log_n;
        let imp = |t: &str| {
            [
                "scores",
                "score ",
                "Combat",
                "conquer",
                "burn",
                "win",
                "dies",
                "returns to",
                "hide",
                "recalled",
                "fizzles",
                "instead",
                "trash",
            ]
            .iter()
            .any(|k| t.contains(k))
        };
        let other = |l: &LogEntry| l.pi.is_some_and(|p| p != you);
        let shown: Vec<&LogEntry> =
            fresh.iter().filter(|l| !l.text.starts_with('—') && (other(l) || imp(&l.text))).collect();
        for l in shown.iter().rev().take(3).rev() {
            let c = self.card_in(&l.text);
            let col = match l.pi {
                Some(p) if p != you && p < g.players.len() => table_ui::seat_col(g, you, p),
                _ => ME,
            };
            self.toast_card(l.text.clone(), col, now, c);
        }
        let _ = foe;
    }
    /// The AI's level for the game on screen: league opponents are always Normal.
    fn ai_level(&self) -> ai::Level {
        if self.mtch.as_ref().is_some_and(|m| m.league.is_some()) {
            ai::Level::Normal
        } else {
            self.level
        }
    }
    fn tick(&mut self, g: &mut Game, now: f64) {
        let (you, foe) = self.seats();
        // a game under way has first call on the processor
        if g.winner.is_none() && !self.moms.is_empty() {
            self.drop_unfinished_momentum();
        }
        // the board is still telling what just happened (a champion's entrance, a spell landing):
        // the AI and your automatic passes wait for it (not with a friend: their moves come when they come)
        if self.mp.is_none() && self.cine.patient && now < self.cine.busy_until {
            return;
        }
        if self.puzzle.is_some() {
            return self.puzzle_tick(g, now);
        }
        if g.winner.is_some() {
            return;
        }
        if self.table_game() {
            return self.table_tick(g, now);
        }
        if self.mp.is_some() {
            return self.mp_tick(g, now);
        }
        if self.goldfish.is_some() {
            return self.goldfish_tick(g, now);
        }
        // Debug/demo mode: the AI also plays your side (RB_AUTOPLAY=1).
        if std::env::var("RB_AUTOPLAY").is_ok() && now - self.last_change > 0.7 {
            let human_turn = g.pending_req().is_some_and(|r| r.player() == you)
                || (g.phase == Phase::Mulligan && !g.mull[you])
                || g.priority == Some(you);
            if human_turn {
                ai::ai_step(g);
                self.changed(g, now);
                return;
            }
        }
        let since = now - self.last_change;
        if let Some(req) = g.pending_req().cloned() {
            if req.player() == foe && since > 0.45 {
                let pol = ai::Policy::new(self.ai_level());
                ai::ai_step_with(g, [&pol, &pol]);
                self.changed(g, now);
            }
            return;
        }
        let pol = ai::Policy::new(self.ai_level());
        if g.phase == Phase::Mulligan {
            if g.mull[you] && !g.mull[foe] {
                let a = ai::ai_act_with(g, foe, &pol);
                let _ = g.dispatch(foe, a);
                self.changed(g, now);
            }
            return;
        }
        if g.priority == Some(foe) {
            let delay = if !g.chain.is_empty() {
                0.55
            } else if g.showdown.is_some() {
                0.6
            } else {
                0.8
            };
            // think on a worker thread straight away (Hard takes up to about a second), and play the
            // move once the pause for reading has passed: the thinking hides inside that pause
            let key = g.log_n;
            match &self.thinking {
                None => {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let gc = g.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(ai::ai_act_with(&gc, foe, &pol));
                    });
                    self.thinking = Some((rx, key));
                }
                Some((rx, k)) => {
                    if *k != key {
                        self.thinking = None;
                        return;
                    }
                    if since <= delay {
                        return;
                    }
                    let Ok(a) = rx.try_recv() else { return };
                    self.thinking = None;
                    if g.dispatch(foe, a).is_err() {
                        let fb =
                            if !g.chain.is_empty() || g.showdown.is_some() { Action::Pass } else { Action::EndTurn };
                        let _ = g.dispatch(foe, fb);
                    }
                    self.changed(g, now);
                }
            }
            return;
        }
        if g.priority == Some(you) && (!g.chain.is_empty() || g.showdown.is_some()) && !self.should_stop(g) {
            let top_ai = g.chain.last().is_some_and(|t| t.pi == foe);
            if since > if top_ai { 0.9 } else { 0.3 } {
                let _ = g.dispatch(you, Action::Pass);
                self.changed(g, now);
            }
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
        if touched {
            *t = true;
        }
        if *mode == Mode::HideBf {
            return None;
        }
        if !info.ok {
            *mode = Mode::None;
            return None;
        }
        if p.discount && p.discard.is_none() {
            *mode = Mode::Discard;
            return None;
        }
        if info.sac.is_some() && p.sac.is_none() {
            *mode = Mode::Sac;
            return None;
        }
        if let Some(tg) = &info.tg {
            if p.targets.len() < tg.n.min(tg.options.len()) {
                *mode = Mode::Tg;
                return None;
            }
        }
        if let Some(l) = &info.locs {
            if l.len() > 1 && p.loc.is_none() {
                *mode = Mode::Loc;
                return None;
            }
        }
        *mode = Mode::Ready;
        let _ = g;
        if *t {
            return self.commit_action();
        }
        None
    }
    fn commit_action(&mut self) -> Option<Action> {
        let Sel::Card { card, from_hidden, info, p, .. } = &self.sel else { return None };
        let a = Action::Play {
            uid: if from_hidden.is_some() { None } else { Some(card.uid) },
            from_hidden: *from_hidden,
            loc: info.locs.as_ref().map(|l| p.loc.or_else(|| (l.len() == 1).then(|| l[0])).unwrap_or(Dest::Base)),
            targets: p.targets.clone(),
            accelerate: p.accelerate && info.can_accel,
            discount: p.discount,
            discard_uid: p.discard,
            sac: p.sac,
        };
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
    fn sel_picked(&self) -> Vec<u32> {
        match &self.sel {
            Sel::Card { p, .. } => p.targets.iter().copied().chain(p.sac).collect(),
            _ => vec![],
        }
    }
    fn sel_units(&self) -> Vec<u32> {
        if let Sel::Units(v) = &self.sel {
            v.clone()
        } else {
            vec![]
        }
    }
    fn dest_ok(&self, g: &Game, d: Dest) -> bool {
        match &self.sel {
            Sel::Card { info, mode: Mode::Loc | Mode::Ready, .. } if info.ok => {
                info.locs.as_ref().is_some_and(|l| l.contains(&d))
            }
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
                        Sel::Ability { entry, .. } => {
                            act = Some(Action::Ability {
                                payer: entry.payer,
                                src: entry.src,
                                idx: entry.idx,
                                targets: vec![uid],
                            });
                            self.sel = Sel::None;
                        }
                        Sel::Card { p, mode, .. } => {
                            if *mode == Mode::Sac {
                                p.sac = Some(uid);
                            } else if let Some(i) = p.targets.iter().position(|x| *x == uid) {
                                p.targets.remove(i);
                            } else {
                                p.targets.push(uid);
                            }
                            act = self.advance(g, true, now);
                        }
                        _ => {}
                    }
                } else if let Some(u) = g.unit(uid).cloned() {
                    if dropped {
                        if let Some(Dest::Bf(i)) = g.loc_of(uid).map(|l| match l {
                            Loc::Bf(i) => Dest::Bf(i),
                            Loc::Base(_) => Dest::Base,
                        }) {
                            return self.on_hit(g, Hit::Bf(i), now, true);
                        }
                    }
                    if u.ctrl == you && g.is_open_main(you) && !u.exhausted {
                        if let Sel::Units(v) = &mut self.sel {
                            if let Some(i) = v.iter().position(|x| *x == uid) {
                                v.remove(i);
                                if v.is_empty() {
                                    self.sel = Sel::None;
                                }
                            } else {
                                v.push(uid);
                            }
                        } else {
                            self.sel = Sel::Units(vec![uid]);
                        }
                    } else {
                        self.sel = Sel::Inspect(u.id, Some(uid));
                    }
                } else if let Some(x) = g.gear(uid) {
                    self.sel = Sel::Inspect(x.id, Some(uid));
                }
            }
            Hit::Bf(i) | Hit::Fd(i) if self.dest_ok(g, Dest::Bf(i)) => match &mut self.sel {
                Sel::Card { mode: Mode::HideBf, card, .. } => {
                    act = Some(Action::Hide { uid: card.uid, bf: i });
                    self.sel = Sel::None;
                }
                Sel::Card { p, .. } => {
                    p.loc = Some(Dest::Bf(i));
                    act = self.commit_action();
                }
                Sel::Units(us) => {
                    act = Some(Action::Move { uids: us.clone(), dest: Dest::Bf(i) });
                    self.sel = Sel::None;
                }
                _ => {}
            },
            Hit::Fd(i) => {
                if let Some(f) = &g.bfs[i].facedown {
                    if f.owner == you {
                        let c = f.card.clone();
                        self.select_card(g, c, Some(i), now);
                        return;
                    }
                }
                self.sel = Sel::None;
            }
            Hit::Bf(i) => {
                if dropped {
                    if let Sel::Card { mode: Mode::Ready, .. } = self.sel {
                        act = self.commit_action();
                    }
                } else if matches!(self.sel, Sel::Units(_)) {
                    self.toast("Those units can't move there".into(), OPP, now);
                } else {
                    self.sel = Sel::Inspect(g.bfs[i].id, None);
                }
            }
            Hit::Base => {
                if self.dest_ok(g, Dest::Base) {
                    match &mut self.sel {
                        Sel::Card { p, .. } => {
                            p.loc = Some(Dest::Base);
                            act = self.commit_action();
                        }
                        Sel::Units(us) => {
                            act = Some(Action::Move { uids: us.clone(), dest: Dest::Base });
                            self.sel = Sel::None;
                        }
                        _ => {}
                    }
                } else if dropped {
                    if let Sel::Card { mode: Mode::Ready, .. } = self.sel {
                        act = self.commit_action();
                    }
                }
            }
            Hit::Hand(uid) => {
                if let Sel::Card { mode: Mode::Discard, card, info, p, .. } = &mut self.sel {
                    if uid != card.uid && info.discard_opts.contains(&uid) {
                        p.discard = Some(uid);
                        act = self.advance(g, true, now);
                        return self.finish(g, act, now);
                    }
                }
                if let Sel::Card { card, from_hidden: None, mode, .. } = &self.sel {
                    if card.uid == uid {
                        if *mode == Mode::Ready {
                            act = self.commit_action();
                        } else {
                            self.sel = Sel::None;
                        }
                        return self.finish(g, act, now);
                    }
                }
                if let Some(c) = g.card_in_hand(you, uid) {
                    self.select_card(g, c, None, now);
                }
            }
            Hit::Legend(pi) => {
                self.sel = Sel::Inspect(g.players[pi].legend.id, Some(g.players[pi].legend.uid));
            }
            Hit::Chain(i) => {
                if let Some(it) = g.chain.get(i) {
                    if let ChainKind::Spell { card, .. } = &it.kind {
                        self.sel = Sel::Inspect(card.id, None);
                    }
                }
            }
            Hit::Btn(b) => {
                act = self.on_btn(g, b, now);
            }
            Hit::Pick(uid) => self.on_pick(g, uid, now),
            Hit::PickLoc(d) => {
                self.pick_loc = Some(d);
            }
        }
        self.finish(g, act, now);
    }
    fn finish(&mut self, g: &mut Game, act: Option<Action>, now: f64) {
        if let Some(a) = act {
            self.act(g, a, now);
        }
    }
    fn on_pick(&mut self, g: &Game, uid: u32, now: f64) {
        match g.pending_req() {
            Some(Req::Discard { n, .. }) => {
                if let Some(i) = self.pick.iter().position(|x| *x == uid) {
                    self.pick.remove(i);
                } else if self.pick.len() < *n {
                    self.pick.push(uid);
                }
            }
            Some(Req::PickUnit { .. }) | Some(Req::PickCard { .. }) => {
                self.pick = vec![uid];
            }
            Some(Req::Assign { list, total, .. }) => {
                let amt = |m: &Vec<(u32, i32)>, id: u32| m.iter().filter(|e| e.0 == id).map(|e| e.1).sum::<i32>();
                let used: i32 = self.amap.iter().map(|e| e.1).sum();
                let left = total - used;
                let Some(x) = list.iter().find(|x| x.uid == uid) else { return };
                if left <= 0 {
                    self.toast("All damage is assigned. Confirm or reset.".into(), OPP, now);
                    return;
                }
                if list.iter().all(|y| amt(&self.amap, y.uid) >= y.lethal) {
                    self.amap.push((uid, left));
                    return;
                }
                if amt(&self.amap, uid) >= x.lethal {
                    self.toast(format!("{} already has lethal damage", x.name), OPP, now);
                    return;
                }
                if !x.tank && list.iter().any(|y| y.tank && amt(&self.amap, y.uid) < y.lethal) {
                    self.toast("Tank units must be assigned lethal damage first".into(), OPP, now);
                    return;
                }
                let add = (x.lethal - amt(&self.amap, uid)).min(left);
                self.amap.push((uid, add));
            }
            None if g.phase == Phase::Mulligan => {
                if let Some(i) = self.pick.iter().position(|x| *x == uid) {
                    self.pick.remove(i);
                } else if self.pick.len() < 2 {
                    self.pick.push(uid);
                }
            }
            _ => {}
        }
    }
    fn on_btn(&mut self, g: &mut Game, b: Btn, now: f64) -> Option<Action> {
        let (you, _) = self.seats();
        if self.puzzle.is_some()
            && matches!(
                b,
                Btn::Menu | Btn::ToMenu | Btn::PzRestart | Btn::PzShow | Btn::PzNext | Btn::PzBack | Btn::PzHand
            )
        {
            self.on_puzzle_game_btn(g, b, now);
            return None;
        }
        match b {
            Btn::Main => {
                if g.pending.is_none() && g.has_priority(you) {
                    self.sel = Sel::None;
                    return Some(if !g.chain.is_empty() || g.showdown.is_some() {
                        Action::Pass
                    } else {
                        Action::EndTurn
                    });
                }
            }
            Btn::Play => {
                if let Sel::Card { p, mode, .. } = &mut self.sel {
                    if *mode == Mode::Loc {
                        p.loc = Some(Dest::Base);
                    }
                    return self.commit_action();
                }
            }
            Btn::Hide => {
                if let Sel::Card { hide: Ok(bfs), card, mode, .. } = &mut self.sel {
                    if bfs.len() == 1 {
                        let a = Action::Hide { uid: card.uid, bf: bfs[0] };
                        self.sel = Sel::None;
                        return Some(a);
                    }
                    *mode = Mode::HideBf;
                }
            }
            Btn::Cancel => self.sel = Sel::None,
            Btn::SoundMute | Btn::SoundVol(_) => self.sound_btn(b),
            Btn::Accel => {
                if let Sel::Card { p, .. } = &mut self.sel {
                    p.accelerate = !p.accelerate;
                }
            }
            Btn::Disc => {
                if let Sel::Card { p, mode, .. } = &mut self.sel {
                    p.discount = !p.discount;
                    p.discard = None;
                    *mode = Mode::None;
                }
                return self.advance(g, false, now);
            }
            Btn::Ab(i) => {
                let e = self.last_abil.get(i).cloned()?;
                match g.ability_info(you, &e) {
                    Err(m) => self.toast(m, OPP, now),
                    Ok(Some(tg)) => self.sel = Sel::Ability { entry: e, tg },
                    Ok(None) => {
                        self.sel = Sel::None;
                        return Some(Action::Ability { payer: e.payer, src: e.src, idx: e.idx, targets: vec![] });
                    }
                }
            }
            Btn::Log | Btn::Help | Btn::Pile(..) => {
                self.overlay = if self.overlay == Some(b) { None } else { Some(b) };
                self.log_scroll = 0.0;
            }
            Btn::Recap => self.open_recap(),
            Btn::RMoment(k) => self.go_to_moment(Some(k as usize), now),
            Btn::RecapWatch => self.go_to_moment(None, now),
            Btn::RecapTab(k) => self.set_recap_tab(k),
            Btn::RvMove(k) => self.go_to_key(k as usize, now),
            Btn::CloseOverlay => self.overlay = None,
            Btn::FullCtl => self.full_control = !self.full_control,
            Btn::FxLight => {
                let mut s = self.sound.settings;
                s.light_fx = !s.light_fx;
                self.sound.set(s);
                crate::vfx::set_quality(if s.light_fx {
                    crate::vfx::Quality::Light
                } else {
                    crate::vfx::Quality::Full
                });
            }
            Btn::Menu | Btn::ToMenu if self.mtch.as_ref().is_some_and(|m| m.league.is_some()) => {
                self.record_game(g);
                self.keep_last(g);
                self.overlay = None;
                self.league_after_game(now);
            }
            Btn::Menu | Btn::ToMenu => {
                self.screen = Screen::Menu;
                self.overlay = None;
            }
            Btn::Concede if self.table_game() => {
                let armed = self.table.as_ref().is_some_and(|t| t.concede_armed);
                if !armed {
                    if let Some(t) = self.table.as_mut() {
                        t.concede_armed = true;
                    }
                } else {
                    if let Some(t) = self.table.as_mut() {
                        t.concede_armed = false;
                    }
                    let you = self.seat;
                    if let Err(e) = self.submit(g, rb_engine::replay::Input::Act { p: you, a: Action::Concede }) {
                        self.toast(e, OPP, now);
                    }
                    self.changed(g, now);
                }
            }
            Btn::TblAgain => {
                self.save_live(g, now);
                if self.table.as_ref().and_then(|t| t.net.as_ref()).is_some_and(|n| n.hosting()) {
                    self.party_lobby();
                }
                if let Some(t) = self.table.as_mut() {
                    t.playing = false;
                }
                self.screen = Screen::Table;
            }
            Btn::TblToAi(_) => {
                let _ = self.on_party_btn(b, now);
            }
            Btn::Concede => {
                let armed = self.mp.as_ref().is_some_and(|m| m.leave_armed);
                if armed {
                    self.mp_concede(g);
                } else if let Some(m) = self.mp.as_mut() {
                    m.leave_armed = true;
                }
            }
            Btn::Chat | Btn::ChatQuick(_) | Btn::ChatSend | Btn::MpLeave | Btn::MpLobby => {
                self.record_game(g);
                self.keep_last(g);
                self.on_mp_btn(b, now)
            }
            Btn::MullConfirm => {
                let a = Action::Mulligan(self.pick.clone());
                self.pick.clear();
                return Some(a);
            }
            Btn::PDone => {
                let v = self.pick.clone();
                self.respond(g, Ans::Cards(v), now);
            }
            Btn::PYes => self.respond(g, Ans::Bool(true), now),
            Btn::PMode(i) => self.respond(g, Ans::Mode(i as usize), now),
            Btn::PNo => self.respond(g, Ans::Bool(false), now),
            Btn::PSkip => self.respond(g, Ans::Uid(None), now),
            Btn::PConfirm => match g.pending_req() {
                Some(Req::PickLoc { .. }) => {
                    if let Some(d) = self.pick_loc {
                        self.respond(g, Ans::Loc(d), now);
                    }
                }
                _ => {
                    let v = self.pick.first().copied();
                    self.respond(g, Ans::Uid(v), now);
                }
            },
            Btn::AReset => self.amap.clear(),
            Btn::AAuto => {
                if let Some(Req::Assign { list, total, .. }) = g.pending_req() {
                    self.amap = auto_assign(list, *total);
                }
            }
            Btn::ADone => {
                if let Some(Req::Assign { list, total, .. }) = g.pending_req().cloned() {
                    let mut merged: Vec<(u32, i32)> = vec![];
                    for (u, n) in &self.amap {
                        if let Some(e) = merged.iter_mut().find(|e| e.0 == *u) {
                            e.1 += n;
                        } else {
                            merged.push((*u, *n));
                        }
                    }
                    match assign_error(&list, total, &merged) {
                        Some(e) => self.toast(e.into(), OPP, now),
                        None => self.respond(g, Ans::Assign(merged), now),
                    }
                }
            }
            Btn::Start | Btn::Again => self.start_match(now),
            Btn::Goldfish(f) => {
                if let Some(lib) = self.goldfish.as_ref().map(|x| x.lib) {
                    self.start_goldfish(lib, f == 0, now);
                }
            }
            Btn::GoldfishDone => {
                if let Some(x) = self.goldfish.take() {
                    self.deck_sel = x.lib.min(self.library.len().saturating_sub(1));
                }
                self.screen = Screen::Decks;
                self.deck_for = None;
                self.overlay = None;
            }
            Btn::NextGame | Btn::MatchQuit => {
                self.record_game(g);
                self.keep_last(g);
                self.on_match_btn(b, now)
            }
            Btn::First(f) => self.first_pref = f,
            _ => {}
        }
        None
    }
    #[cfg(test)]
    fn on_btn_for_test(&mut self, b: Btn, now: f64) {
        let mut g = self.g.take().unwrap();
        let _ = self.on_btn(&mut g, b, now);
        if self.g.is_none() {
            self.g = Some(g);
        }
    }
    fn respond(&mut self, g: &mut Game, a: Ans, now: f64) {
        let (you, _) = self.seats();
        self.pick.clear();
        self.amap.clear();
        self.pick_loc = None;
        self.prompt_key = None;
        // (the next prompt's cards start at the top)
        self.ph.scroll.remove(&phone::pg::PROMPT);
        if let Err(e) = self.submit(g, rb_engine::replay::Input::Ans { p: you, a }) {
            self.toast(e, OPP, now);
        }
        self.changed(g, now);
    }
}

// ============================================================================ eframe
impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.frame_ui(ui, frame);
        if crate::platform::PHONE {
            // iPhone: egui has no clipboard there, so copies go to UIPasteboard
            let copies: Vec<String> = ui.ctx().output(|o| {
                o.commands
                    .iter()
                    .filter_map(|c| if let egui::OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None })
                    .collect()
            });
            for c in copies {
                crate::platform::copy(&c);
            }
            // the screen stays on while a long run goes (it pauses when the app is closed)
            crate::platform::keep_screen_on(
                self.theory.as_ref().is_some_and(|t| t.running()) || self.speed_job.is_some(),
            );
            // the app can be closed at any moment once it's in the background: save a game in progress now
            let focused = ui.ctx().input(|i| i.focused);
            if !focused && self.was_focused {
                if let Some(g) = self.g.as_ref() {
                    self.snapshot_live(g);
                }
            }
            self.was_focused = focused;
        }
    }
    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        [0.02, 0.063, 0.078, 1.0]
    }
    /// Closing the window mid-game still saves its replay.
    #[cfg(not(target_os = "ios"))]
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(g) = self.g.take() {
            self.save_live(&g, 0.0);
        }
        self.train.close();
    }
    #[cfg(target_os = "ios")]
    fn on_exit(&mut self) {
        if let Some(g) = self.g.take() {
            self.save_live(&g, 0.0);
        }
        self.train.close();
    }
}

impl App {
    fn frame_ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let (you, _) = self.seats();
        let ctx = ui.ctx().clone();
        let now = self.scene_clock(ctx.input(|i| i.time));
        motion::frame(now, ctx.content_rect().size());
        let q = if self.sound.settings.light_fx { crate::vfx::Quality::Light } else { crate::vfx::Quality::Full };
        if crate::vfx::quality() != q {
            crate::vfx::set_quality(q);
        }
        crate::vfx::frame(now, ctx.content_rect());
        self.cine_tick(now);
        crate::art::pump(&ctx);
        if self.screen == Screen::Builder && (crate::prices::status().2 || crate::webdecks::status().2) {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
        // a theorycraft run finishing in the background
        if let Some((m, c)) = self.theory.as_mut().and_then(|t| t.poll()) {
            self.toast(m, c, now);
        }
        self.poll_upgrade(now);
        self.poll_train(&ctx, now);
        self.poll_mp(now);
        self.poll_party(now);
        self.poll_speed(&ctx, now);
        self.poll_meta_view(&ctx);
        self.poll_top_view(&ctx);
        // the game log and piles belong to a game or replay: they don't follow you to other screens
        if !matches!(self.screen, Screen::Game | Screen::Replay)
            && matches!(self.overlay, Some(Btn::Log) | Some(Btn::Pile(..)) | Some(Btn::Recap))
        {
            self.overlay = None;
        }
        // you sit in seat 0 except with a friend (as the guest) or watching a replay you played from seat 1,
        // however you left those (QA pass 6: the replay viewer's Menu button kept seat 1)
        // a puzzle lives on the game screen: anywhere else, it's over (and a puzzle seats you where its winning side sat)
        if self.puzzle.is_some() && self.screen != Screen::Game {
            self.puzzle = None;
        }
        if self.mp.is_none() && self.screen != Screen::Replay {
            self.seat = self.puzzle.as_ref().map_or(0, |r| r.p.me);
        }
        self.poll_match();
        self.poll_live(now);
        if self.mp.as_ref().is_some_and(|m| !m.connected) {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let view = ui.max_rect();
        let resp = ui.interact(view, ui.scope_id().with("canvas"), Sense::click_and_drag());
        let painter = ui.painter().clone();
        // the board shakes with big hits (the whole layer; hit areas stay put, a few points at most)
        let in_game = matches!(self.screen, Screen::Game | Screen::Replay);
        let off = if in_game { crate::vfx::shake_offset() } else { Vec2::ZERO };
        ctx.set_transform_layer(ui.layer_id(), egui::emath::TSTransform::from_translation(off));
        if in_game {
            // the air over the board takes the battlefields' colours
            if let Some(g) = self.g.as_ref().filter(|_| self.screen == Screen::Game) {
                let col = |i: usize| {
                    let d = g.bfs.get(i).map(|b| def(b.id));
                    cine::theme_of(d.map_or(Cid::named("Recruit"), |d| d.id)).c2
                };
                crate::vfx::ambient(if self.form.phone() { 14 } else { 26 }, col(0), col(1));
            }
        } else {
            crate::vfx::ambient(0, Color32::BLACK, Color32::BLACK);
            crate::vfx::clear();
            self.cine.reset();
        }
        // phone or desktop layouts, by the window's size; on a phone everything stays in the safe area
        self.form = phone::form_of(view);
        background(&painter, view, now, self.form.phone());
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Touch { .. }))) {
            phone::set_touch(true);
        }
        let touch = phone::touch();
        // a held finger shouldn't click when it lifts (holding is how you read a card)
        let hold = if touch { 0.42 } else { 0.8 };
        if ctx.options(|o| o.input_options.max_click_duration) != hold {
            ctx.options_mut(|o| o.input_options.max_click_duration = hold);
        }
        let full = if self.form.phone() { phone::safe(&ctx, view) } else { view };
        // the phone's game style, and where a finger is pressing (not dragging) for buttons that sink
        let press = if self.form.phone() {
            ctx.input(|i| {
                if i.pointer.primary_down() && !i.pointer.is_decidedly_dragging() {
                    i.pointer.latest_pos()
                } else {
                    None
                }
            })
        } else {
            None
        };
        crate::draw::set_game_style(true, press);
        // debug: RB_HOVER="x,y" pretends the pointer rests there (screenshots of hover states and tips)
        let fake = std::env::var("RB_HOVER").ok().and_then(|v| {
            let (a, b) = v.split_once(',')?;
            Some(pos2(a.trim().parse().ok()?, b.trim().parse().ok()?))
        });
        // (a screenshot scene of a finger on the board points it at a piece: RB_FINGER)
        let fake = fake.or_else(|| {
            let h = self.scene_finger?;
            self.last_hits.iter().rev().find(|x| x.1 == h).map(|x| x.0.center())
        });
        self.fake_at = fake;
        // with fingers there's only "hover" while one is down
        let hp = fake
            .or_else(|| ctx.input(|i| if touch && !i.pointer.primary_down() { None } else { i.pointer.hover_pos() }));
        self.cur_hover = hp.and_then(|p| phone::pick(p, &self.last_hits));
        let mut fr = Frame::default();
        let mut g_opt = self.g.take();
        // menu screens sit under the section bar; a game in progress takes the whole window
        let nav = self.tab();
        if nav.is_none() {
            self.ph.more = false;
        }
        let page = match nav {
            Some(_) if self.form.phone() => self.phone_page(full),
            Some(_) => Rect::from_min_max(pos2(full.left(), full.top() + NAV_H), full.max),
            None => full,
        };
        match self.screen {
            Screen::Menu => self.draw_menu(&painter, page, now, &mut fr),
            Screen::Decks => self.draw_decks(&painter, page, now, &mut fr),
            Screen::Builder => self.draw_builder(&painter, page, now, &mut fr),
            Screen::Theory => self.draw_theory(&painter, page, now, &mut fr),
            Screen::Setup => self.draw_setup(&painter, full, now, &mut fr),
            Screen::Sideboard => self.draw_sideboard(&painter, full, now, &mut fr),
            Screen::Game => {
                if let Some(g) = &g_opt {
                    // a new game opens with the decks being shuffled
                    if g.turn_num == 0 && self.shuffled != Some(g.seed) {
                        self.shuffled = Some(g.seed);
                        self.sound.play(crate::sound::Sfx::Shuffle);
                    }
                    self.draw_game(&ctx, &painter, full, g, now, &mut fr)
                }
            }
            Screen::Replays => self.draw_replays(&painter, page, now, &mut fr),
            Screen::Replay => {
                if let Some(v) = &self.viewer {
                    self.draw_game(&ctx, &painter, full, v.game(), now, &mut fr)
                }
            }
            Screen::Mp => self.draw_mp(&painter, page, now, &mut fr),
            Screen::Stats => self.draw_stats(&painter, page, &mut fr),
            Screen::MetaUpdate => self.draw_meta_update(&painter, page, &mut fr),
            Screen::TopUpdate => self.draw_top_update(&painter, page, &mut fr),
            Screen::Table => self.draw_table(&painter, page, now, &mut fr),
            Screen::League => self.draw_league(&painter, page, now, &mut fr),
            Screen::Puzzles => self.draw_puzzles(&painter, page, now, &mut fr),
            Screen::Upgrade => self.draw_upgrade(&painter, page, now, &mut fr),
            Screen::Train => self.draw_train(&painter, page, now, &mut fr),
        }
        // a phone: a new screen fades in (a game's quick transition, not a cut)
        if self.form.phone() {
            let key = (self.screen, self.ph.deck_open, self.ph.sub);
            if self.ph.seen != Some(key) {
                if self.ph.seen.is_some() {
                    self.ph.trans = now;
                }
                self.ph.seen = Some(key);
            }
            let t = ((now - self.ph.trans) / 0.24) as f32;
            if (0.0..1.0).contains(&t) {
                painter.rect_filled(
                    page.expand(2.0),
                    0.0,
                    alpha(Color32::from_rgb(15, 17, 21), 0.9 * (1.0 - t).powf(1.7)),
                );
                ctx.request_repaint();
            }
        }
        if let Some(t) = nav {
            if self.form.phone() {
                let dialog = fr.hits.iter().any(|h| h.2);
                self.draw_phone_nav(&painter, view, full, t, now, &mut fr);
                if dialog && !self.ph.more {
                    let bar = if self.form == Form::Tall {
                        Rect::from_min_max(pos2(view.left(), full.bottom() - phone::TAB_H), view.max)
                    } else {
                        Rect::from_min_max(view.min, pos2(full.left() + phone::RAIL_W, view.bottom()))
                    };
                    painter.rect_filled(bar, 0.0, alpha(BG0, 0.82));
                }
            } else {
                let bar = self.draw_nav(&painter, full, t, now, &mut fr);
                // under a dialog the bar dims with the page, and its clicks are held back with the page's
                if fr.hits.iter().any(|h| h.2) {
                    painter.rect_filled(bar, 0.0, alpha(BG0, 0.82));
                }
            }
        }
        if self.upd {
            self.draw_updates(&painter, full, &mut fr);
        }
        // with a friend: chat over the lobby and match screens (the game draws its own), and the connection banner
        if self.mp.is_some() {
            if self.overlay == Some(Btn::Chat) && self.screen != Screen::Game {
                self.draw_chat(&painter, full, &mut fr);
            }
            self.draw_mp_banner(&painter, full, now);
        }
        // hover help: the last tip under a resting pointer
        if let Some(hpos) = hp {
            let still =
                fake.is_some() || ctx.input(|i| i.pointer.time_since_last_movement()) > if touch { 0.4 } else { 0.35 };
            // under a pop-up, only its own buttons may show help
            let modal = fr.hits.iter().any(|h| h.2);
            let over_modal = fr.hits.iter().any(|(r, _, m)| *m && r.contains(hpos));
            if let Some((tr, text)) =
                fr.tips.iter().rev().find(|(r, _)| r.contains(hpos)).filter(|_| !modal || over_modal)
            {
                if still {
                    draw_tip(&painter, full, hpos, *tr, text);
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_millis(120));
                }
            }
        }
        // a phone: press and hold a card on a menu screen to read it
        if self.form.phone() && !matches!(self.screen, Screen::Game | Screen::Replay) {
            self.hold_cat_reader(&ctx, &painter, full);
        }
        // ---------------- input
        let pointer = ctx.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()));
        let top_hit = |pos: Pos2, hits: &Vec<(Rect, Hit, bool)>| -> Option<Hit> { phone::pick(pos, hits) };
        if resp.clicked() {
            if let Some(Hit::Btn(_)) = pointer.and_then(|pos| top_hit(pos, &fr.hits)) {
                self.sound.play(crate::sound::Sfx::Click);
            }
        }
        // phone pages scroll under a finger
        // (phone pages scroll; on desktop only a prompt with more cards than fit registers one)
        if !fr.pages.is_empty() {
            self.phone_scroll(&ctx, pointer, &fr.pages);
        }
        // the section bar and its sound control work the same on every menu screen (and More, and card art from it)
        let shell_click = if nav.is_some() && resp.clicked() {
            match pointer.and_then(|pos| top_hit(pos, &fr.hits)) {
                Some(Hit::Btn(b @ (Btn::Nav(_) | Btn::SoundMute | Btn::SoundVol(_) | Btn::PhMore))) => Some(b),
                Some(Hit::Btn(Btn::ArtToggle)) if self.ph.more => Some(Btn::ArtToggle),
                Some(Hit::Btn(Btn::Upd(5))) if self.ph.more => Some(Btn::Upd(5)),
                _ => None,
            }
        } else {
            None
        };
        // a finger on the game board has its own taps (see touch.rs)
        let fingers = touch && self.screen == Screen::Game && !self.upd;
        let clicked = if fingers { self.touch_tap(&ctx, now).is_some() } else { resp.clicked() };
        // the phone board's drawer: ☰ opens and closes it, anything chosen in it closes it
        if self.form.phone() && matches!(self.screen, Screen::Game | Screen::Replay) && clicked {
            match pointer.and_then(|pos| top_hit(pos, &fr.hits)) {
                Some(Hit::Btn(Btn::PhDrawer)) => {
                    self.ph.drawer = !self.ph.drawer;
                }
                Some(Hit::Btn(Btn::SoundMute | Btn::SoundVol(_))) if self.ph.drawer => {}
                Some(Hit::Btn(_)) if self.ph.drawer => self.ph.drawer = false,
                _ => {}
            }
        }
        if !matches!(self.screen, Screen::Game | Screen::Replay) {
            self.ph.drawer = false;
        }
        self.poll_content(now);
        if self.upd {
            self.updates_input(&ctx, now);
            if resp.clicked() {
                if let Some(Hit::Btn(b @ Btn::Upd(_))) = pointer.and_then(|pos| top_hit(pos, &fr.hits)) {
                    self.on_upd_btn(b, now);
                }
            }
        } else if let Some(b) = shell_click {
            match b {
                Btn::Nav(k) => {
                    self.ph.more = false;
                    self.nav_to(Tab::ALL[(k as usize).min(Tab::ALL.len() - 1)], &ctx, now)
                }
                Btn::PhMore => self.ph.more = !self.ph.more,
                Btn::ArtToggle => self.on_menu_btn(Btn::ArtToggle, &ctx, now),
                Btn::Upd(5) => self.open_updates(),
                _ => self.sound_btn(b),
            }
        } else if let Some(g) = g_opt.as_mut().filter(|_| self.screen == Screen::Game) {
            let locked = self.puzzle_locked();
            if fingers {
                self.touch_input(&ctx, g, &fr, now);
            } else if resp.drag_started() && !locked {
                let origin = ctx.input(|i| i.pointer.press_origin()).unwrap_or_default();
                let h = top_hit(origin, &fr.hits);
                match h {
                    Some(Hit::Hand(uid)) if g.pending.is_none() => {
                        if !matches!(&self.sel, Sel::Card { card, .. } if card.uid == uid) {
                            if let Some(c) = g.card_in_hand(you, uid) {
                                self.select_card(g, c, None, now);
                            }
                        }
                        self.drag = h;
                    }
                    Some(Hit::Unit(uid))
                        if g.unit(uid).is_some_and(|u| u.ctrl == you && !u.exhausted)
                            && g.is_open_main(you)
                            && !matches!(self.sel, Sel::Card { .. } | Sel::Ability { .. }) =>
                    {
                        let mut v = self.sel_units();
                        if !v.contains(&uid) {
                            v = vec![uid];
                        }
                        self.sel = Sel::Units(v);
                        self.drag = h;
                    }
                    _ => {}
                }
            }
            if fingers {
            } else if resp.drag_stopped() {
                if self.drag.take().is_some() {
                    if let Some(pos) = pointer {
                        if let Some(h) = top_hit(pos, &fr.hits) {
                            self.on_hit(g, h, now, true);
                        }
                    }
                }
            } else if resp.clicked() {
                if let Some(pos) = pointer {
                    match top_hit(pos, &fr.hits) {
                        Some(h) => self.on_hit(g, h, now, false),
                        None => {
                            if !matches!(self.sel, Sel::None) && g.pending.is_none() {
                                self.sel = Sel::None
                            }
                        }
                    }
                }
            }
            if resp.secondary_clicked() && !touch {
                self.sel = Sel::None;
            }
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.sel = Sel::None;
                self.overlay = None;
            }
            if !locked
                && self.overlay != Some(Btn::Chat)
                && ctx.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter))
                && g.pending.is_none()
            {
                let a = self.on_btn(g, Btn::Main, now);
                self.finish(g, a, now);
            }
            if self.overlay.is_some() {
                let dy = if self.form.phone() { self.scroll_dy(&ctx) } else { ctx.input(|i| i.smooth_scroll_delta.y) };
                self.overlay_scroll(dy);
            }
            self.scene_fx_tick(g, now);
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
        } else if self.screen == Screen::Upgrade {
            self.upgrade_input(&ctx, &resp, pointer, &fr, now);
        } else if self.screen == Screen::Train {
            self.train_input(&ctx, &resp, pointer, &fr, now);
        } else if self.screen == Screen::League {
            self.league_input(&ctx, &resp, pointer, &fr, now);
        } else {
            self.menu_input(ui, &ctx, &resp, pointer, &fr, now);
        }
        if std::mem::take(&mut self.drop_g) {
            g_opt = None;
        }
        if self.g.is_none() {
            self.g = g_opt;
        }
        self.mp_text(ui, &ctx, &fr, now);
        // where the board and the legends were (effects start and land there)
        if let Some(b) = fr.board {
            self.cine.board = b;
        }
        if let Some(g) = &self.g {
            self.cine.legend_at = (0..g.players.len())
                .map(|pi| fr.hits.iter().rev().find(|h| h.1 == Hit::Legend(pi)).map(|h| h.0))
                .collect();
        }
        // remember geometry for next frame (hover + death ghosts)
        self.rects.extend(fr.rects.drain());
        self.rect_ids.extend(fr.ids.drain());
        self.last_hits = fr.hits;
        self.last_abil = fr.abil;
        ctx.set_cursor_icon(if self.drag.is_some() {
            egui::CursorIcon::Grabbing
        } else if self.cur_hover.is_some() {
            egui::CursorIcon::PointingHand
        } else {
            egui::CursorIcon::Default
        });
        self.toasts.retain(|t| now - t.t0 < if self.screen == Screen::Game { 9.0 } else { 4.2 });
        self.floats.retain(|f| now - f.t0 < 1.1);
        self.ghosts.retain(|gh| now - gh.t0 < 0.75);
        self.pops.retain(|_, t| now - *t < 0.6);
        self.jolts.retain(|_, t| now - *t < 0.5);
        self.sparks.retain(|s| now - s.2 < 0.9);
        // repaint: every frame where things move (a game, an animation, a finger down); otherwise a
        // calm 30 a second, which still polls the background work (downloads, theorycraft runs)
        // (QA pass 14: it used to repaint at full speed on every screen, menus included)
        let lively = in_game
            || motion::busy()
            || crate::vfx::busy()
            || !self.toasts.is_empty()
            || ctx.input(|i| i.pointer.any_down() || i.pointer.is_moving());
        if lively {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
    }
}

#[cfg(test)]
mod tests;
