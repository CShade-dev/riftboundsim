//! The upgrade advisor: which cards you don't own would help most, for a budget of new cards.
//!
//! - **One deck** (`Ask::Deck`): starts from the version of the deck you can build today and buys
//!   cards for it, one at a time: every candidate swaps in for the least-played cards, all of them
//!   play the meta decks on the same games as the current list, the worse half drops out, and the
//!   best survivor per new card is bought if it also wins more on fresh games. At the end the
//!   list before and after play the same fresh games with the Hard AI: that's the number to trust.
//! - **The whole collection** (`Ask::Collection`): takes the known lists you're closest to (one per
//!   legend you own), tries each card they miss in your version of each, and ranks the cards by what
//!   they add across those decks per new copy.
//!
//! The searches use the Normal AI (hundreds of games per card are needed); only the first mode ends
//! with a Hard test. None of it is tournament odds.

use crate::ai::Level;
use crate::catalog::catalog;
use crate::collection::{missing, needs, Owned};
use crate::decks::Deck;
use crate::theory::{self, cap, cd, generic, main_map, mix, prior, sig_count, sources, with_main, Record};
use crate::DeckList;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Instant;

#[derive(Clone, Debug)]
pub enum Ask {
    /// a deck of yours: its name and list
    Deck(String, Box<Deck>),
    Collection,
}

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// new cards at most
    pub budget: u32,
    /// seconds to search (the final Hard test of `Ask::Deck` comes after)
    pub secs: u32,
    /// Hard games per meta deck in the final test
    pub final_games: u32,
    pub final_level: Level,
    pub threads: usize,
    pub seed: u64,
}

/// A card to get.
#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub card: usize,
    /// copies to get
    pub copies: u32,
    /// win rate gained (Normal AI) and its standard error: for a deck, on games it wasn't picked on;
    /// for the collection, the average over the decks it helps, pulled toward zero by the doubt;
    /// None: needed before the deck can be built at all, or not reached by the test
    pub gain: Option<(f32, f32)>,
    /// `Ask::Deck`: what comes out for it. `Ask::Collection`: empty
    pub out: Vec<(usize, u32)>,
    /// `Ask::Collection`: the legends whose decks it helps, most helped first
    pub helps: Vec<usize>,
}

#[derive(Clone, Debug)]
pub struct Report {
    /// the deck's name, or "Your collection"
    pub name: String,
    pub picks: Vec<Pick>,
    pub notes: Vec<String>,
    /// `Ask::Deck`: your version today, and with the picks
    pub before: Option<Deck>,
    pub after: Option<Deck>,
    /// the final test on the same games: before, after, and the difference's standard error
    pub test: Option<(Record, Record, f32)>,
    /// `Ask::Collection`: the decks it looked at (label, legend, cards short)
    pub decks: Vec<(String, usize, u32)>,
    /// cards tested
    pub tested: u32,
    pub stopped: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub phase: String,
    pub frac: f32,
    pub picks: Vec<Pick>,
}
#[derive(Default)]
pub struct Shared {
    /// stop searching, go to the final test
    pub stop: AtomicBool,
    pub cancel: AtomicBool,
    pub progress: Mutex<Progress>,
    pub result: Mutex<Option<Result<Report, String>>>,
    /// games played (the counter `theory::games` keeps)
    pub inner: theory::Shared,
}

pub fn run(ask: Ask, owned: &Owned, st: Settings, sh: &Shared) {
    let r = match &ask {
        Ask::Deck(name, d) => run_deck(name, d, owned, st, sh),
        Ask::Collection => run_collection(owned, st, sh),
    };
    *sh.result.lock().unwrap() = Some(if sh.cancel.load(Ordering::Relaxed) { Err("Cancelled".into()) } else { r });
}

fn set(sh: &Shared, f: impl FnOnce(&mut Progress)) {
    f(&mut sh.progress.lock().unwrap());
}
fn own(o: &Owned, c: usize) -> u32 {
    o.get(&c).copied().unwrap_or(0)
}
/// Runes and tokens never need buying here.
fn buyable(c: usize) -> bool {
    !cd(c).is_rune() && !cd(c).is_token()
}

/// A change to try in a list: the list with it, and what it takes.
#[derive(Clone)]
struct Cand {
    card: usize,
    /// copies going in, and how many of them must be bought
    n: u32,
    buy: u32,
    out: Vec<(usize, u32)>,
    deck: Deck,
    list: DeckList,
}

