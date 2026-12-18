//! Live content: data that can be replaced without a new app build. The card data (text, stats,
//! errata, new cards' data), the puzzles, and the meta and top decks that come with the app. The app
//! downloads a newer set, checks it, and calls `set` at its next start, before anything reads the
//! data; what isn't in the set (or doesn't read) stays as bundled.
//!
//! What can't come this way is behaviour: a card's script, the rules, the AI and the screens are
//! compiled code. A new card's data with no script shows in the builder but can't be played until
//! an app build adds the script.
//!
//! Files of a set (all optional): `cards.json` (the same format as `data/cards.json`),
//! `puzzles.json.z` (as `data/puzzles.json.z`), `meta.json` and `top.json` (as the manifests in
//! `decks/`).

use std::sync::OnceLock;

/// Replacement data, each read once when first used.
#[derive(Default)]
pub struct Overrides {
    /// Its version (the publisher's number; 0 = none).
    pub version: u32,
    pub cards: Option<&'static str>,
    pub puzzles: Option<&'static [u8]>,
    pub meta: Option<&'static str>,
    pub top: Option<&'static str>,
}

static OV: OnceLock<Overrides> = OnceLock::new();

/// Use this set instead of the bundled data. Only before anything has read the data (the app does it
/// first thing); false if it's too late or already set.
pub fn set(o: Overrides) -> bool {
    OV.set(o).is_ok()
}
pub(crate) fn get() -> Option<&'static Overrides> {
    OV.get()
}
/// The live content version in use (0: what came with the app).
pub fn version() -> u32 {
    OV.get().map_or(0, |o| o.version)
}

/// Check a set's files before it's used: each reads, the card data keeps every card the app knows
/// (by name and code, so scripts, decks and replays still find them), and the puzzles unpack.
/// Deeper checks (every puzzle still wins, every deck imports) need the set in use, so the
/// publishing tool runs them (`examples/content.rs`).
pub fn check(cards: Option<&str>, puzzles: Option<&[u8]>, meta: Option<&str>, top: Option<&str>) -> Result<(), String> {
    if let Some(c) = cards {
        #[derive(serde::Deserialize)]
        struct F {
            cards: Vec<C>,
        }
        #[derive(serde::Deserialize)]
        struct C {
            key: String,
            full: String,
        }
        let new: F = serde_json::from_str(c).map_err(|e| format!("cards.json doesn't read: {e}"))?;
        let old: F = serde_json::from_str(include_str!("../data/cards.json")).map_err(|e| e.to_string())?;
        let names: std::collections::HashSet<&str> = new.cards.iter().map(|c| c.full.as_str()).collect();
        let keys: std::collections::HashSet<&str> = new.cards.iter().map(|c| c.key.as_str()).collect();
        let lost: Vec<&str> = old
            .cards
            .iter()
            .filter(|c| !names.contains(c.full.as_str()) || !keys.contains(c.key.as_str()))
            .map(|c| c.full.as_str())
            .take(5)
            .collect();
        if !lost.is_empty() {
            return Err(format!("cards.json drops cards the app knows: {}", lost.join(", ")));
        }
    }
    if let Some(p) = puzzles {
        let raw =
            miniz_oxide::inflate::decompress_to_vec(p).map_err(|_| "puzzles.json.z doesn't unpack".to_string())?;
        let b: crate::puzzle::Bundle = serde_json::from_slice(&raw).map_err(|e| format!("puzzles don't read: {e}"))?;
        if b.puzzles.is_empty() || b.week.len() != 7 {
            return Err("the puzzle set is empty or has no week".into());
        }
    }
    if let Some(m) = meta {
        serde_json::from_str::<serde_json::Value>(m)
            .ok()
            .filter(|v| v.get("decks").is_some_and(|d| d.is_array()))
            .ok_or("meta.json doesn't read")?;
    }
    if let Some(t) = top {
        serde_json::from_str::<serde_json::Value>(t)
            .ok()
            .filter(|v| v.get("decks").is_some_and(|d| d.is_array()))
            .ok_or("top.json doesn't read")?;
    }
    Ok(())
}
