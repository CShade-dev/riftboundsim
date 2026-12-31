# The AI

Three levels, picked on the main menu. None of them sees your hand, deck or facedown cards. The code is in `crates/engine/src/ai.rs`, and the self-play tools are in `crates/engine/examples/train.rs`.

- **Easy:** plays like a beginner (`SMART_BEGINNER`): always the most expensive card it can afford, removal straight away on the biggest enemy, Hidden cards played face up, tricks only when a fight is going badly, no counterspells, the whole board sent to one battlefield (an empty one, or a fight it wins), no abilities but Equip, no Accelerate, no mulligans. It wins about 1 game in 5 against Normal.
- **Normal:** a heuristic player driven by `AiParams`, plus learned habits (`AiParams::smart`):
  - **Whole-turn look-ahead (`SMART_GREEDY` + `SMART_TURNPLAN`):** in the main phase it tries every candidate move (each playable card with its best targets, hides, abilities, moves, end turn), lets it resolve, combat included, then plays the rest of the turn the way its heuristic would and judges where the turn ends up. It takes the best one if it beats the heuristic's own pick by a small margin.
  - **Mulligans by trying (`SMART_MULL`):** it tries keeping the hand, shipping each card and each pair on four guessed draws, plays its first three turns against an opponent who does nothing, and keeps the option whose turns go best.
  - **Ambushes and flips (`SMART_AMBUSH`, `SMART_FLIPS`):** a hidden unit stays facedown in the main phase and is played into a fight at its battlefield when that fight is going badly; a hidden token spell (a blocker) or a hidden Equipment is flipped into such a fight too.
  - **Choices inside effects (`SMART_CHOICES`):** for modes, "may" prompts and picks it tries each answer, lets the effect finish and keeps the best result.
  - Its quick look-aheads play in a **guessed world** (see Hard), not the real one, so Normal doesn't see your hand either.
