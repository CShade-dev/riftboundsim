//! Saved replays: one JSON file per game in `replays/` in the user's data folder
//! (`RB_REPLAYS_DIR` overrides it). The newest 50 are kept; starred ones are kept past that.

use rb_engine::replay::Replay;
use std::path::{Path, PathBuf};

pub const KEEP: usize = 50;
/// Goldfish games are kept apart, so practice against nobody never pushes out a real game.
pub const KEEP_GOLDFISH: usize = 20;
pub fn is_goldfish(r: &Replay) -> bool {
    r.label.starts_with("Goldfish")
}

pub fn dir() -> PathBuf {
    // tests never write into the real folder
    if cfg!(test) {
        return std::env::temp_dir().join(format!("rb-test-replays-{}", std::process::id()));
    }
    if let Ok(p) = std::env::var("RB_REPLAYS_DIR") {
        return PathBuf::from(p);
    }
    crate::library::data_dir().join("replays")
}

/// A saved replay and its file.
pub struct Saved {
    pub path: PathBuf,
    pub r: Replay,
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// The seat is in the name when it isn't 0, so both players' copies of a game can share a folder.
fn file_name(r: &Replay) -> String {
    if r.seat == 0 {
        format!("{}-{:016x}.json", r.when, r.seed)
    } else {
        format!("{}-{:016x}-s{}.json", r.when, r.seed, r.seat)
    }
}

/// Every readable replay, newest first.
pub fn list_in(d: &Path) -> Vec<Saved> {
    let mut v: Vec<Saved> = std::fs::read_dir(d)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| {
            let path = e.path();
            let s = std::fs::read_to_string(&path).ok()?;
            Replay::from_json(&s).ok().map(|r| Saved { path, r })
        })
        .collect();
    v.sort_by(|a, b| b.r.when.cmp(&a.r.when).then(b.path.cmp(&a.path)));
    v
}
pub fn list() -> Vec<Saved> {
    list_in(&dir())
}

/// Write the replay and drop the oldest unstarred ones beyond the newest `KEEP` games (and,
/// separately, the newest `KEEP_GOLDFISH` goldfish games).
pub fn save_in(d: &Path, r: &Replay) -> Result<PathBuf, String> {
    std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    let path = d.join(file_name(r));
    // (written whole, then swapped in: never half a replay, even when it's saved again finished)
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, r.to_json()).and_then(|_| std::fs::rename(&tmp, &path)).map_err(|e| e.to_string())?;
    let all = list_in(d);
    for gold in [false, true] {
        let cap = if gold { KEEP_GOLDFISH } else { KEEP };
        for (i, s) in all.iter().filter(|s| is_goldfish(&s.r) == gold).enumerate() {
            if i >= cap && !s.r.starred {
                let _ = std::fs::remove_file(&s.path);
            }
        }
    }
    Ok(path)
}
pub fn save(r: &Replay) -> Result<PathBuf, String> {
    save_in(&dir(), r)
}

pub fn set_star(path: &Path, on: bool) -> Result<(), String> {
    let s = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut r = Replay::from_json(&s)?;
    r.starred = on;
    std::fs::write(path, r.to_json()).map_err(|e| e.to_string())?;
    // unstarring an old game lets the rotation drop it next time; nothing to do now
    Ok(())
}
pub fn delete(path: &Path) -> Result<(), String> {
    std::fs::remove_file(path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rb_engine::cards::DeckId;

    #[test]
    fn keeps_the_newest_fifty_and_every_starred_one() {
        let d = std::env::temp_dir().join(format!("rb-replays-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let decks = [DeckId::Jinx.list(), DeckId::Viktor.list()];
        for k in 0..60u64 {
            let mut r = Replay::new(&decks, ["You", "Opponent"], k, Some(0), 1000 + k);
            r.starred = k == 3;
            save_in(&d, &r).unwrap();
        }
        let v = list_in(&d);
        assert_eq!(v.len(), KEEP + 1);
        assert_eq!(v[0].r.when, 1059);
        assert!(v.iter().any(|s| s.r.when == 1003 && s.r.starred));
        assert!(!v.iter().any(|s| s.r.when == 1004));
        // unstar it: the next save drops it
        set_star(&v.last().unwrap().path, false).unwrap();
        save_in(&d, &Replay::new(&decks, ["You", "Opponent"], 99, Some(0), 2000)).unwrap();
        let v = list_in(&d);
        assert_eq!(v.len(), KEEP);
        assert!(!v.iter().any(|s| s.r.when == 1003));
        // goldfish games have their own limit: 30 of them later, every real game is still there
        for k in 0..30u64 {
            let mut r = Replay::new(&decks, ["You", "Goldfish"], 500 + k, Some(0), 3000 + k);
            r.label = "Goldfish · Jinx · going first".into();
            save_in(&d, &r).unwrap();
        }
        let v = list_in(&d);
        assert_eq!(v.iter().filter(|s| is_goldfish(&s.r)).count(), KEEP_GOLDFISH);
        assert_eq!(v.iter().filter(|s| !is_goldfish(&s.r)).count(), KEEP);
        let _ = std::fs::remove_dir_all(&d);
    }
}
