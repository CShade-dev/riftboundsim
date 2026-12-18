//! Watch every Chosen Champion through AI games and report each time one leaves the trash.
use rb_engine::*;
fn wher(g: &Game, uid: u32) -> String {
    for (i, p) in g.players.iter().enumerate() {
        if p.champion.as_ref().is_some_and(|c| c.uid == uid) {
            return format!("p{i} zone");
        }
        if p.hand.iter().any(|c| c.uid == uid) {
            return format!("p{i} hand");
        }
        if p.deck.iter().any(|c| c.uid == uid) {
            return format!("p{i} deck");
        }
        if p.trash.iter().any(|c| c.uid == uid) {
            return format!("p{i} trash");
        }
        if p.banished.iter().any(|c| c.uid == uid) {
            return format!("p{i} banished");
        }
        if p.base.iter().any(|u| u.uid == uid) {
            return format!("p{i} base");
        }
    }
    for b in &g.bfs {
        if b.units.iter().any(|u| u.uid == uid) {
            return "battlefield".into();
        }
        if b.facedown.as_ref().is_some_and(|f| f.card.uid == uid)
            || b.facedown2.as_ref().is_some_and(|f| f.card.uid == uid)
        {
            return "hidden".into();
        }
    }
    "elsewhere".into()
}
fn main() {
    let n: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(200);
    let mut lists: Vec<DeckList> = meta::bundled().iter().filter_map(|e| e.deck().playable().ok()).collect();
    lists.extend(top::bundled().iter().filter_map(|e| e.deck().playable().ok()));
    let mut odd = 0;
    for seed in 0..n {
        let a = match std::env::args().nth(2) {
            Some(f) => decks::import(&std::fs::read_to_string(f).unwrap()).unwrap().deck.playable().unwrap(),
            None => lists[(seed as usize * 7) % lists.len()].clone(),
        };
        let b = lists[(seed as usize * 13 + 5) % lists.len()].clone();
        let mut g = Game::with_decks([a, b], ["A", "B"], seed, None);
        let champs: Vec<u32> = g.players.iter().map(|p| p.champion.as_ref().map(|c| c.uid).unwrap_or(0)).collect();
        let mut last: Vec<String> = champs.iter().map(|&u| wher(&g, u)).collect();
        let pol = ai::Policy::default();
        for _ in 0..4000 {
            if g.winner.is_some() {
                break;
            }
            if !ai::ai_step_with(&mut g, [&pol, &pol]) {
                break;
            }
            for (i, &u) in champs.iter().enumerate() {
                let w = wher(&g, u);
                if w != last[i] {
                    if last[i].ends_with("trash") && !w.ends_with("deck") {
                        odd += 1;
                        println!("seed {seed} p{i} {}: {} -> {}", def(g.players[i].champion_id).name, last[i], w);
                        for l in g.log.iter().rev().take(6).collect::<Vec<_>>().into_iter().rev() {
                            println!("    {}", l.text);
                        }
                    }
                    last[i] = w;
                }
            }
        }
    }
    println!("{odd} champion(s) left the trash for somewhere other than the deck in {n} games");
}