/// `d` with `n` more copies of `card` in place of its least wanted cards. What `keep` (the list being
/// aimed for) doesn't play goes first, then what similar lists play least. None if it isn't legal.
fn put_in(
    d: &Deck,
    card: usize,
    n: u32,
    keep: &HashMap<usize, u32>,
    pr: &HashMap<usize, f32>,
    bought: &Owned,
) -> Option<(Deck, Vec<(usize, u32)>)> {
    if cd(card).is_battlefield() {
        // for a battlefield the target doesn't play
        let i = d.bfs.iter().position(|b| !keep.contains_key(b) && !bought.contains_key(b))?;
        if d.bfs.contains(&card) {
            return None;
        }
        let mut e = d.clone();
        let old = std::mem::replace(&mut e.bfs[i], card);
        return legal(&e).then_some((e, vec![(old, 1)]));
    }
    let mut m = main_map(d);
    let ch = d.champion?;
    let mut out: Vec<(usize, u32)> = vec![];
    for _ in 0..n {
        // never the card itself, the last Chosen Champion, or a card just bought
        let o = m
            .iter()
            .filter(|(&c, &k)| c != card && k > u32::from(c == ch) && k > bought.get(&c).copied().unwrap_or(0))
            .min_by(|a, b| {
                let rank = |(&c, &k): (&usize, &u32)| {
                    let wanted = keep.get(&c).copied().unwrap_or(0);
                    (k <= wanted, pr.get(&c).copied().unwrap_or(0.0) * 10.0 + generic(c), c)
                };
                let (x, y) = (rank(*a), rank(*b));
                x.0.cmp(&y.0).then(x.1.total_cmp(&y.1)).then(x.2.cmp(&y.2))
            })
            .map(|x| *x.0)?;
        *m.get_mut(&o).unwrap() -= 1;
        m.retain(|_, k| *k > 0);
        *m.entry(card).or_default() += 1;
        match out.iter_mut().find(|x| x.0 == o) {
            Some(x) => x.1 += 1,
            None => out.push((o, 1)),
        }
    }
    if sig_count(&m) > 3 {
        return None;
    }
    let e = with_main(d, &m);
    legal(&e).then_some((e, out))
}
fn legal(d: &Deck) -> bool {
    !d.validate().iter().any(|i| i.error) && d.banned().is_empty()
}

/// Mean and standard error of a run of game-by-game differences.
fn stat(d: &[f32]) -> (f32, f32) {
    let n = d.len().max(1) as f32;
    let m = d.iter().sum::<f32>() / n;
    let v = d.iter().map(|x| (x - m).powi(2)).sum::<f32>() / (n - 1.0).max(1.0);
    (m, (v / n).sqrt())
}

/// How big a real gain from one card tends to be (its spread, as a win rate).
const TYPICAL: f32 = 0.025;
/// A measured gain, pulled toward zero by how unsure it is: the best of a hundred cards on a few
/// games is mostly the luckiest, and a "+13%" from forty games is worth about one point.
fn steady(g: f32, e: f32) -> (f32, f32) {
    // (a run of identical games isn't certainty)
    let e = e.max(0.004);
    let k = TYPICAL * TYPICAL / (TYPICAL * TYPICAL + e * e);
    (g * k, e * k.sqrt())
}

struct Bench<'a> {
    opps: Vec<DeckList>,
    st: Settings,
    sh: &'a Shared,
    t0: Instant,
}
impl Bench<'_> {
    fn over(&self) -> bool {
        self.sh.stop.load(Ordering::Relaxed)
            || self.sh.cancel.load(Ordering::Relaxed)
            || self.t0.elapsed().as_secs_f32() >= self.st.secs as f32
    }
    fn frac(&self) -> f32 {
        (self.t0.elapsed().as_secs_f32() / self.st.secs.max(1) as f32).min(1.0)
    }
    /// `per` Normal games against each meta deck; None if time ran out meanwhile.
    fn play(&self, l: &DeckList, per: u32, seed: u64) -> Option<Vec<f32>> {
        let quit = || self.over();
        let r =
            theory::games(l, &self.opps, per, seed, self.st.threads, Level::Normal, &quit, &self.sh.inner, &|_| false);
        r.into_iter().collect()
    }
}
fn minus(a: &[f32], b: &[f32]) -> Vec<f32> {
    a.iter().zip(b).map(|(x, y)| x - y).collect()
}

