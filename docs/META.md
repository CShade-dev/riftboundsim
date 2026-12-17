# Meta cycle

With **Meta cycle** turned on (main menu, right of "Who goes first"), the AI stops using the
opponent slot and plays a different top deck each game: the best list we could find for each
of the 20 strongest legends, in a shuffled cycle.

- **Shuffled cycle.** Every deck once per round in random order, then a reshuffle. The first deck of a
  new round is never the one you just played, so you never face the same list twice in a row.
  The bag is saved in `meta_cycle.json` next to `decks.json`, so a round carries over between sessions.
- **Locked until all 20 play.** The toggle shows `N/20 READY` and stays off until every list is
  fully scripted. Hovering it shows how many cards are left. Single meta decks can still be picked
  for the opponent slot by hand from the Deck Library as soon as they're playable.

## The lists

Ranking: riftbound.gg's *Radiance Post-Ban Meta Tier List Prediction* (Nov 2026), which ranks
legends, not lists. For each legend we took the strongest list we could find that is legal under
the Nov 23, 2026 ban list. The post-ban format was a week old when these were picked, so most
legends had no post-ban results yet:

- **event**: a placing list from a tournament. These may predate the Nov 23 bans, but none uses a card
  banned then.
- **community**: a post-ban list from Piltover Archive with no tournament result behind it yet.
  Swap these for better lists as results come in.

| # | Tier | Legend | List | Author | Kind |
|---|---|---|---|---|---|
| 1 | 1 | Azir | [Post-Ban Azir (no Hidden blade)](https://piltoverarchive.com/decks/view/73c2fd2e-87f6-44d3-b511-0e5e9b4e3ab3) | Comrade Christian | community, untested post-ban |
| 2 | 1 | Vex | [THE BEST VEX - Post Ban](https://piltoverarchive.com/decks/view/594992ad-ce4c-407a-b7d3-7326e0d212cb) | TCGPrizmatic | community, untested post-ban |
| 3 | 1 | Rek'Sai | Best-Of Rek'Sai, Stuttgart | Aksel | event: S5 Regional Championship Stuttgart (Best-Of) |
| 4 | 1 | Kai'Sa | [POST BAN KAISA](https://piltoverarchive.com/decks/view/490f2706-6c62-44cc-b0e7-ebe72266d076) | mom sky | community, untested post-ban |
| 5 | 2 | Rengar | Rengar, 1st place | Maxiking1510 | event: RRO26, Nov 15 2026 (1st) |
| 6 | 2 | Ornn | [Best-Of Ornn, Stuttgart](https://piltoverarchive.com/decks/view/645bdee9-b2e0-46c3-8e1e-beb77a628474) | EclipseFactor | event: S5 Regional Championship Stuttgart (Best-Of) |
| 7 | 2 | Sett | Best-Of Sett, Stuttgart | slodkibartus | event: S5 Regional Championship Stuttgart (Best-Of) |
| 8 | 2 | Master Yi | [THE BEST MASTER YI - Post Ban](https://piltoverarchive.com/decks/view/ce8d69dc-f39d-4989-97b1-082573cdd379) | TCGPrizmatic | community, untested post-ban |
| 9 | 2 | Ezreal | [Ezreal, 2nd place](https://piltoverarchive.com/decks/view/59b3777d-0e67-476e-a9c1-d9fca0355a89) | GK | event: RRO26 (2nd) |
| 10 | 3 | Orianna | Best-Of Orianna, S5 RC Europe | CATL LuscoLuna | event: S5 Regional Championship Europe (Best-Of) |
| 11 | 3 | Kennen | [Kennen post ban v1](https://piltoverarchive.com/decks/view/d8752ebb-a48b-492f-b743-156d33b10cad) | — | community, untested post-ban |
| 12 | 3 | Lillia | [AFTER BANS BEST DECK IN FORMAT](https://piltoverarchive.com/decks/view/4d170254-ac68-4236-b55f-8711e4d3aecc) | — | community, untested post-ban |
| 13 | 3 | Irelia | [Irelia UPDATED](https://piltoverarchive.com/decks/view/a14e8bb0-b9b7-4bf9-b7e7-739f3d31f5ca) | 1A1amshony | community, untested post-ban |
| 14 | 3 | Viktor | [Viktor Control Radiance](https://piltoverarchive.com/decks/view/a3097e22-1c31-4d5d-aeb3-8074bfad044f) | — | community, untested post-ban |
| 15 | 3 | LeBlanc | [Post Ban Leblanc](https://piltoverarchive.com/decks/view/89adb18d-23e7-4744-b1d9-1b582767242e) | — | community, untested post-ban |
| 16 | 3 | Diana | [Diana Post Ban](https://piltoverarchive.com/decks/view/7dd2e15f-b462-4b2b-9065-da3bbc27a5c4) | Chenguin | community, untested post-ban |
| 17 | 3 | Kha'Zix | [THE BEST KHA'ZIX - Post Ban](https://piltoverarchive.com/decks/view/4b0150a1-b2d7-496f-8264-df343938c2b6) | TCGPrizmatic | community, untested post-ban |
| 18 | 3 | Evelynn | [Undefeated Evelynn Post Ban List](https://piltoverarchive.com/decks/view/6cf225a4-f774-4ded-8954-1fbc3901d267) | — | community, untested post-ban |
| 19 | 4 | Riven | [Post Ban Riven](https://piltoverarchive.com/decks/view/2686d59f-3f6d-497f-a747-b137f97a8920) | Moe | community, untested post-ban |
| 20 | 4 | Lucian | [Hartford RQ Lucian](https://piltoverarchive.com/decks/view/b2c99c93-c02a-4d8c-96db-f912ea2516bc) | Jeeves | event: Regional Qualifier Hartford |

All 20 lists live in `decks/meta/manifest.json` (compiled into the app). `cargo run --release --example metacheck`
re-checks them: each must import as a legal 40 / 12 / 3 deck with no banned card (the
`meta::tests` unit test enforces the same thing).

### Changing a list
1. Paste the new deck code into a file and run `cargo run --release --example metacheck -- that-file.txt`.
2. Replace the `code` (and `title`, `author`, `kind`, `event`, `url`) for that legend in `decks/meta/manifest.json`.
3. `cargo test --release`.

## Status

All 20 lists are fully scripted (batches `meta1`–`meta6` in `crates/engine/src/scripts/`), so the
cycle unlocks automatically in the app. `cargo run --release --example metacheck` validates every
list. `cargo run --release --example metasim -- 3` plays a round robin between them. Set
`METASIM_LOG=<legend>` to print the full log of that legend's games.

AI vs AI win rates from one round robin (570 games, 2026-11-30) mostly show how well the AI pilots
each archetype, not how strong the deck is:

| Legend | Win % | Legend | Win % |
|---|---:|---|---:|
| LeBlanc | 89 | Evelynn | 50 |
| Viktor | 78 | Kha'Zix | 43 |
| Rengar | 75 | Orianna | 38 |
| Master Yi | 75 | Ezreal | 35 |
| Sett | 66 | Irelia | 33 |
| Kai'Sa | 64 | Diana | 28 |
| Lillia | 64 | Ornn | 22 |
| Vex | 57 | Kennen | 22 |
| Rek'Sai | 57 | Riven | 21 |
| Lucian | 52 | Azir | 19 |

Combo and engine decks (Azir, Ornn, Kennen, Riven) are where AI tuning will help most. Cards that
are only partly implemented are listed in [RULINGS.md](RULINGS.md).
