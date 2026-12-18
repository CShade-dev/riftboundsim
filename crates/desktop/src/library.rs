//! Saved decks. The two starter decks, the meta decks and the top deck for every legend are built in; imported decks are stored as
//! Piltover Archive codes in `decks.json` in the user's data folder
//! (`RB_DECKS_FILE` overrides the path).

use rb_engine::cards::{DeckId, DeckList};
use rb_engine::decks::{self, Deck, Issue};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize)]
struct Saved {
    name: String,
    code: String,
}

pub struct LibDeck {
    pub name: String,
    pub deck: Deck,
    pub builtin: bool,
    pub playable: Result<DeckList, String>,
    pub issues: Vec<Issue>,
    pub unscripted: usize,
    /// index into `rb_engine::meta::entries()` for the bundled meta-cycle decks
    pub meta: Option<usize>,
    /// index into `rb_engine::top::entries()` for the top deck of each legend
    pub top: Option<usize>,
}

impl LibDeck {
    pub fn new(name: String, mut deck: Deck, builtin: bool) -> LibDeck {
        deck.name = name.clone();
        let issues = deck.validate();
        let unscripted = deck.unscripted().len();
        let playable = if let Some(e) = issues.iter().find(|i| i.error) { Err(e.msg.clone()) } else { deck.playable() };
        LibDeck { name, deck, builtin, playable, issues, unscripted, meta: None, top: None }
    }
    pub fn errors(&self) -> usize {
        self.issues.iter().filter(|i| i.error).count()
    }
}

/// Write a file whole or not at all (a temporary file, then a rename): iOS can close the app at any moment.
pub fn write_atomic(p: &std::path::Path, text: &str) -> std::io::Result<()> {
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, p)
}
pub fn data_dir() -> PathBuf {
    // tests never read or write the real decks, meta cycle, caches or art
    if cfg!(test) {
        return std::env::temp_dir().join(format!("rb-test-data-{}", std::process::id()));
    }
    if let Some(docs) = crate::platform::data_base() {
        return docs;
    }
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .or_else(|_| std::env::var("XDG_DATA_HOME").map(PathBuf::from))
        .or_else(|_| std::env::var("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("riftbound-sim")
}

pub fn path() -> PathBuf {
    if let Ok(p) = std::env::var("RB_DECKS_FILE") {
        return PathBuf::from(p);
    }
    data_dir().join("decks.json")
}

pub fn load() -> (Vec<LibDeck>, Option<String>) {
    let mut lib: Vec<LibDeck> = [DeckId::Jinx, DeckId::Viktor]
        .into_iter()
        .map(|id| {
            let l = id.list();
            LibDeck::new(l.name.clone(), Deck::from_list(&l), true)
        })
        .collect();
    for (k, m) in rb_engine::meta::entries().iter().enumerate() {
        let d = m.deck();
        let mut ld = LibDeck::new(d.name.clone(), d, true);
        ld.meta = Some(k);
        lib.push(ld);
    }
    for (k, t) in rb_engine::top::entries().iter().enumerate() {
        let d = t.deck();
        let mut ld = LibDeck::new(d.name.clone(), d, true);
        ld.top = Some(k);
        lib.push(ld);
    }
    let mut warn = None;
    if let Ok(s) = std::fs::read_to_string(path()) {
        // keep a copy of anything we can't fully read, so the next save can't silently drop decks
        let backup = || {
            let _ = std::fs::copy(path(), path().with_extension("json.bak"));
        };
        match serde_json::from_str::<Vec<Saved>>(&s) {
            Ok(v) => {
                for d in v {
                    match decks::import(&d.code) {
                        Ok(im) => lib.push(LibDeck::new(d.name, im.deck, false)),
                        Err(e) => {
                            backup();
                            warn = Some(format!(
                                "Couldn't load saved deck {}: {e} (backup kept as decks.json.bak)",
                                d.name
                            ))
                        }
                    }
                }
            }
            Err(e) => {
                backup();
                warn = Some(format!("Couldn't read {}: {e} (backup kept as decks.json.bak)", path().display()))
            }
        }
    }
    (lib, warn)
}

pub fn save(lib: &[LibDeck]) -> Result<(), String> {
    let v: Vec<Saved> = lib
        .iter()
        .filter(|d| !d.builtin)
        .map(|d| Ok(Saved { name: d.name.clone(), code: d.deck.to_code()? }))
        .collect::<Result<_, String>>()?;
    let p = path();
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // written whole, then swapped in: closing the app mid-save (iOS can, at any moment) never
    // leaves half a decks.json
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?)
        .and_then(|_| std::fs::rename(&tmp, &p))
        .map_err(|e| e.to_string())
}

/// Meta-cycle settings and the shuffle bag, kept between runs in `meta_cycle.json`.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
pub struct MetaPrefs {
    pub on: bool,
    pub cycle: rb_engine::meta::Cycle,
}

fn meta_path() -> PathBuf {
    if let Ok(p) = std::env::var("RB_META_FILE") {
        return PathBuf::from(p);
    }
    data_dir().join("meta_cycle.json")
}
pub fn load_meta() -> MetaPrefs {
    std::fs::read_to_string(meta_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
pub fn save_meta(m: &MetaPrefs) {
    let p = meta_path();
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = p.with_extension("json.tmp");
    if let Ok(s) = serde_json::to_string_pretty(m) {
        if std::fs::write(&tmp, s).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
}
