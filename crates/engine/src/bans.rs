//! Standard ban list (Riot announcements, global). Checked against card full names.
//! Banned cards are warnings in the deck checker, not errors: Riot lets exact precon
//! lists with banned cards be played casually, and this is a practice tool.
//! The meta cycle (decks/meta) is held to the list strictly.

/// (full name, date the ban took effect)
pub const STANDARD: &[(&str, &str)] = &[
    ("Called Shot", "2026-03-31"),
    ("Draven, Vanquisher", "2026-03-31"),
    ("Fight or Flight", "2026-03-31"),
    ("Scrapheap", "2026-03-31"),
    ("Obelisk of Power", "2026-03-31"),
    ("Reaver's Row", "2026-03-31"),
    ("The Dreaming Tree", "2026-03-31"),
    ("Stealthy Pursuer", "2026-07-24"),
    ("The Arena's Greatest", "2026-07-24"),
    ("Aspirant's Climb", "2026-07-24"),
    ("Ekko, Recurrent", "2026-09-18"),
    ("Stacked Deck", "2026-09-18"),
    ("Riven, Broken Blade", "2026-11-23"),
    ("Zhonya's Hourglass", "2026-11-23"),
    ("Stellacorn Herder", "2026-11-23"),
    ("Nocturne, Horrifying", "2026-11-23"),
    ("Rhasa the Sunderer", "2026-11-23"),
    ("Brynhir Thundersong", "2026-11-23"),
    ("Dazzling Aurora", "2026-11-23"),
    ("Baited Hook", "2026-11-23"),
    ("Emperor's Dais", "2026-11-23"),
    ("Star Spring", "2026-11-23"),
];

/// Extra bans for the 2v2 format, on top of Standard.
pub const TWO_V_TWO: &[(&str, &str)] = &[("Master Yi, Wuju Bladesman", "2026-11-23")];

/// Banned in 2v2 only (on top of Standard).
pub fn banned_2v2(full: &str) -> bool {
    let n = crate::catalog::norm_name(full);
    TWO_V_TWO.iter().any(|(b, _)| crate::catalog::norm_name(b) == n)
}

pub fn banned_since(full: &str) -> Option<&'static str> {
    let n = crate::catalog::norm_name(full);
    STANDARD.iter().find(|(b, _)| crate::catalog::norm_name(b) == n).map(|x| x.1)
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_ban_is_a_real_card() {
        let cat = crate::catalog::catalog();
        for (n, _) in super::STANDARD.iter().chain(super::TWO_V_TWO) {
            assert!(cat.by_name(n).is_some(), "ban list names an unknown card: {n}");
        }
    }
}
