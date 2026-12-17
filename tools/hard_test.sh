#!/bin/sh
# Teemo lists against the Hard AI (macOS / Linux). From the project folder:
#   sh tools/hard_test.sh [games-per-meta-deck] [me: hard|normal] [meta decks: hard|normal]
# Results are also saved to hard_results.txt.
cargo run --release --example compare -- --games "${1:-50}" --me "${2:-hard}" --opp "${3:-hard}" \
  decks/teemo_best.txt decks/teemo_best_v1.txt decks/teemo_caleb_tuned.txt decks/teemo_caleb.txt | tee hard_results.txt
