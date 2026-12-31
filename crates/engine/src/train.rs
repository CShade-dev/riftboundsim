//! Training the position judge (`brain`) by self-play: what the app's Train page runs overnight.
//!
//! Rounds of practice and an exam (`run`):
//! 1. **Practice.** Every core plays quick games between the meta decks, picking whole turns by the
//!    learner's own judgment (`AiParams::brain`): as it judges better, the games it learns from
//!    get better. A fifth are plain Normal's, for breadth. It studies them as they come in, each
//!    result tempered by how the turns after were judged (`temper`).
//! 2. **Exam.** First a quick check: thousands of quick games against the best network so far. If
//!    that looks promising, Hard with the learner plays Hard with the best on fresh games, same
//!    seeds from both seats, a quarter of them with decks it never practised. Only a clear win
//!    counts; then the learner becomes the best. Otherwise nothing changes and it goes on learning.
//! 3. A new best also plays the original Hard (hand-set weights): the strength shown.
//!
//! Everything is saved as it goes (`Store`), so a run can stop at any time and pick up later.

use crate::ai::{self, Level, Policy};
use crate::belief::Rng;
use crate::brain::{self, Net, Pos, Trainer, BATCH};
use crate::cards::DeckList;
use crate::game::Game;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

/// One training game: some odd moves up to a random turn, then both sides play it out by `pol`.
/// Returns the positions at each turn change after the odd moves stop, from both sides.
///
/// The odd moves are the point: without them the network only ever sees what the AI already does,
/// learns what goes along with winning rather than what causes it, and a search then walks into
/// its blind spots (the fitted weights of November won 28.6% that way).
pub fn self_play(decks: [&DeckList; 2], seed: u64, pol: &Policy, odd: f64) -> Vec<Pos> {
    let mut r = Rng(seed ^ 0x5E1F);
    let mut g = Game::with_decks([decks[0].clone(), decks[1].clone()], ["A", "B"], seed, None);
    g.quiet = true;
    for p in &mut g.players {
        p.human = false;
    }
    let until = r.below(14) as u32;
    let mut out: Vec<(usize, Pos)> = vec![];
    let mut turn = g.turn_num;
    for _ in 0..8000 {
        if g.winner.is_some() || g.turn_num > 60 {
            break;
        }
        let me = g.active;
        let odd_one = g.turn_num <= until && g.is_open_main(me) && r.unit() < odd;
        let mut moved = false;
        if odd_one {
            let c = ai::candidates(&g, me, &pol.p);
            moved = g.dispatch(me, c[r.below(c.len())].clone()).is_ok();
        }
        if !moved && !ai::ai_step_with(&mut g, [pol, pol]) {
            break;
        }
        if g.turn_num != turn {
            turn = g.turn_num;
            if g.winner.is_none() && turn > until {
                for pi in 0..2 {
                    out.push((pi, brain::read(&g, pi)));
                }
            }
        }
    }
    let Some(w) = g.winner else { return vec![] };
    out.into_iter()
        .map(|(pi, mut p)| {
            p.won = f32::from(u8::from(pi == w));
            p.aim = p.won;
            p
        })
        .collect()
}

/// Temper the results of one game's positions (as `self_play` returns them: both sides' in turn)
/// with a judge's reading: each aims at a mix of the next position's reading (`1 - keep`) and the
/// next position's aim; the last at the result.
pub fn temper(v: &mut [Pos], judge: &Net, keep: f32) {
    for i in (0..v.len().saturating_sub(2)).rev() {
        v[i].aim = (1.0 - keep) * judge.chance(&v[i + 2]) + keep * v[i + 2].aim;
    }
}

/// One exam.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Exam {
    /// seconds since 1970
    pub when: u64,
    /// practice games behind the learner
    pub practice: u64,
    /// the learner's wins against the best so far, of `games`
    pub won: u32,
    pub games: u32,
    pub kept: bool,
    /// the new best against the original Hard: wins, games
    #[serde(default)]
    pub original: Option<(u32, u32)>,
    /// only the quick check: it didn't look worth a full exam
    #[serde(default)]
    pub quick: bool,
}
impl Exam {
    pub fn rate(&self) -> f64 {
        self.won as f64 / self.games.max(1) as f64
    }
}
/// Twice the standard error of a win rate.
pub fn margin(won: u32, games: u32) -> f64 {
    let (w, n) = (won as f64, games as f64);
    let p = (w + 1.0) / (n + 2.0);
    2.0 * (p * (1.0 - p) / n.max(1.0)).sqrt()
}

