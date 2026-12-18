//! Publish a live content set: the card data, puzzles and bundled decks from this repository, as a
//! folder the app downloads (see `crates/desktop/src/content.rs`).
//!
//!     cargo run --release -p rb_engine --example content -- site/content [--notes "…"] [--min-app 0.5.0]
//!
//! The version goes up by one only when a file changed since the set already in the folder (copy
//! the published manifest.json there first; GitHub Actions does). Before writing anything, the set
//! is put in use in this process and checked the way the app would use it: the card data reads and
//! keeps every card, every bundled deck imports, and every puzzle's solution still wins.

use rb_engine::*;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = PathBuf::from(args.first().cloned().unwrap_or_else(|| "site/content".into()));
    let opt = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let notes = opt("--notes").unwrap_or_default();
    let min_app = opt("--min-app").unwrap_or_else(|| env!("CARGO_PKG_VERSION").into());
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let src = [
        ("cards.json", root.join("crates/engine/data/cards.json")),
        ("puzzles.json.z", root.join("crates/engine/data/puzzles.json.z")),
        ("meta.json", root.join("decks/meta/manifest.json")),
        ("top.json", root.join("decks/top/manifest.json")),
    ];
    let files: Vec<(&str, Vec<u8>)> =
        src.iter().map(|(n, p)| (*n, std::fs::read(p).unwrap_or_else(|e| panic!("{}: {e}", p.display())))).collect();
    let get = |n: &str| files.iter().find(|f| f.0 == n).map(|f| f.1.as_slice());
    let text = |n: &str| get(n).map(|b| std::str::from_utf8(b).expect("utf-8"));

    // 1. the quick checks the app runs on a download
    if let Err(e) = content::check(text("cards.json"), get("puzzles.json.z"), text("meta.json"), text("top.json")) {
        eprintln!("not published: {e}");
        std::process::exit(1);
    }
    // 2. in use here, the deep checks
    let leak = |b: &[u8]| -> &'static [u8] { Box::leak(b.to_vec().into_boxed_slice()) };
    let leak_s = |s: &str| -> &'static str { Box::leak(s.to_string().into_boxed_str()) };
    assert!(content::set(content::Overrides {
        version: 1,
        cards: text("cards.json").map(leak_s),
        puzzles: get("puzzles.json.z").map(leak),
        meta: text("meta.json").map(leak_s),
        top: text("top.json").map(leak_s)
    }));
    let mut bad = vec![];
    let raw_meta: serde_json::Value = serde_json::from_str(text("meta.json").unwrap()).unwrap();
    let raw_top: serde_json::Value = serde_json::from_str(text("top.json").unwrap()).unwrap();
    for (what, raw) in [("meta", &raw_meta), ("top", &raw_top)] {
        for d in raw["decks"].as_array().unwrap() {
            if let Err(e) = decks::import(d["code"].as_str().unwrap_or("")) {
                bad.push(format!("{what} deck {}: {e}", d["legend"]));
            }
        }
    }
    let b = puzzle::bundle();
    let mut failed = 0;
    for p in &b.puzzles {
        if let Err(e) = p.check() {
            failed += 1;
            if failed <= 5 {
                bad.push(e);
            }
        }
    }
    if failed > 5 {
        bad.push(format!("… and {} more puzzles", failed - 5));
    }
    if !bad.is_empty() {
        eprintln!("not published:\n  {}", bad.join("\n  "));
        std::process::exit(1);
    }
    println!(
        "checked: {} cards, {} meta + {} top decks import, {} puzzles still win",
        catalog::catalog().cards.len(),
        meta::bundled().len(),
        top::bundled().len(),
        b.puzzles.len()
    );

    // 3. the version: up by one if anything changed since the set already there
    let entries: Vec<serde_json::Value> = files.iter().map(|(n, b)| serde_json::json!({ "name": n, "size": b.len(), "sha256": Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect::<String>() })).collect();
    let prev: Option<serde_json::Value> =
        std::fs::read_to_string(out.join("manifest.json")).ok().and_then(|t| serde_json::from_str(&t).ok());
    let same = prev.as_ref().is_some_and(|p| p["files"].as_array().is_some_and(|f| *f == entries));
    let version = prev.as_ref().and_then(|p| p["version"].as_u64()).unwrap_or(0) + if same { 0 } else { 1 };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let stamp = if same { prev.as_ref().and_then(|p| p["stamp"].as_u64()).unwrap_or(now) } else { now };
    let published = if same {
        prev.as_ref().and_then(|p| p["published"].as_str().map(String::from)).unwrap_or_default()
    } else {
        date(now)
    };
    let notes = if same && notes.is_empty() {
        prev.as_ref().and_then(|p| p["notes"].as_str().map(String::from)).unwrap_or_default()
    } else {
        notes
    };
    std::fs::create_dir_all(&out).expect("output folder");
    for (n, b) in &files {
        std::fs::write(out.join(n), b).expect("write");
    }
    let m = serde_json::json!({ "version": version, "min_app": min_app, "published": published, "notes": notes, "stamp": stamp, "files": entries });
    std::fs::write(out.join("manifest.json"), serde_json::to_string_pretty(&m).unwrap()).expect("write manifest");
    println!("{} version {version} in {}", if same { "unchanged:" } else { "published" }, out.display());
}

/// "2026-12-17" from Unix seconds (UTC).
fn date(secs: u64) -> String {
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", yoe + era * 400 + (m <= 2) as i64, m, d)
}