/// Buy first what the list can't be played without: cards in it you don't own.
fn required(d: &Deck, owned: &Owned) -> Vec<Pick> {
    missing(d, owned, false)
        .into_iter()
        .filter(|n| buyable(n.card))
        .map(|n| Pick { card: n.card, copies: n.short(), gain: None, out: vec![], helps: vec![] })
        .collect()
}

fn run_deck(name: &str, target: &Deck, owned: &Owned, st: Settings, sh: &Shared) -> Result<Report, String> {
    set(sh, |p| p.phase = "Building your version of the deck".into());
    let legend = target.legend.ok_or("This deck has no legend")?;
    let from = (name.to_string(), target.clone());
    let built = theory::build_from(legend, &[], &[], Some(owned), Some(&from))?;
    let start = built.deck;
    let must = required(&start, owned);
    let mut left = st.budget;
    let n_must: u32 = must.iter().map(|p| p.copies).sum();
    if n_must > left {
        return Err(format!(
            "Even the closest version you can build needs {n_must} new cards ({}). Raise the card limit.",
            must.iter().map(|p| format!("{} {}", p.copies, cd(p.card).full)).collect::<Vec<_>>().join(", ")
        ));
    }
    left -= n_must;
    let mut notes = vec![];
    if n_must > 0 {
        notes.push("Cards marked Needed are ones no legal version can do without.".into());
    }
    let mut picks = must;
    // what you'd own as cards are bought
    let mut have = owned.clone();
    let mut bought = Owned::new();
    for p in &picks {
        *have.entry(p.card).or_default() += p.copies;
        // (what had to be bought stays in)
        bought.insert(p.card, main_map(&start).get(&p.card).copied().unwrap_or(1));
    }
    let opps: Vec<DeckList> = theory::opponents().into_iter().map(|o| o.2).collect();
    if opps.is_empty() {
        return Err("No meta decks to test against".into());
    }
    let b = Bench { opps, st, sh, t0: Instant::now() };
    let keep: HashMap<usize, u32> = needs(target, false).into_iter().collect();
    let pr = prior(legend, &sources(&[]));
    let mut cur = start.clone();
    let mut tested = 0u32;
    // the order cards are looked at: the deck's own missing cards, then what similar lists play
    let mut order: Vec<usize> = missing(target, owned, false).iter().map(|n| n.card).filter(|&c| buyable(c)).collect();
    let mut rest: Vec<usize> = theory::pool(legend);
    rest.retain(|c| !order.contains(c) && pr.get(c).copied().unwrap_or(0.0) > 0.0);
    rest.sort_by(|a, b| pr[b].total_cmp(&pr[a]).then(a.cmp(b)));
    rest.truncate(30);
    order.extend(rest);
    let mut dead: Vec<(usize, u32)> = vec![];
    let mut round = 0u64;
    while left > 0 && !b.over() {
        round += 1;
        let m = main_map(&cur);
        let mut cands: Vec<Cand> = vec![];
        for &c in &order {
            let inn = if cd(c).is_battlefield() { 0 } else { m.get(&c).copied().unwrap_or(0) };
            let most = if cd(c).is_battlefield() { 1 } else { cap(c, 0, None).saturating_sub(inn) };
            // as many as there's room and budget for (the deck's own cards: as many as it plays), and
            // once the field is small, a single copy too
            let full = (1..=most).rev().find(|&n| (inn + n).saturating_sub(own(&have, c)) <= left).unwrap_or(0);
            let wants = keep.get(&c).copied().unwrap_or(0).saturating_sub(inn);
            let full = if wants > 0 { full.min(wants) } else { full };
            let mut ns = vec![full];
            if round > 1 && full > 1 {
                ns.push(1);
            }
            for n in ns {
                let buy = (inn + n).saturating_sub(own(&have, c));
                if n == 0 || n > most || buy == 0 || buy > left || dead.contains(&(c, n)) {
                    continue;
                }
                let Some((deck, out)) = put_in(&cur, c, n, &keep, &pr, &bought) else { continue };
                let Ok(list) = deck.playable() else { continue };
                cands.push(Cand { card: c, n, buy, out, deck, list });
            }
        }
        if cands.is_empty() {
            break;
        }
        let cl = cur.playable()?;
        let mut res: Vec<(Cand, Vec<f32>)> = cands.into_iter().map(|c| (c, vec![])).collect();
        // rounds of more and more games on the current list's seeds; the worse half drops out
        let mut cut_short = false;
        for (stage, per) in [2u32, 6, 12].into_iter().enumerate() {
            let seed = mix(st.seed, 10 + stage as u64, round);
            let Some(base) = b.play(&cl, per, seed) else {
                cut_short = true;
                break;
            };
            let k = res.len();
            for (i, (c, d)) in res.iter_mut().enumerate() {
                set(sh, |p| {
                    p.phase = format!("Testing +{} {} ({} of {k})", c.n, cd(c.card).full, i + 1);
                    p.frac = 0.7 * b.frac();
                });
                match b.play(&c.list, per, seed) {
                    Some(r) => d.extend(minus(&r, &base)),
                    None => {
                        cut_short = true;
                        break;
                    }
                }
                if stage == 0 {
                    tested += 1;
                }
            }
            if cut_short {
                break;
            }
            // per new card, with the doubt taken off, so three copies must earn all three
            let worth = |x: &(Cand, Vec<f32>)| {
                let (g, e) = stat(&x.1);
                (g - 0.5 * e) / x.0.buy as f32
            };
            res.sort_by(|x, y| worth(y).total_cmp(&worth(x)).then(x.0.card.cmp(&y.0.card)));
            if stage == 0 && round == 1 {
                // later rounds look only at the cards that did best here
                order = res.iter().take(14).map(|x| x.0.card).collect();
            }
            let keep_n = match stage {
                0 => res.len().div_ceil(4).max(4),
                1 => 3,
                _ => 3,
            };
            res.truncate(keep_n);
        }
        if cut_short {
            break;
        }
        // the best ones again on games nobody was chosen on: that gain is the one reported
        let seed = mix(st.seed, 20, round);
        let Some(base) = b.play(&cl, 20, seed) else { break };
        let mut got = None;
        for (c, _) in res {
            set(sh, |p| p.phase = format!("Checking +{} {} on new games", c.n, cd(c.card).full));
            let Some(r) = b.play(&c.list, 20, seed) else { break };
            let (g, e) = stat(&minus(&r, &base));
            if g > 0.0 && g >= 0.5 * e {
                got = Some((c, g, e));
                break;
            }
            dead.push((c.card, c.n));
        }
        if b.over() && got.is_none() {
            break;
        }
        let Some((c, g, e)) = got else {
            // none of the best held up: one more look at what's left, unless little is
            if dead.len() >= 9 {
                notes.push("Nothing else it tried made the deck win more.".into());
                break;
            }
            continue;
        };
        left -= c.buy;
        *have.entry(c.card).or_default() += c.buy;
        cur = c.deck;
        bought.insert(c.card, main_map(&cur).get(&c.card).copied().unwrap_or(1));
        picks.push(Pick { card: c.card, copies: c.buy, gain: Some((g, e)), out: c.out, helps: vec![] });
        set(sh, |p| p.picks = picks.clone());
    }
    if sh.cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    if b.over() && left > 0 && !sh.stop.load(Ordering::Relaxed) {
        notes.push("Time ran out before the card limit was used up. A longer search may find more.".into());
    }
    // ---- the final test: before and after on the same fresh games
    let mut test = None;
    if theory::changes(&start, &cur).is_empty() && start.bfs == cur.bfs {
        notes.push("No card it tried made this deck win more, so there's nothing to test.".into());
    } else {
        let quit = || sh.cancel.load(Ordering::Relaxed);
        let n = b.opps.len();
        let total = (2 * n as u32 * st.final_games).max(1) as f32;
        let g0 = sh.inner.games.load(Ordering::Relaxed);
        let run = |d: &Deck| -> Result<Vec<Option<f32>>, String> {
            let tick = |_: &[Option<f32>]| {
                let done = (sh.inner.games.load(Ordering::Relaxed) - g0) as f32;
                set(sh, |p| p.frac = 0.7 + 0.3 * (done / total).min(1.0));
                false
            };
            Ok(theory::games(
                &d.playable()?,
                &b.opps,
                st.final_games,
                mix(st.seed, 30, 0),
                st.threads,
                st.final_level,
                &quit,
                &sh.inner,
                &tick,
            ))
        };
        set(sh, |p| p.phase = format!("Final test, {} AI: your deck today", st.final_level.name()));
        let x = run(&start)?;
        set(sh, |p| p.phase = format!("Final test, {} AI: with the new cards", st.final_level.name()));
        let y = run(&cur)?;
        if quit() {
            return Err("Cancelled".into());
        }
        let d: Vec<f32> = x.iter().zip(&y).filter_map(|(a, b)| Some((*b)? - (*a)?)).collect();
        let sum = |r: &[Option<f32>]| {
            let mut t = Record::default();
            for o in theory::records(r, n) {
                t.add(o);
            }
            t
        };
        test = Some((sum(&x), sum(&y), stat(&d).1));
    }
    Ok(Report {
        name: name.to_string(),
        picks,
        notes,
        before: Some(start),
        after: Some(cur),
        test,
        decks: vec![],
        tested,
        stopped: sh.stop.load(Ordering::Relaxed),
    })
}