/// What training keeps between runs.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Log {
    pub exams: Vec<Exam>,
    /// practice games and seconds, all runs
    pub games: u64,
    pub secs: u64,
    /// the built-in network this training last met (a newer one takes an exam against the best)
    pub met: u64,
}
/// The folder training lives in: `best.rbb` (what Hard uses), `learner.rbb`, `log.json`.
pub struct Store(pub PathBuf);
impl Store {
    pub fn best_path(&self) -> PathBuf {
        self.0.join("best.rbb")
    }
    pub fn best(&self) -> Option<Net> {
        Net::from_bytes(&std::fs::read(self.best_path()).ok()?)
    }
    fn learner(&self) -> Option<Net> {
        Net::from_bytes(&std::fs::read(self.0.join("learner.rbb")).ok()?)
    }
    pub fn log(&self) -> Log {
        std::fs::read(self.0.join("log.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    fn put(&self, name: &str, b: &[u8]) -> std::io::Result<()> {
        write_whole(&self.0.join(name), b)
    }
    /// Forget all training: Hard goes back to the built-in network.
    pub fn clear(&self) {
        for f in ["best.rbb", "learner.rbb", "log.json"] {
            let _ = std::fs::remove_file(self.0.join(f));
        }
    }
}
/// (written beside and renamed: never half a file)
fn write_whole(p: &Path, b: &[u8]) -> std::io::Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let t = p.with_extension("tmp");
    std::fs::write(&t, b)?;
    std::fs::rename(&t, p)
}

#[derive(Clone, Debug)]
pub struct Settings {
    /// stop after this long (0: when told to)
    pub secs: u64,
    pub threads: usize,
    /// practice between exams, in thread-seconds
    pub practice: f64,
    /// an exam's games: at least (and between looks), at most
    pub exam: (u32, u32),
    /// quick games in the check before an exam
    pub check: u32,
    /// games of a new best against the original Hard
    pub original: u32,
    /// Normal instead of the light Hard, and a small search in exams (tests)
    pub tiny: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            secs: 0,
            threads: 1,
            practice: 3.0 * 3600.0,
            exam: (200, 1600),
            check: 3000,
            original: 400,
            tiny: false,
        }
    }
}

