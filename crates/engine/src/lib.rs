//! Riftbound rules engine + AI. See `game.rs` for the rules implementation (CR rule numbers in comments),
//! `script.rs` for the card effect language and `scripts/` for every card's script.
pub mod cards;
pub mod game;
pub mod effects;
pub mod script;
pub mod scripts;
pub mod ai;
pub mod belief;
pub mod catalog;
pub mod deckcode;
pub mod decks;
pub mod bans;
pub mod meta;
pub mod top;
pub mod qa;
pub mod theory;
pub mod matchplay;
pub mod goldfish;
pub mod collection;
pub mod replay;
pub mod sealed;
pub mod puzzle;
pub mod content;

pub use cards::*;
pub use game::*;