/// How many of your closest decks the collection search looks at.
pub const DECKS: usize = 8;

/// The known lists you're closest to, one per legend (legends you own; all of them if you own none):
/// label, list, cards short.
pub fn closest(owned: &Owned) -> Vec<(String, Deck, u32)> {
    let mut v: Vec<(String, Deck, u32)> = vec![];
    let any = theory::legends().iter().any(|&l| own(owned, l) > 0);
    let known = crate::meta::entries()
        .iter()
        .map(|e| (format!("Meta: {}", e.legend), e.deck()))
        .chain(crate::top::entries().iter().map(|e| (format!("Top: {}", e.short()), e.deck())));
    for (label, d) in known {
        let Some(l) = d.legend else { continue };
        if (any && own(owned, l) == 0) || !legal(&d) || d.playable().is_err() {
            continue;
        }
        let short: u32 = missing(&d, owned, false).iter().filter(|n| buyable(n.card)).map(|n| n.short()).sum();
        match v.iter_mut().find(|x| x.1.legend == Some(l)) {
            Some(x) if x.2 <= short => {}
            Some(x) => *x = (label, d, short),
            None => v.push((label, d, short)),
        }
    }
    v.sort_by(|a, b| a.2.cmp(&b.2).then(a.0.cmp(&b.0)));
    v
}