#[derive(Clone, Default)]
pub struct Progress {
    pub phase: Phase,
    /// how far through the phase
    pub frac: f32,
    /// the exam under way: wins, games
    pub exam: (u32, u32),
    pub log: Log,
    /// how often the learner names the winner of positions it hasn't studied, and the hand-set weights
    pub reads: Option<(f32, f32)>,
}
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Phase {
    #[default]
    Practice,
    Check,
    Exam,
    Original,
}
#[derive(Default)]
pub struct Shared {
    pub stop: AtomicBool,
    /// hold still (a game is being played on this computer)
    pub pause: AtomicBool,
    /// practice games this run
    pub games: AtomicU64,
    /// a new best is on disk, not yet picked up
    pub fresh: AtomicBool,
    pub progress: Mutex<Progress>,
    /// Some when it's over: what went wrong, if anything
    pub done: Mutex<Option<Result<(), String>>>,
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
/// Positions kept to study from (about 300 MB), and set aside to check on.
const KEEP: usize = 600_000;
const ASIDE: usize = 20_000;

/// Train until told to stop.
pub fn run(st: &Settings, store: &Store, sh: &Shared) {
    let r = go(st, store, sh);
    *sh.done.lock().unwrap() = Some(r.map_err(|e| format!("Training stopped: couldn't save to disk ({e}).")));
}
fn go(st: &Settings, store: &Store, sh: &Shared) -> std::io::Result<()> {
    let start = Instant::now();
    let meta: Vec<DeckList> = crate::theory::opponents().into_iter().map(|x| x.2).collect();
    let others: Vec<DeckList> = crate::top::entries().iter().filter_map(|e| e.deck().playable().ok()).collect();
    let mut log = store.log();
    let built_in = brain::built_in();
    let mut best: Option<&'static Net> = store.best().map(leak).or(built_in);
    let mut learner = store.learner().or(best.cloned()).unwrap_or_else(|| Net::fresh(now()));
    let mut tr = Trainer::new(now());
    let (mut buf, mut aside): (Vec<Pos>, Vec<Pos>) = (vec![], vec![]);
    let quit = || sh.stop.load(Ordering::Relaxed) || (st.secs > 0 && start.elapsed().as_secs() >= st.secs);
    let show = |f: &dyn Fn(&mut Progress)| f(&mut sh.progress.lock().unwrap());
    show(&|p| p.log = log.clone());
    let mut clock = Instant::now();

    // an app update brought a different built-in network: is it better than what was trained here?
    let id = built_in.map_or(0, |n| n.id());
    if let (Some(b), Some(n)) = (best, built_in.filter(|n| log.met != 0 && n.id() != log.met)) {
        if let Some((won, games)) = exam(Some(n), Some(b), &meta, &others, st, Phase::Exam, sh, &quit) {
            let kept = passed(won, games);
            log.exams.push(Exam { when: now(), practice: 0, won, games, kept, original: None, quick: false });
            if kept {
                best = Some(n);
                learner = n.clone();
                store.put("best.rbb", &n.to_bytes())?;
                sh.fresh.store(true, Ordering::Relaxed);
            }
            log.met = id;
        }
    } else {
        log.met = id;
    }

    while !quit() {
        let had = learner.games;
        for k in 0..STRETCHES {
            if !quit() {
                practice(k, &mut learner, &mut tr, &mut buf, &mut aside, &meta, st, sh, &quit);
            }
        }
        log.games += learner.games - had;
        store.put("learner.rbb", &learner.to_bytes())?;
        log.secs += clock.elapsed().as_secs();
        clock = Instant::now();
        store.put("log.json", &serde_json::to_vec(&log)?)?;
        show(&|p| p.log = log.clone());
        if quit() {
            break;
        }
        let mut new = learner.clone();
        new.gen = best.map_or(0, |b| b.gen) + 1;
        let new = leak(new);
        // a cheap look first: a full exam costs as much as a good stretch of practice
        if let Some(b) = best {
            let Some((won, games)) = exam(Some(new), Some(b), &meta, &others, st, Phase::Check, sh, &quit) else {
                break;
            };
            if (won as f64) < games as f64 * PROMISING {
                log.exams.push(Exam {
                    when: now(),
                    practice: learner.games,
                    won,
                    games,
                    kept: false,
                    original: None,
                    quick: true,
                });
                store.put("log.json", &serde_json::to_vec(&log)?)?;
                show(&|p| p.log = log.clone());
                continue;
            }
        }
        let Some((won, games)) = exam(Some(new), best, &meta, &others, st, Phase::Exam, sh, &quit) else { break };
        let kept = passed(won, games);
        log.exams.push(Exam { when: now(), practice: learner.games, won, games, kept, original: None, quick: false });
        if kept {
            best = Some(new);
            store.put("best.rbb", &new.to_bytes())?;
            sh.fresh.store(true, Ordering::Relaxed);
            store.put("log.json", &serde_json::to_vec(&log)?)?;
            show(&|p| p.log = log.clone());
            let r = exam(best, None, &meta, &others, st, Phase::Original, sh, &quit);
            log.exams.last_mut().unwrap().original = r;
        }
        log.secs += clock.elapsed().as_secs();
        clock = Instant::now();
        store.put("log.json", &serde_json::to_vec(&log)?)?;
        show(&|p| p.log = log.clone());
    }
    Ok(())
}
/// (networks in use live for good: policies hold on to them. A night makes a few dozen, 1 MB each.)
fn leak(n: Net) -> &'static Net {
    Box::leak(Box::new(n))
}
/// What the quick check has to show before a full exam. About 60% of a quick lead carries over to
/// Hard (56.9% became 54.2%, 53.3% became 50.3%), so less than this wouldn't pass.
const PROMISING: f64 = 0.54;
/// A clear win: more than luck explains.
fn passed(won: u32, games: u32) -> bool {
    games > 0 && won as f64 / games as f64 - margin(won, games) > 0.5
}
/// Wait out a pause. False: time to go.
fn hold(sh: &Shared, quit: &(dyn Fn() -> bool + Sync)) -> bool {
    while sh.pause.load(Ordering::Relaxed) && !quit() {
        std::thread::sleep(Duration::from_millis(200));
    }
    !quit()
}

