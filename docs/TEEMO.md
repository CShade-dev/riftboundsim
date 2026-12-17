# Teemo, Swift Scout: theorycraft (Dec 2 2026)

Normal AI on both sides, against the 20 bundled meta decks, both seats.

| List | Start | After tuning | Fresh games (same seeds for all) |
|---|---|---|---|
| Builder default (from Ezreal's list), Teemo, Strategist | 28.6% | 59.0% | 61.3% (59.5–63.0), 3,000 games |
| Builder default, Teemo, Scout | 30.5% | 61.5% | 61.0% (59.2–62.7), 3,000 games |
| Hidden list (Guerilla Warfare, both Teemos, Hidden units and tricks), Strategist | 27.0% | 51.8% | 53.1% (50.9–55.3), 2,000 games |
| Hidden list, Scout | 22.9% | 59.2% | 56.5% (54.3–58.7), 2,000 games |
| Default + Scout, second tuning pass | 61.2% | 63.6% | **65.0% (63.3–66.7)**, 3,000 games |

Best list: `decks/teemo_best.txt`. Tuning cut every Teemo except the Chosen Champion, and nearly all Hidden cards. What's left plays as Mind/Chaos midrange: Hwei, Thousand-Tailed Watcher, Vex and Ezreal, plus Gust, Stupefy and Wages of Pain.

Weak spots: LeBlanc 30%, Master Yi 30%, Sett 36%.

Limits: the AI plays bodies better than tricks and ambushes, so a human may get more out of the Hidden plan than these numbers show. The meta decks are piloted by the AI too.

Commands: `examples/theory.rs --list`, `examples/compare.rs`; the AI check is in docs/AI.md.

## Caleb's hide-engine list (Dec 2 2026)

`decks/teemo_caleb.txt`: Teemo, Strategist; Bushwhack Trap, Mushroom Pouch, Bandle Tree, Bandle Scouts' Academy, Packed Amphitheater; Downwell and Singularity on top.

- **As is:** 24.0% (22.5–25.6). Two AI attempts didn't change this. A hide-engine play mode had the AI hiding 3.5 cards a game and using both Bandle Tree slots, and won the same (23.8% vs 24.2%). Fixing Deploy gear (Bushwhack Trap was never played) didn't change it either.
- **Tuned with the engine locked** (Teemos, every Hidden card, Bushwhack Trap, Mushroom Pouch and the battlefields kept; `decks/teemo_caleb_tuned.txt`): **43.4% (41.6–45.1)**. It added 3 Thousand-Tailed Watcher, 2 Ezreal, Prodigy, 2 Hwei and 2 Vex, Apathetic. It cut 2 Downwell, 2 Ember Monk, 2 Lecturing Yordle, and 1 each of Sneaky Deckhand, Star-Crossed and The Good Stuff.
- **For scale:** the unconstrained best list scored 64.9% on the same 3,000 games.

What the AI-vs-AI numbers say: the engine shell costs about 20 points against the meta when the AI pilots it. The tuner fills every open slot with the same big units. Star-Crossed is never cast by the AI, so it reads as a dead card here.

## Sideboard for the tuned hide-engine list (Dec 2 2026)

`examples/sidesearch.rs`: for each matchup under 40%, single-copy swaps (an unlocked main card out, a pool card in) judged on the same games against that deck, confirmed on fresh games, up to 5 swaps; about 4.5 minutes and roughly 500 swaps tried per matchup. Engine cards were locked in the main deck. Plans were checked on 300 new games, then the set with the most total gain that fits in 10 cards was picked and checked again on 500 different games.

Sideboard (8 cards, `decks/teemo_caleb_side.txt`): Diana, Lunari; Master Bingwen; Pit Crew; Tail-Cloaked Matriarch; Treasure Trove; Vex, Apathetic; Wages of Pain; Ziggs, Explosive.

| Matchup | In | Out | Main → with plan (500 games) |
|---|---|---|---|
| Kai'Sa | Diana, Lunari; Vex, Apathetic | 2 Sneaky Deckhand | 27.0% → 33.2% |
| Viktor | Master Bingwen; Pit Crew; Tail-Cloaked Matriarch; Wages of Pain | Hwei; Singularity; Star-Crossed; Stupefy | 37.8% → 42.6% |
| Lillia | Vex, Apathetic; Ziggs, Explosive | Ezreal, Prodigy; Stupefy | 28.6% → 32.6% |
| Rengar | Tail-Cloaked Matriarch; Treasure Trove; Wages of Pain | Star-Crossed; 2 Stupefy | 33.2% → 34.8% (small, may be noise) |

No real fix found for LeBlanc (+1.0), Sett (+0.6) or Master Yi (+0.3) on 300 games. Vex's plan looked +2.3 on 300 games but went 35.4% → 32.8% on the second check, so it was dropped. Rek'Sai's plan (26.3% → 34.3%) needed 4 cards of its own and didn't fit. Two sideboard slots are open.

## Refinement of the best list (Dec 2 2026, second pass)

Starting point: the 65% list (now `decks/teemo_best_v1.txt`). Result: `decks/teemo_best.txt`.

| Step | Result |
|---|---|
| Battlefields: all 68 legal ones alone (400 games each), top 13 again (2,000 each) | Eight are within half a point of each other (about 66%). Sigil of the Storm 62.3% was clearly worse, so it was swapped for Bandle Scouts' Academy (66.4%). Void Gate and Frozen Fortress stay. |
| Rune split, 4/8 to 8/4 Mind/Chaos (2,000 games each) | 64.0–64.6%, no difference. Kept 6/6. |
| Tuning: three 18-minute runs, 200 games per comparison, each from the last run's list | Run 1 70.8% vs 66.5% start; run 2 74.2% vs 73.2%; run 3 nothing held up (converged). |
| Chosen Champion (4,000 games each) | Teemo, Scout 72.5% vs Teemo, Strategist 70.6%. Kept Scout. |
| **Fresh check, 6,000 games each** | Old best 65.1% → battlefield swap 66.1% → run 1 72.6% → **run 2 73.7% (72.6–74.8)** |
| Meta decks on the Hard AI (200 games each) | Old best 49.5% (42.6–56.4) → refined 56.5% (49.6–63.2) |

Tuning and the battlefield swap changed (vs the 65% list): +1 Bandle Scouts' Academy, +1 Ocean Drake, +1 Patched Porobot, +2 Pyke, Returned, +2 Singularity, +2 Sprite Fountain, +1 Tornado Warrior, +1 Vex, Cheerless; −2 Bewitching Spirit, −2 Deadly Flourish, −1 Ezreal, Prodigy, −1 Gutter Guardian, −1 Sigil of the Storm, −1 Sprite Burst, −1 Star-Crossed, −2 Treasure Trove.

Matchups under 55% (6,000-game check): LeBlanc 29%, Master Yi 40%, Sett 52%.

Sideboard: none recommended. The search (about 500 swaps per matchup, three matchups) found plans that looked good on its own games: LeBlanc 32→42, Master Yi 45→53, Sett 52→60. None held up: on 300 new games LeBlanc was 29.7→29.3 and Sett 57.3→53.0, and Master Yi's plan was 43.6→44.4 on 500 more. The list is already near what the card pool offers these matchups in AI hands.

## Both sides on the Hard AI (Dec 2 2026)

`compare --games 25 --me hard --opp hard`: 500 games per list, the same games for all four (full table in `docs/teemo_hard_results.txt`).

| List | Both Hard | Both Normal (6,000-game check) |
|---|---|---|
| Refined (`teemo_best.txt`) | **71.4%** (67.3–75.2) | 73.7% |
| Previous best (`teemo_best_v1.txt`) | 62.8% (58.5–66.9) | 65.1% |
| Caleb's engine list, tuned | 46.4% (42.1–50.8) | 43.4% |
| Caleb's original 40 | 21.2% (17.8–25.0) | 24.0% |

Same order, and every list within about 3 points of its Normal result: the refinement holds when both sides play better. The engine list is the only one that gained.

Refined list's weakest matchups on Hard (25 games each, so ±19 points per matchup): Kai'Sa 28%, Master Yi 44%, Rek'Sai 52%. Kai'Sa was 65% on Normal and also dropped to 28% for the previous best, so Hard-piloted Kai'Sa looks like a real problem. LeBlanc went the other way, 29% on Normal to 56% on Hard.

## Refined list vs Kai'Sa, both sides on Hard (Dec 2 2026)

`compare --only "Kai'Sa" --games 200 --me hard --opp hard decks/teemo_best.txt` (bundled meta Kai'Sa: Fury/Mind spells with Falling Star, Hextech Ray, Time Warp, Temporal Breach, The Empyrean, 3 Thousand-Tailed Watcher; Kai'Sa, Survivor champion).

- **49.5% (42.6–56.4)** over 200 games. The 28% in the 25-game table was mostly noise.
- **Going first 60.0% (50.2–69.1); going second 39.0% (30.0–48.8)**, 100 games each.
- In the losses looked at (Kai'Sa first), Kai'Sa goes wide early (Noxus Hopeful, Mech tokens from Ferrous Forerunner) and takes open battlefields without a fight. The Teemo list spends turns on Singularity and Gust, so it's a step behind on the board. Bellows Breath and Falling Star pick off Teemo, Scout (1 Might) and Tornado Warrior. Kai'Sa, Survivor and The Empyrean then close it out.

## Caleb's Dec 5 list, rebuilt from his collection (Dec 8 2026)

`decks/collection/teemo_owned_bo3.txt`. The Dec 5 list (`decks/teemo_dec5.txt`) has 12 main-deck cards that aren't in the Dec 7 export. Each one was replaced by card read with an owned card in the same role; the rest of the list is unchanged. Teemos are untouched.

| Out (not owned) | In (owned) |
|---|---|
| 2 Bedeviling Stranger | 2 Blastcone Fae |
| 2 Edge of Night | 1 Blastcone Fae, 1 Momentary Companion |
| 2 Kha'Zix, Mutating Horror (1 kept) | 2 Momentary Companion |
| 1 Switcheroo, 2 Temporal Breach (1 kept) | 3 Wages of Pain |
| 1 Windsinger (1 kept), 2 Sprite Fountain (1 kept) | 3 Tideturner |

Hidden cards in the main deck: 20 → 24. Sideboard: the 5 unowned cards swapped for Abandon ×2 (Hard Bargain), Smoke Screen (Switcheroo), Mindsplitter (Baron Nashor) and An Offer You Can't Refuse (Ravenbloom Prefect).

| List | Normal, 1,000 games | Hard, 120 games (same seeds) |
|---|---|---|
| Dec 5 as is | 36.1% ±3.0 | 30.0% ±8.2 |
| Owned rebuild | 38.1% ±3.0 | 40.8% ±8.8 |
| Owned rebuild, −Boots −Sprite Fountain +2 Black Market Broker (`teemo_owned_broker_alt.txt`) | 38.0% ±3.0 | 40.0% ±8.8 |
| Owned rebuild, −Boots −Premonition +2 Mushroom Pouch | 35.6% ±3.0 | — |

Sideboard plans that held up on fresh games (Normal): Viktor, in Abandon + Smoke Screen for Boots + Stupefy (29.6% → 34.0%, 500 games); Vex, in 2 Gust for Boots + Stupefy (30.2% → 32.8%). Plans for Kai'Sa, Orianna, Sett, Rengar, Azir and Lillia didn't beat the main deck. Banned since Nov 23 and left out: Nocturne, Horrifying; Stacked Deck.