fn run_collection(owned: &Owned, st: Settings, sh: &Shared) -> Result<Report, String> {
    set(sh, |p| p.phase = "Finding the decks you're closest to".into());
    let mut near = closest(owned);
    near.retain(|x| x.2 > 0);
    near.truncate(DECKS);
    if near.is_empty() {
        return Err("You already own every card in the decks it knows for your legends.".into());
    }
    let opps: Vec<DeckList> = theory::opponents().into_iter().map(|o| o.2).collect();
    let b = Bench { opps, st, sh, t0: Instant::now() };
    // your version of each, and every missing card tried in it
    struct Try {
        deck: usize,
        c: Cand,
        d: Vec<f32>,
        live: bool,
    }
    let mut bases: Vec<DeckList> = vec![];
    let mut tries: Vec<Try> = vec![];
    let mut notes = vec![];
    let mut used = vec![];
    for (label, target, short) in &near {
        let legend = target.legend.unwrap();
        let from = (label.clone(), target.clone());
        let Ok(built) = theory::build_from(legend, &[], &[], Some(owned), Some(&from)) else { continue };
        let Ok(base) = built.deck.playable() else { continue };
        let keep: HashMap<usize, u32> = needs(target, false).into_iter().collect();
        let pr = prior(legend, &sources(&[]));
        let m = main_map(&built.deck);
        let k = bases.len();
        for n in missing(target, owned, false) {
            if !buyable(n.card) || cd(n.card).is_legend() {
                continue;
            }
            let inn = if cd(n.card).is_battlefield() { 0 } else { m.get(&n.card).copied().unwrap_or(0) };
            let add = if cd(n.card).is_battlefield() { 1 } else { n.need.saturating_sub(inn) };
            let buy = (inn + add).saturating_sub(n.have);
            if add == 0 || buy == 0 || buy > st.budget {
                continue;
            }
            let Some((deck, out)) = put_in(&built.deck, n.card, add, &keep, &pr, &Owned::new()) else { continue };
            let Ok(list) = deck.playable() else { continue };
            tries.push(Try { deck: k, c: Cand { card: n.card, n: add, buy, out, deck, list }, d: vec![], live: true });
        }
        bases.push(base);
        used.push((label.clone(), legend, *short));
    }
    if tries.is_empty() {
        return Err(format!("None of the missing cards fit in {} new cards. Raise the card limit.", st.budget));
    }
    let n0 = tries.len();
    // passes over every card in every deck, 40 games at a time, until time runs out; a card that's
    // clearly no help in a deck stops costing games there
    let mut pass = 0u64;
    'search: while !b.over() && pass < 40 && tries.iter().any(|t| t.live) {
        pass += 1;
        let seed = mix(st.seed, 40, pass);
        for (k, base) in bases.iter().enumerate() {
            if !tries.iter().any(|t| t.deck == k && t.live) {
                continue;
            }
            let Some(rb) = b.play(base, 2, seed) else { break 'search };
            for t in tries.iter_mut().filter(|t| t.deck == k && t.live) {
                set(sh, |p| {
                    p.phase = format!("Pass {pass}: {} in {}", cd(t.c.card).full, used[k].0);
                    p.frac = b.frac();
                });
                let Some(r) = b.play(&t.c.list, 2, seed) else { break 'search };
                t.d.extend(minus(&r, &rb));
            }
        }
        for t in &mut tries {
            let (g, e) = stat(&t.d);
            if pass >= 3 && g + e < 0.0 {
                t.live = false;
            }
        }
        // the games go to the cards still in the running: from the second pass on the least
        // promising quarter drops out, down to about three times what there's room to buy
        let floor = (3 * st.budget as usize).max(18);
        let mut hope: Vec<(f32, usize)> = tries
            .iter()
            .enumerate()
            .filter(|(_, t)| t.live)
            .map(|(i, t)| {
                let (g, e) = stat(&t.d);
                (g + e, i)
            })
            .collect();
        if pass >= 2 && hope.len() > floor {
            hope.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            for &(_, i) in hope.iter().take((hope.len() / 4).min(hope.len() - floor)) {
                tries[i].live = false;
            }
        }
    }
    if sh.cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    if pass < 4 {
        notes.push("Only a first look: with more time each card gets enough games to be sure.".into());
    }
    // ---- rank cards by what they add over all the decks, per copy to buy
    let mut by: HashMap<usize, Vec<(usize, u32, f32, f32)>> = HashMap::new();
    for t in tries.iter().filter(|t| !t.d.is_empty()) {
        let (g, e) = stat(&t.d);
        let (g, e) = steady(g, e);
        by.entry(t.c.card).or_default().push((t.deck, t.c.buy, g, e));
    }
    let mut rows: Vec<(f32, Pick)> = by
        .into_iter()
        .filter_map(|(card, mut v)| {
            v.retain(|x| x.2 > 0.0025);
            v.sort_by(|a, b| b.2.total_cmp(&a.2));
            let copies = v.iter().map(|x| x.1).max()?;
            let n = v.len() as f32;
            let gain = v.iter().map(|x| x.2).sum::<f32>() / n;
            let err = v.iter().map(|x| x.3 * x.3).sum::<f32>().sqrt() / n;
            // what it adds over all the decks it helps, per copy to buy
            let score = gain * n / copies as f32;
            let helps = v.iter().map(|x| used[x.0].1).collect();
            Some((score, Pick { card, copies, gain: Some((gain, err)), out: vec![], helps }))
        })
        .filter(|x| x.0 > 0.0)
        .collect();
    rows.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.card.cmp(&b.1.card)));
    let mut left = st.budget;
    let mut picks = vec![];
    for (_, p) in rows {
        if p.copies <= left {
            left -= p.copies;
            picks.push(p);
        }
    }
    if picks.is_empty() {
        notes.push("No single card clearly helped. A longer search may tell them apart.".into());
    }
    Ok(Report {
        name: "Your collection".into(),
        picks,
        notes,
        before: None,
        after: None,
        test: None,
        decks: used,
        tested: n0 as u32,
        stopped: sh.stop.load(Ordering::Relaxed),
    })
}