fn practice(
    stretch: usize,
    learner: &mut Net,
    tr: &mut Trainer,
    buf: &mut Vec<Pos>,
    aside: &mut Vec<Pos>,
    decks: &[DeckList],
    st: &Settings,
    sh: &Shared,
    quit: &(dyn Fn() -> bool + Sync),
) {
    let quick = Policy { threads: Some(1), ..Policy::new(Level::Normal) };
    // the learner as it was when this stretch began: it plays the games and tempers their results
    // (a raw beginner's readings would only mislead)
    let judge: Option<&'static Net> = (learner.games >= 20_000).then(|| leak(learner.clone()));
    let own = Policy { p: ai::AiParams { brain: judge, ..quick.p }, ..quick };
    let work = st.practice / STRETCHES as f64;
    let base = now().wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let next = AtomicU64::new(0);
    let over = AtomicBool::new(false);
    // work done, in thread-milliseconds: pauses and other programs don't cut practice short
    let spent = AtomicU64::new(0);
    let (tx, rx) = mpsc::sync_channel::<Vec<Pos>>(1024);
    std::thread::scope(|sc| {
        for _ in 0..st.threads.max(1) {
            let tx = tx.clone();
            let (next, over, spent, quick, own) = (&next, &over, &spent, &quick, &own);
            sc.spawn(move || {
                while !over.load(Ordering::Relaxed) && hold(sh, quit) {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    let mut r = Rng(base.wrapping_add(n));
                    let (a, b) = (r.below(decks.len()), r.below(decks.len()));
                    let pol = if n % 5 == 0 { quick } else { own };
                    let t = Instant::now();
                    let mut v = self_play([&decks[a], &decks[b]], r.next(), pol, ODD);
                    if let Some(j) = judge {
                        temper(&mut v, j, KEEP_RESULT);
                    }
                    spent.fetch_add(t.elapsed().as_millis() as u64, Ordering::Relaxed);
                    sh.games.fetch_add(1, Ordering::Relaxed);
                    if tx.send(v).is_err() {
                        return;
                    }
                }
            });
        }
        drop(tx);
        let mut r = Rng(base ^ 1);
        let (mut seen, mut steps, mut n, mut told) = (0usize, 0usize, 0u64, Instant::now());
        for v in rx.iter() {
            n += 1;
            learner.games += 1;
            if n % 40 == 0 {
                for p in v {
                    if aside.len() < ASIDE {
                        aside.push(p);
                    } else {
                        aside[r.below(ASIDE)] = p;
                    }
                }
            } else {
                seen += v.len();
                for p in v {
                    if buf.len() < KEEP {
                        buf.push(p);
                    } else {
                        buf[r.below(KEEP)] = p;
                    }
                }
            }
            let f = (spent.load(Ordering::Relaxed) as f64 / 1000.0 / work.max(0.01)).min(1.0);
            // each position gets studied about five times, more gently toward the exam
            while buf.len() >= if st.tiny { 64 } else { 20_000 } && steps * BATCH < seen * 5 {
                let b: Vec<&Pos> = (0..BATCH).map(|_| &buf[r.below(buf.len())]).collect();
                tr.step(learner, &b, 0.001 * (1.0 - f as f32) + 0.0001);
                steps += 1;
            }
            if told.elapsed().as_secs_f32() > 1.0 {
                told = Instant::now();
                let mut p = sh.progress.lock().unwrap();
                (p.phase, p.frac) = (Phase::Practice, (stretch as f32 + f as f32) / STRETCHES as f32);
            }
            if f >= 1.0 {
                over.store(true, Ordering::Relaxed);
            }
        }
    });
    if aside.len() > 500 {
        let (_, ok) = learner.score(aside);
        let hand = aside.iter().filter(|p| p.hand_set_is_right()).count() as f32 / aside.len() as f32;
        sh.progress.lock().unwrap().reads = Some((ok as f32, hand));
    }
}
/// How much of a result a position keeps per turn (`temper`). Tried 0.3 to 1 on the same games:
/// 0.3-0.7 much alike and clearly better than the bare result.
const KEEP_RESULT: f32 = 0.6;
/// A round's practice comes in stretches: the learner's new judgment steers the next one.
const STRETCHES: usize = 4;
/// How often a practice game's opening turns get an odd move.
const ODD: f64 = 0.3;