- **Hard:** guesses what's in your deck and hand, then thinks two to three turns ahead:
  - **What might be in your deck (`belief.rs`).** Every known list for your legend (the meta decks, Riot's Best-ofs, community lists, the starter decks) is weighed by how well it explains the cards you've shown (board, trash, banished, the chain, your champion); a card a list doesn't run counts against it, and a home brew is always possible (unseen cards drawn from everything your legend may run, weighted by how much similar lists play them).
  - **What might be in your hand.** A turn you ended with runes up and nothing played says something: a player with a unit to play usually plays it, so hands holding a reaction, a hidden card or an Ambush unit become likelier (`hand_fit`). Facedown cards are guessed among Hidden cards.
  - **Thinking ahead.** Candidate moves (Normal's pick, each playable card with its best targets, hides, abilities, moves, end turn) are pre-screened to the best 8 by Normal's look-ahead. Each is then played out in guessed worlds to the end of the turn after next of each side (six turns: Hard's turn now, yours, Hard's next, yours, Hard's third, yours) and judged by points, held battlefields, board, cards, runes and its facedown cards. With **successive halving**, every candidate first gets 6 futures; the better half gets twice as many, and so on, all on the same guessed worlds so they're compared on the same luck, until about **0.8 s** is spent (`Policy::think_ms`). The app thinks during the pause it leaves before the AI's move anyway, so you mostly don't wait longer. Since Dec 17 the futures run on up to four cores at once (`Policy::threads`; `run_jobs` in ai.rs). Each future is independent, so the pick is the same on any number of threads; in the same 0.8 s Hard now plays out about as many more futures as there are cores. `cargo run --release --example hardtime` measures it and checks the moves match: on a 2-core machine, 106 ms per decision on one thread against 67 ms on two (1.6x), same moves in 30 of 30 positions.
  - Batch tools (theorycraft, speed tests, comparisons) use `Policy::quick(Level::Hard)`: a fixed amount of search (12 futures for the best 6), so their results don't depend on the machine.

## Guessing, planning ahead and every level (Dec 6 2026)

Asked for: improve the AI across the board; Hard should think about what might be in your deck and plan 2–3 turns ahead, in about a second. Every level, no peeking. Tested on the 20 bundled meta decks. Normal results are `coach abvs` (every deck against every other, both seats, the same seeds for both sides: 3,040 games); Hard results are `coach hardab` (160 random meta matchups against the same Normal, the same seeds for each Hard set-up). ± is a 95% range.

**No more peeking (both levels).** Hard used to reshuffle your *real* hand and deck, so it knew your exact list; Normal's quick look-aheads ran on the real game, so your real hand answered back in them. Both now play in guessed worlds (`belief.rs`, see the levels above). The cost of fair play:

| Change | Result |
|---|---:|
| Normal guessing vs Normal seeing the real cards | 48.2% ± 1.8 (a small, accepted cost) |
| Hard guessing (old search) vs Normal guessing | 63.7% ± 7.4 (it was 65.7% when both peeked) |

**Normal.**

| Change, against the Normal before it | Win rate |
|---|---:|
| **Plan the rest of the turn in the look-ahead (`SMART_TURNPLAN`)** | **56.4% ± 1.8 (kept)** |
| Mulligan for a curve (fixed rule: ship 4+ when fewer than two early plays) | 48.6% ± 1.8 (dropped) |
| …gentler rule (ship 5+, or 7+ with a curve) | 49.3% ± 1.8 (dropped) |
| **Mulligan by trying each option on four guessed draws (`SMART_MULL`)** | **52.7% ± 1.8 (kept)** |
| Attack with the cheapest group that wins (`SMART_SUBSET`) | 50.0% ± 1.8 (changed 2 decisions in 4,219: dropped) |
| Respect facedown cards and open runes in the forecast (`SMART_RESPECT`) | 50.0% ± 1.8 (dropped) |
| **Both kept together** | **58.1% ± 1.8** |
| Hidden-card flips (`SMART_FLIPS`) on the meta decks | 50.2% ± 1.8 (neutral; kept for hidden decks, below) |

**Hidden cards.** Caleb's Teemo list (`decks/teemo_dec5.txt`) against every meta deck, 300 games per setting on the same seeds (`pilot`): with flips **38.7%** ± 5.5, without 36.3% ± 5.4. Hard also considers hiding each of up to three Hidden cards (where it holds the most Might) and counts its facedown cards like cards in hand when it judges a future, so hiding no longer looks like throwing a card away.

**Easy.** Random skips replaced by beginner habits (`SMART_BEGINNER`). Against the new Normal: first version 11.2% (too weak), with tricks in losing fights 13.7%, attacking whenever its board wins the forecast **21.5% ± 2.1** (kept). For scale, the plain heuristic with no habits wins 35.5%.

**Hard.** Against the new Normal, 160 games each, same matchups and seeds; think times measured in this sandbox (expect less on a desktop PC):

| Hard set-up | Win rate | Think: avg / p90 / p99 / worst |
|---|---:|---|
| Old search (12 futures for the best 6), guessing | 63.7% ± 7.4 | 49 ms / 175 ms / 449 ms / 1.4 s |
| Successive halving, 8 candidates, a work budget, plain futures | 64.5% ± 6.6 (vs the older Normal) | 162 ms / 541 ms / 1.5 s / 9.8 s (dropped: worst case too slow) |
| Time budget 0.3 s, Normal's cheap habits in the futures | 68.1% ± 7.2 | 91 ms / 349 ms / 494 ms / 0.8 s |
| …and its own future turns planned like Normal's (look-ahead in the futures) | 61.3% ± 7.5 | fewer futures fit in the time: dropped |
| …looking 4 turns ahead instead of 6 | 67.5% ± 7.3 | same strength: kept 6 |
| **Shipped: time budget 0.8 s** | **68.1% ± 7.2** | 108 ms / 387 ms / 910 ms / 1.6 s |

**Head to head** (`coach hardvs`): the new Hard against the previous release's Hard, which could see the opponent's exact list and Normal's old habits, 160 games: **53.8% ± 7.7**. Ahead, though within the margin for 160 games, and now without peeking.

## Training on the meta decks (Nov 30 2026)

`cargo run --release --example coach -- ...` (see Commands). All 20 bundled tournament decks, every deck against every other, both seats.

**How the habits were found.** `coach diagnose` let Normal play itself and, at 3,000 sampled decisions, scored every candidate move with Hard's look-ahead (8 futures, 4 turns). The coach disagreed most about sequencing: playing a unit when attacking first looked better, ending the turn with removal or an attack still available, and reinforcing when it didn't help. Turning those into fixed rules didn't work; each was tested on 9,120 games against the old Normal:

| Change | Win rate vs old Normal |
|---|---:|
| Attack or take a battlefield before developing | 48.1% ± 1.0 (worse, dropped) |
| Spend leftover mana on removal before ending the turn | 50.1% ± 1.0 (no effect, dropped) |
| Only reinforce when it turns the fight | 49.8% ± 1.0 (no effect, dropped) |
| Contest the opponent's battlefields with a cheap unit | 49.5% ± 1.0 (no effect, dropped) |
| **Try each answer to choices inside effects** | **53.1% ± 1.0 (kept)** |
| **One-move look-ahead in the main phase** | **59.5–61.3% ± 1.4 (kept)**, margin 3 |
| Same look-ahead in showdowns too | no gain on top (dropped) |

What generalised was letting Normal check a move's immediate result rather than adding more rules.

| Final result | |
|---|---:|
| New Normal vs old Normal | **62.2% ± 0.9** of 12,160 games |
| Hard vs new Normal | 57.1% ± 6.3 of 240 games |

New Normal does best piloting LeBlanc (91%), Master Yi (91%) and Lillia (81%), and gains least with Ornn, Riven and Azir (36–41%), where the old Normal is already comfortable.

**Hard's lead shrank** to 57% once Normal could search, so Hard was upgraded next (below).

## Making Hard stronger (Dec 1 2026)

Hard vs the new Normal on random meta matchups (`coach hardn`), Hard alternating seats:

| Hard setting | Win rate vs Normal | Games |
|---|---:|---:|
| Before: 8 futures for up to 18 candidates | 57.1% ± 6.3 | 240 |
| 16 futures for the best 6 candidates (one-move pre-screen) | 60.0% ± 6.8 | 200 |
| 12 futures for the best 6, choices in futures by look-ahead | 62.7% ± 7.7 | 150 |
| Same, won/lost futures capped at 1,500 | 62.7% ± 7.7 | 150 (no change, dropped) |
| **Final (same as row 3), fresh run** | **65.7% ± 5.4** | **300** |

**Tried and dropped: learning the position evaluation.** `coach collect` recorded 206,528 positions from 8,000 Normal-vs-Normal meta games, and `tools/fit_eval.py` fitted the evaluation to who won. The fitted weights predict the winner better (72.5% vs 66.7% on held-out positions), but as a search objective they were much worse: Normal with them won only 28.6% (6,080 games). The fit learned correlations, like "holding battlefields" scoring negative because holds are already counted in points, that a search then exploits badly. A direct hill-climb of the weights by self-play (`coach tune-eval`, 18 rounds of 3,040 games) found no change worth keeping, so the hand-set weights stay.

## Overnight training: a learned judge for Hard (Dec 30 2026)
Asked for: "I'd like to train it overnight." Picked: a button in the app, the 20 meta decks, it replaces Hard. `rb_engine::brain` is a small network (card rows by zone, plain counts, one hidden layer) that reads a position; `rb_engine::train` teaches it by self-play. Tools: `examples/brain.rs`.

**Hard with it** (each deal played from both seats, batch search, ± two standard errors):

| Hard with | against | Win rate |
|---|---|---|
| the shipped network, as shipped | the original Hard | **61.3% ± 4.8** of 400, for less thinking (1.0 s a game against 1.4) |
| the same, decks it never practised (`top`) | the original Hard | 57.9% ± 6.2 of 240 |
| the same, with the app's time budget | the original batch Hard | 65.0% ± 14.8 of 40 |
| the network only where futures end | the original Hard | 58.6% ± 4.6 of 440 (an earlier network) |
| ...and planning its own turns inside the futures | without that | 55.4% ± 4.4 of 480 (kept) |

**The network alone**, steering Normal's one-turn look-ahead (`brain quick`), against Normal, at Normal's speed: 46% after 4 minutes of training, 56% after 45, **63.7% ± 2.1** as shipped.

**What it took:**
- November's fitted weights predicted winners better and played worse. Three differences: odd moves in the opening turns of practice games (it sees more than what the AI already does), positions only from where a look-ahead ends (the turn has just changed hands), and cards, not just totals.
- Learning from Normal's games levels off within the hour: a second generation tied the first (50.2% ± 4.7). Practice is steered by the learner itself now.
- It memorised: log loss 0.34 on games it had studied, 0.41 on new ones. Tempering each result by how the following turns were judged brought the new-game figure from 0.397 to 0.386 on the same games, and won 53.3% ± 2.0 against the network it started from where the bare result won 49.8% ± 2.0. Anything from 0.3 to 0.7 of the result kept per turn does alike.

**What to expect from more:** about 60% of a network's lead carries over to Hard (56.9% alone became 54.2% ± 3.1 in Hard; 53.3% became 50.3% ± 3.1), so a new best takes a network lead of about four points. Three hours on the two cores here gave three points. An exam's margin at 1,600 games is ± 2.5.

## Hidden cards (Dec 2 2026)
Before testing Teemo decks, the AI's handling of [Hidden] was checked. `coach abvs` compares two flag sets on the meta decks; `examples/pilot.rs` plays one deck against all 20 meta decks under two flag sets on the same seeds.

| Change | Meta decks (3,040 games) | A Hidden Teemo list (600–1,000 games) |
|---|---|---|
| Ambush (`SMART_AMBUSH`): hold hidden units, play them into losing fights | 50.2% ± 1.8 (no change) | **30.7%** vs 28.0% (kept) |
| Hide early when it's cheap (Teemo's [1], Guerilla Warfare), costliest card first, at the weakest-held battlefield | 47.8% ± 1.8 | 20.5% vs 27.5% (dropped) |
| …the same, hiding after developing instead of before | — | 28.5% vs 30.7% (dropped) |
| Count facedown cards in the position value | worse (part of the 47.8%) | — (dropped) |
| Teemo's legend: never bounce your own Teemo | — | 28.7% vs 30.7% (dropped) |

Also fixed: Guerilla Warfare was never cast (its effect is custom, so the AI didn't know what it was). It's now played like card draw.

Second pass, on Caleb's hide-engine Teemo list (Bushwhack Trap, Bandle Tree, Mushroom Pouch, Bandle Scouts' Academy):
- **Fixed: Deploy gear was never played.** The engine needs a battlefield for it and the AI gave none, so the play was refused and dropped (Bushwhack Trap, The Good Stuff and every other Deploy gear). It now goes to the battlefield we hold with the most Might.
- **Tried, dropped: a hide-engine mode.** With Teemo's [1] hide it hid first, kept Hidden cards in hand for hiding instead of playing them face up, and stopped the one-move look-ahead from overruling a hide (the position value can't see a facedown card). The AI did run the engine (3.5 hides a game, both Bandle Tree slots, Wages of Pain from hiding), but the list won 23.8% vs 24.2% without it over 1,200 games each.
- **Still not cast by the AI:** Star-Crossed (custom effect, no AI kind).

## Earlier results (Jinx vs Viktor, Nov 29 2026)
Before the meta training: Hard won 85.5% vs the old Normal over 200 games, Easy 23.4%, and the original hand-written AI 46.8%.

## Commands
```bash
cargo run --release --example train -- bench [seeds]          # every level vs Normal
cargo run --release --example train -- hard [seeds] [samples] [horizon] [hand_w]   # try Hard settings
cargo run --release --example train -- tune [rounds] [seeds] [rng]   # hill-climb AiParams
cargo run --release --example train -- latency                # Hard decision time
cargo run --release --example coach -- diagnose [decisions] [futures] [turns] [decks.json]   # where Normal and the look-ahead coach disagree
cargo run --release --example coach -- ab [games-per-pair] [flags] [decks.json]   # new vs old Normal on the meta decks
cargo run --release --example coach -- abvs [games-per-pair] new_flags old_flags   # two flag sets against each other
cargo run --release --example pilot -- deck.txt [games-per-opp] [flags-a] [flags-b]   # one deck vs the meta under two flag sets (PILOT_LOG=n prints a game)
cargo run --release --example coach -- hardn [games] [new|old] [samples horizon prescreen future_smart win_cap]   # Hard vs Normal on meta matchups
cargo run --release --example coach -- latency                 # Normal decision time
cargo run --release --example coach -- hardlat [samples horizon prescreen future_smart]   # Hard think time
cargo run --release --example hardtime -- [positions]          # Hard on one thread vs several: time, and the same moves
cargo run --release --example coach -- collect [games] [out.csv]  # positions + results for tools/fit_eval.py
cargo run --release --example coach -- tune-eval [rounds] [games-per-pair]   # hill-climb the evaluation weights
```
`decks.json` is optional: point it at the deck builder's `webdecks.json` cache to train on the decks it read from the web (on Windows, `%APPDATA%\riftbound-sim\webdecks.json`).

## Limits
- Re-run `coach ab` and `coach hardn` when decks or cards change.
- Hard picks actions by look-ahead, but prompts (discards, targets inside effects, damage assignment) use Normal's rules.
- Hard reacts to spells only during showdowns. It doesn't respond to spells on the chain yet.