/// "2 Falling Star" per line, for a shop or a trade post.
pub fn shopping_list(picks: &[Pick]) -> String {
    picks.iter().map(|p| format!("{} {}", p.copies, catalog().get(p.card).full)).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quick(budget: u32, secs: u32) -> Settings {
        Settings { budget, secs, final_games: 1, final_level: Level::Normal, threads: 2, seed: 3 }
    }
    /// Everything in `d`, except `short` copies of some main-deck cards, plus spare cards to fill in.
    fn nearly(d: &Deck, short: u32) -> Owned {
        let mut o: Owned = needs(d, true).into_iter().collect();
        for c in theory::pool(d.legend.unwrap()) {
            let n = o.entry(c).or_default();
            *n = (*n).max(2);
        }
        let mut left = short;
        for (c, _) in &d.main {
            if left > 0 && Some(*c) != d.champion {
                o.remove(c);
                left -= 1;
            }
        }
        o
    }

    #[test]
    fn a_deck_gets_cards_it_can_use_within_the_limit() {
        let d = crate::meta::entries()[0].deck();
        let owned = nearly(&d, 4);
        let sh = Shared::default();
        run(Ask::Deck("Test".into(), Box::new(d)), &owned, quick(3, 12), &sh);
        let r = sh.result.lock().unwrap().take().unwrap().unwrap();
        assert!(r.picks.iter().map(|p| p.copies).sum::<u32>() <= 3);
        let (a, b) = (r.before.unwrap(), r.after.unwrap());
        assert!(legal(&a) && legal(&b));
        assert!(missing(&a, &owned, false).iter().all(|n| !buyable(n.card)), "today's version uses only owned cards");
        // the new list needs exactly the cards it says to get
        let mut need: Vec<(usize, u32)> =
            missing(&b, &owned, false).iter().filter(|n| buyable(n.card)).map(|n| (n.card, n.short())).collect();
        let mut got: HashMap<usize, u32> = HashMap::new();
        for p in &r.picks {
            *got.entry(p.card).or_default() += p.copies;
        }
        let mut got: Vec<(usize, u32)> = got.into_iter().collect();
        need.sort();
        got.sort();
        assert_eq!(need, got);
        assert!(r.tested > 0 || r.picks.is_empty());
    }

    #[test]
    fn a_missing_legend_counts_against_the_limit() {
        let d = crate::meta::entries()[0].deck();
        let mut owned = nearly(&d, 0);
        owned.remove(&d.legend.unwrap());
        let sh = Shared::default();
        run(Ask::Deck("Test".into(), Box::new(d.clone())), &owned, quick(1, 1), &sh);
        let r = sh.result.lock().unwrap().take().unwrap().unwrap();
        assert_eq!(r.picks.len(), 1);
        assert_eq!((r.picks[0].card, r.picks[0].copies, r.picks[0].gain), (d.legend.unwrap(), 1, None));
        // and with no room for it, it says so
        run(Ask::Deck("Test".into(), Box::new(d)), &owned, quick(0, 1), &sh);
        assert!(sh.result.lock().unwrap().take().unwrap().is_err());
    }

    #[test]
    fn the_collection_search_ranks_cards_you_lack() {
        let mut owned = Owned::new();
        for e in crate::meta::entries().iter().take(3) {
            for (c, n) in nearly(&e.deck(), 3) {
                let x = owned.entry(c).or_default();
                *x = (*x).max(n);
            }
        }
        let near = closest(&owned);
        assert!(near.windows(2).all(|w| w[0].2 <= w[1].2) && near.iter().all(|x| own(&owned, x.1.legend.unwrap()) > 0));
        let sh = Shared::default();
        run(Ask::Collection, &owned, quick(5, 8), &sh);
        let got = sh.result.lock().unwrap().take().unwrap();
        match got {
            Ok(r) => {
                assert!(r.picks.iter().map(|p| p.copies).sum::<u32>() <= 5);
                assert!(!r.decks.is_empty() && r.decks.len() <= DECKS);
                assert!(r.picks.iter().all(|p| !p.helps.is_empty() && p.gain.is_some()));
            }
            Err(e) => assert!(e.contains("already own"), "{e}"),
        }
    }

    #[test]
    fn a_lucky_few_games_do_not_look_like_a_big_gain() {
        let (g, _) = steady(0.13, 0.06);
        assert!(g < 0.025, "{g}");
        let (g, _) = steady(0.04, 0.008);
        assert!(g > 0.034, "a gain seen over many games stands: {g}");
        assert!(steady(-0.05, 0.03).0 < 0.0);
    }

    #[test]
    fn cancel_stops_it() {
        let sh = Shared::default();
        sh.cancel.store(true, Ordering::Relaxed);
        let d = crate::meta::entries()[1].deck();
        let owned = nearly(&d, 3);
        run(Ask::Deck("Test".into(), Box::new(d)), &owned, quick(3, 60), &sh);
        assert_eq!(sh.result.lock().unwrap().take().unwrap().unwrap_err(), "Cancelled");
    }
}