/// Hard with `a` against Hard with `b` (None: the hand-set weights): (a's wins, games). Stops as
/// soon as the result is clear. None: told to stop.
fn exam(
    a: Option<&'static Net>,
    b: Option<&'static Net>,
    meta: &[DeckList],
    others: &[DeckList],
    st: &Settings,
    phase: Phase,
    sh: &Shared,
    quit: &(dyn Fn() -> bool + Sync),
) -> Option<(u32, u32)> {
    let hard = |n| {
        if phase == Phase::Check {
            let q = Policy::new(Level::Normal);
            return Policy { p: ai::AiParams { brain: n, ..q.p }, threads: Some(1), ..q };
        }
        let p = Policy { brain: n, threads: Some(1), ..Policy::quick(Level::Hard) };
        if st.tiny {
            Policy { look: (1, 2), samples: 2, horizon: 1, prescreen: 2, ..p }
        } else {
            p
        }
    };
    let (pa, pb) = (hard(a), hard(b));
    let seed = now() ^ 0xE8A3;
    let (step, most) = match phase {
        Phase::Original => (st.original, st.original),
        Phase::Check => (st.check, st.check),
        _ => st.exam,
    };
    let (mut won, mut games) = (0, 0);
    while games < most {
        let n = step.min(most - games);
        let (next, w) = (AtomicUsize::new(0), AtomicU64::new(0));
        std::thread::scope(|sc| {
            for _ in 0..st.threads.max(1) {
                sc.spawn(|| loop {
                    let k = next.fetch_add(1, Ordering::Relaxed) as u32;
                    if k >= n || !hold(sh, quit) {
                        return;
                    }
                    let k = games + k;
                    // each deal twice, seats swapped
                    let mut r = Rng(crate::theory::mix(seed, (k / 2) as u64, 7));
                    let ds = if k / 2 % 4 == 3 && !others.is_empty() { others } else { meta };
                    let (x, y, s) = (r.below(ds.len()), r.below(ds.len()), r.next());
                    let me = (k % 2) as usize;
                    let mut g = Game::with_decks([ds[x].clone(), ds[y].clone()], ["A", "B"], s, None);
                    g.quiet = true;
                    let mut steps = 0;
                    while g.winner.is_none() && steps < 8000 && !quit() {
                        if !ai::ai_step_with(&mut g, if me == 0 { [&pa, &pb] } else { [&pb, &pa] }) {
                            break;
                        }
                        steps += 1;
                    }
                    if quit() {
                        return;
                    }
                    let w = w.fetch_add(u64::from(g.winner == Some(me)), Ordering::Relaxed)
                        + u64::from(g.winner == Some(me));
                    let mut p = sh.progress.lock().unwrap();
                    let at = games + (next.load(Ordering::Relaxed) as u32).min(n);
                    (p.phase, p.frac, p.exam) = (phase, at as f32 / most as f32, (won + w as u32, at));
                });
            }
        });
        if quit() {
            return None;
        }
        games += n;
        won += w.into_inner() as u32;
        // clearly better, or not going to be
        let (r, m) = (won as f64 / games as f64, margin(won, games));
        if phase == Phase::Exam && (passed(won, games) || r + m < 0.52) {
            break;
        }
    }
    Some((won, games))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_run_practises_takes_exams_and_carries_on() {
        let dir = std::env::temp_dir().join(format!("rb-train-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store(dir.clone());
        let st = Settings { secs: 0, threads: 2, practice: 0.5, exam: (4, 4), check: 4, original: 2, tiny: true };
        let once = |exams: usize| {
            let sh = Shared::default();
            std::thread::scope(|sc| {
                sc.spawn(|| run(&st, &store, &sh));
                while sh.progress.lock().unwrap().log.exams.len() < exams && sh.done.lock().unwrap().is_none() {
                    std::thread::sleep(Duration::from_millis(20));
                }
                sh.stop.store(true, Ordering::Relaxed);
            });
            assert!(matches!(*sh.done.lock().unwrap(), Some(Ok(()))));
            store.log()
        };
        let a = once(1);
        assert!(!a.exams.is_empty() && a.games > 0 && store.learner().is_some());
        // a second run goes on from the first
        let b = once(a.exams.len() + 1);
        assert!(b.exams.len() > a.exams.len() && b.games > a.games && b.exams[..a.exams.len()] == a.exams);
        // a version is only kept with its file on disk
        assert_eq!(store.best().is_some(), b.exams.iter().any(|e| e.kept));
        store.clear();
        assert!(store.best().is_none() && store.log().exams.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn only_a_clear_win_passes() {
        assert!(!passed(104, 200) && !passed(620, 1200) && passed(120, 200) && passed(660, 1200));
        assert!(!passed(0, 0));
    }
}
