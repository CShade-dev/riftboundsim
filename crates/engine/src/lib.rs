//! Riftbound rules engine + AI. See `game.rs` for the rules implementation (CR rule numbers in comments),
//! `script.rs` for the card effect language and `scripts/` for every card's script.
pub mod ai;
pub mod bans;
pub mod belief;
pub mod brain;
pub mod cards;
pub mod catalog;
pub mod collection;
pub mod content;
pub mod deckcode;
pub mod decks;
pub mod effects;
pub mod game;
pub mod goldfish;
pub mod grade;
pub mod matchplay;
pub mod meta;
pub mod momentum;
pub mod puzzle;
pub mod qa;
pub mod replay;
pub mod script;
pub mod scripts;
pub mod sealed;
pub mod theory;
pub mod top;
pub mod train;
pub mod upgrade;

pub use cards::*;
pub use game::*;
