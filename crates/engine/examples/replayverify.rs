//! Rebuild every saved replay in a folder and pair up both players' copies of each friend game.
//! `cargo run --release --example replayverify -- <dir>`: each replay must rebuild to its end with
//! the saved winner, and two copies of one game (seat 0 and seat 1) must end in the same position.
use rb_engine::replay::Replay;
use std::collections::BTreeMap;

fn main() {
    let dir = std::env::args().nth(1).expect("usage: replayverify <dir>");
    let mut games: BTreeMap<u64, Vec<(usize, u64, usize, Option<usize>, String)>> = BTreeMap::new();
    let mut bad = 0;
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("dir")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    for p in &files {
        let txt = std::fs::read_to_string(p).unwrap();
        let r = match Replay::from_json(&txt) {
            Ok(r) => r,
            Err(e) => {
                println!("{}: unreadable: {e}", p.display());
                bad += 1;
                continue;
            }
        };
        let (states, err) = match r.states() {
            Ok(x) => x,
            Err(e) => {
                println!("{}: won't start: {e}", p.display());
                bad += 1;
                continue;
            }
        };
        let end = states.last().unwrap();
        let mut note = String::new();
        if let Some(e) = err {
            note = format!(" STOPS EARLY: {e}");
            bad += 1;
        }
        // a conceded game has no winner in the rebuilt position, only in the saved header
        let w = end.winner.or(r.winner);
        if end.winner.is_some() && end.winner != r.winner {
            note += " WINNER DIFFERS";
            bad += 1;
        }
        println!(
            "{} seat {} · {} inputs · winner {:?} · {}{}",
            p.file_name().unwrap().to_string_lossy(),
            r.seat,
            r.inputs.len(),
            w,
            r.label,
            note
        );
        games.entry(r.seed).or_default().push((r.seat, end.state_hash(), r.inputs.len(), w, r.label.clone()));
    }
    let mut pairs = 0;
    for (seed, v) in &games {
        if v.len() < 2 {
            continue;
        }
        pairs += 1;
        let same = v.windows(2).all(|w| w[0].1 == w[1].1 && w[0].2 == w[1].2 && w[0].3 == w[1].3);
        if !same {
            println!("game {seed:x}: the two copies differ: {v:?}");
            bad += 1;
        }
    }
    println!("\n{} replays, {} games with both seats, {bad} problems", files.len(), pairs);
    if bad > 0 {
        std::process::exit(1);
    }
}
